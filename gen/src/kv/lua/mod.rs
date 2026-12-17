use crate::{sql::ast::SqlType, trigger::RESERVE};
mod aggregate;
mod batch;
mod count;
mod delete;
mod dml;
mod expr;
mod insert;
pub(crate) mod mig;
mod proj;
mod query;
mod stream;
mod table;
mod update;
pub(crate) mod usage;
mod zscan;

use std::fmt::Write;

use dml::{emit_delete, emit_insert, emit_update};
use expr::expr_col_name;
use ihash::{HashMap, HashMapExt, HashSet, HashSetExt};
use query::emit_select;
use table::emit_table_fn;
use usage::{BundleUsage, collect_bundle_usage};

use crate::{
  Result,
  kv::{
    lua_rt::emit_preamble,
    plan::{
      BoundExpr, BoundInsertSource, BoundSelect, BoundSelectItem, BoundStmt, FnPlan, TableAccess,
      TableStep,
    },
    schema::{Catalog, TableDef},
  },
  span::Span,
  sql::ast::{ConflictAction, Expr, FnParam, FnRet},
};

#[derive(Clone)]
pub(super) struct AliasBind {
  pub alias: String,
  pub table: Option<String>,
  pub lua_var: String,
  pub col_expr_li: Vec<(String, String)>,
  pub col_set: Option<HashSet<String>>,
}

impl AliasBind {
  #[inline]
  pub fn col_override(&self, col: &str) -> Option<&str> {
    self
      .col_expr_li
      .iter()
      .find(|(c, _)| c == col)
      .map(|(_, expr)| expr.as_str())
  }
}

pub(super) struct EmitCtx<'a> {
  pub catalog: &'a Catalog,
  pub usage: &'a BundleUsage,
  pub file: &'a str,
  pub span: Span,
  pub ret: &'a FnRet,
  pub param_li: &'a [FnParam],
  pub strict: bool,
  pub bounded: bool,
  pub max_limit: u32,
  pub alias_bind_li: Vec<AliasBind>,
  pub cte_set: HashSet<String>,
  pub int_cte_set: HashSet<String>,
  pub nil_guarded_cte_set: HashSet<String>,
  pub non_null_cte_col_set: HashSet<(String, String)>,
  pub cte_col_ty_map: HashMap<(String, String), SqlType>,
  pub scalar_cte_map: HashMap<String, String>,
  // A stream page can share the same primary-key lookup across several projections.
  page_lookup: Vec<(String, String, String)>,
  pub stop_var: Option<String>,
  pub uid_gen: usize,
}

impl<'a> EmitCtx<'a> {
  pub fn next_id(&mut self) -> usize {
    self.uid_gen += 1;
    self.uid_gen
  }

  pub fn push_alias(&mut self, alias: String, table: Option<String>, lua_var: String) {
    self.alias_bind_li.push(AliasBind {
      alias,
      table,
      lua_var,
      col_expr_li: Vec::new(),
      col_set: None,
    });
  }

  pub fn push_cover(
    &mut self,
    step: &TableStep,
    lua_var: String,
    col_expr_li: Vec<(String, String)>,
  ) {
    self.alias_bind_li.push(AliasBind {
      alias: step.alias.clone(),
      table: Some(step.table.clone()),
      lua_var,
      col_expr_li,
      col_set: None,
    });
  }

  pub fn push_alias_col_li(&mut self, alias: String, lua_var: String, col_set: HashSet<String>) {
    self.alias_bind_li.push(AliasBind {
      alias,
      table: None,
      lua_var,
      col_expr_li: Vec::new(),
      col_set: Some(col_set),
    });
  }

  pub fn push_alias_single(
    &mut self,
    alias: String,
    table: Option<String>,
    col_name: String,
    lua_expr: String,
  ) {
    self.alias_bind_li.push(AliasBind {
      alias,
      table,
      lua_var: lua_expr.clone(),
      col_expr_li: vec![(col_name, lua_expr)],
      col_set: None,
    });
  }

  pub fn pop_alias(&mut self) {
    self.alias_bind_li.pop();
  }

  /// Promote an existing alias binding to the top of the scope stack temporarily.
  pub fn focus_alias(&mut self, name: &str) -> bool {
    if let Some(bind) = self
      .alias_bind_li
      .iter()
      .rev()
      .find(|b| b.alias == name)
      .cloned()
    {
      self.alias_bind_li.push(bind);
      true
    } else {
      false
    }
  }

  pub fn with_ret<R>(&mut self, ret: &'a FnRet, f: impl FnOnce(&mut Self) -> R) -> R {
    let prev_ret = self.ret;
    let prev_stop = self.stop_var.take();
    let alias_len = self.alias_bind_li.len();
    self.ret = ret;
    let out = f(self);
    self.alias_bind_li.truncate(alias_len);
    self.stop_var = prev_stop;
    self.ret = prev_ret;
    out
  }

  pub fn resolve_alias_bind(&self, qualifier: Option<&str>) -> Option<&AliasBind> {
    if let Some(q) = qualifier {
      self.alias_bind_li.iter().rev().find(|b| b.alias == q)
    } else {
      self.alias_bind_li.last()
    }
  }

  pub fn resolve_col_alias_bind(&self, qualifier: Option<&str>, col: &str) -> Option<&AliasBind> {
    if qualifier.is_some() {
      return self.resolve_alias_bind(qualifier);
    }
    self
      .alias_bind_li
      .iter()
      .rev()
      .find(|b| {
        b.col_override(col).is_some()
          || b.col_set.as_ref().is_some_and(|s| s.contains(col))
          || b
            .table
            .as_deref()
            .and_then(|tn| self.catalog.table(tn))
            .is_some_and(|t| t.col(col).is_some())
      })
      .or_else(|| self.alias_bind_li.last())
  }

  pub fn resolve_col_table(&self, qualifier: Option<&str>, col: &str) -> Option<&TableDef> {
    let bind = if let Some(q) = qualifier {
      match self.resolve_alias_bind(Some(q)) {
        Some(b) => Some(b),
        None => return self.catalog.table(q),
      }
    } else {
      self.resolve_col_alias_bind(None, col)
    };
    bind.and_then(|b| b.table.as_deref().and_then(|tn| self.catalog.table(tn)))
  }

  pub fn resolve_cte_col_ty(&self, qualifier: Option<&str>, col: &str) -> Option<SqlType> {
    if let Some(bind) = self.resolve_col_alias_bind(qualifier, col) {
      if let Some(tn) = bind.table.as_deref()
        && let Some(ty) = self.cte_col_ty_map.get(&(tn.to_owned(), col.to_owned()))
      {
        return Some(*ty);
      }
      if let Some(ty) = self
        .cte_col_ty_map
        .get(&(bind.alias.clone(), col.to_owned()))
      {
        return Some(*ty);
      }
    }
    qualifier.and_then(|q| {
      self
        .cte_col_ty_map
        .get(&(q.to_owned(), col.to_owned()))
        .copied()
    })
  }
}

/// Emit a complete Lua Redis Function library (`#!lua name=<lib>`) alongside pruned [`BundleUsage`].
pub(crate) fn emit_lua_lib(
  lib_name: &str,
  catalog: &mut Catalog,
  fn_li: &[FnPlan],
) -> Result<(String, BundleUsage)> {
  let usage = collect_bundle_usage(catalog, fn_li);
  let mut body = String::with_capacity(8192);

  for tbl in catalog.table_map.values() {
    emit_table_fn(&mut body, tbl, catalog, usage.table_usage(&tbl.name));
  }

  if fn_li.iter().any(|f| f.trigger.is_some()) {
    body.push_str(RESERVE);
  }
  for func in fn_li {
    emit_fn(&mut body, catalog, &usage, func)?;
  }

  let mut out = String::with_capacity(body.len() + 2048);
  let _ = writeln!(out, "#!lua name={lib_name}");
  emit_preamble(&mut out, &body, usage.any_pk_scan());
  out.push_str(&body);
  Ok((out, usage))
}

fn emit_fn(out: &mut String, catalog: &Catalog, usage: &BundleUsage, func: &FnPlan) -> Result<()> {
  let fn_name = &func.name;
  if func.trigger.is_some() {
    let _ = writeln!(out, "function T_audit_log.{fn_name}_apply(keys, args)");
  } else {
    let reg = if func.read_only { "reg_ro" } else { "reg_rw" };
    let _ = writeln!(out, "{reg}('{fn_name}', function(keys, args)");
  }
  let mut ctx = EmitCtx {
    catalog,
    usage,
    file: &func.file,
    span: func.span,
    ret: &func.ret,
    param_li: &func.param_li,
    strict: func.strict,
    bounded: func.bounded,
    max_limit: func.max_limit,
    alias_bind_li: Vec::new(),
    cte_set: HashSet::new(),
    int_cte_set: HashSet::new(),
    nil_guarded_cte_set: HashSet::new(),
    non_null_cte_col_set: HashSet::new(),
    cte_col_ty_map: HashMap::new(),
    scalar_cte_map: HashMap::new(),
    page_lookup: Vec::new(),
    stop_var: None,
    uid_gen: 0,
  };

  if let Some(stream_plan) = &func.stream {
    stream::emit_stream_fn(out, &mut ctx, func, stream_plan)?;
    out.push_str("end)\n\n");
    return Ok(());
  }

  if func.strict && !func.param_li.is_empty() {
    let empty_ret = match &func.ret {
      FnRet::Void => "",
      FnRet::SetOf(_) | FnRet::Table(_) => " {}",
      FnRet::Scalar(_) => " nil",
    };
    let cond_li: Vec<String> = func
      .param_li
      .iter()
      .enumerate()
      .map(|(i, p)| {
        let arg = format!("args[{}]", i + 1);
        if p.ty == SqlType::Inet {
          format!("{arg} == nil or {arg} == ''")
        } else {
          format!("{arg} == nil")
        }
      })
      .collect();
    let _ = writeln!(
      out,
      "  if {} then return{empty_ret} end",
      cond_li.join(" or ")
    );
  }

  emit_stmt(out, &mut ctx, &func.body, "  ", true)?;
  if let Some(trigger) = func.trigger {
    out.push_str("end\n\n");
    trigger.emit_lua(out, fn_name, &func.ret, &func.param_li);
  } else {
    out.push_str("end)\n\n");
  }
  Ok(())
}

fn emit_stmt(
  out: &mut String,
  ctx: &mut EmitCtx<'_>,
  stmt: &BoundStmt,
  indent: &str,
  is_return: bool,
) -> Result<()> {
  match stmt {
    BoundStmt::With { cte_li, main } => {
      let mut used_cte = HashSet::new();
      for (pos, cte) in cte_li.iter().enumerate() {
        let referenced = cte_li[pos + 1..]
          .iter()
          .any(|later| stmt_uses_cte(&later.stmt, &cte.name))
          || stmt_uses_cte(main, &cte.name);
        if referenced {
          used_cte.insert(cte.name.clone());
        }
      }

      // Evaluate independent scalar reads on the original snapshot, before any writes.
      let mut ready = Vec::new();
      let mut pending = Vec::new();
      for (pos, cte) in cte_li.iter().enumerate() {
        if matches!(cte.stmt.as_ref(), BoundStmt::Select(_))
          && !cte_li[..pos]
            .iter()
            .any(|prev| stmt_uses_cte(&cte.stmt, &prev.name))
        {
          ready.push(cte);
        } else {
          pending.push(cte);
        }
      }
      for cte in ready.into_iter().chain(pending) {
        let cte_out = used_cte
          .contains(&cte.name)
          .then(|| format!("cte_{}", cte.name));
        match cte.stmt.as_ref() {
          BoundStmt::Insert(ins) => {
            let cn = used_cte.contains(&cte.name).then_some(cte.name.as_str());
            emit_insert(out, ctx, ins, indent, false, cn)?;
            if cn.is_some() {
              ctx.cte_set.insert(cte.name.clone());
            }
          }
          BoundStmt::Select(sel) => {
            if let Some(cv) = cte_out.as_deref() {
              emit_select_cte(
                out,
                ctx,
                sel,
                indent,
                &cte.name,
                cv,
                matches!(main.as_ref(), BoundStmt::Select(_)),
              )?;
              ctx.cte_set.insert(cte.name.clone());
            }
          }
          BoundStmt::Update(upd) => {
            emit_update(out, ctx, upd, indent, false, cte_out.as_deref())?;
            if cte_out.is_some() {
              ctx.cte_set.insert(cte.name.clone());
              ctx.int_cte_set.insert(cte.name.clone());
            }
          }
          BoundStmt::Delete(del) => {
            emit_delete(out, ctx, del, indent, false, cte_out.as_deref())?;
            if cte_out.is_some() {
              ctx.cte_set.insert(cte.name.clone());
              ctx.int_cte_set.insert(cte.name.clone());
            }
          }
          BoundStmt::With { .. } => {
            unreachable!("nested WITH rejected in plan")
          }
        }
      }
      emit_stmt(out, ctx, main, indent, is_return)
    }
    BoundStmt::Select(sel) => emit_select(out, ctx, sel, indent, is_return),
    BoundStmt::Insert(ins) => emit_insert(out, ctx, ins, indent, is_return, None),
    BoundStmt::Update(upd) => emit_update(out, ctx, upd, indent, is_return, None),
    BoundStmt::Delete(del) => emit_delete(out, ctx, del, indent, is_return, None),
  }
}

#[inline]
pub(super) fn proj_field_name(item: &BoundSelectItem<BoundStmt>) -> &str {
  item
    .alias
    .as_deref()
    .or_else(|| expr_col_name(&item.expr))
    .unwrap_or("v")
}

fn emit_select_cte(
  out: &mut String,
  ctx: &mut EmitCtx<'_>,
  sel: &BoundSelect,
  indent: &str,
  cte_name: &str,
  cte_var: &str,
  final_exists: bool,
) -> Result<()> {
  // A filtered scalar CTE is only valid at the head of a dependent INSERT chain.
  for pred in &sel.const_filter_li {
    let cond = expr::emit_cond_expr(out, ctx, pred, indent)?;
    let empty = match ctx.ret {
      FnRet::Scalar(SqlType::Bool) if final_exists => " false",
      FnRet::Void => "",
      FnRet::SetOf(_) | FnRet::Table(_) => " {}",
      FnRet::Scalar(_) => " nil",
    };
    let _ = writeln!(out, "{indent}if not ({cond}) then return{empty} end");
  }
  if sel.proj_li.len() == 1 {
    let item = &sel.proj_li[0];
    let field = proj_field_name(item);
    let non_null = proj::is_guaranteed_non_null(ctx, &item.expr);
    let col_ty = expr::infer_expr_type(ctx, &item.expr);
    if let Some(ty) = col_ty {
      ctx
        .cte_col_ty_map
        .insert((cte_name.to_owned(), field.to_owned()), ty);
    }
    let expr_lua = expr::emit_expr_for_type(out, ctx, &item.expr, col_ty, indent)?;
    let scalar_var = format!("{cte_var}_{field}");
    let _ = writeln!(out, "{indent}local {scalar_var} = {expr_lua}");
    if non_null {
      ctx
        .non_null_cte_col_set
        .insert((cte_name.to_owned(), field.to_owned()));
    }
    ctx.push_alias_single(
      cte_name.to_owned(),
      None,
      field.to_owned(),
      scalar_var.clone(),
    );
    ctx.scalar_cte_map.insert(cte_name.to_owned(), scalar_var);
    return Ok(());
  }
  let _ = writeln!(out, "{indent}local {cte_var} = {{}}");
  let mut col_set = HashSet::with_capacity(sel.proj_li.len());
  for item in &sel.proj_li {
    let field = proj_field_name(item);
    let col_ty = expr::infer_expr_type(ctx, &item.expr);
    if let Some(ty) = col_ty {
      ctx
        .cte_col_ty_map
        .insert((cte_name.to_owned(), field.to_owned()), ty);
    }
    if proj::is_guaranteed_non_null(ctx, &item.expr) {
      ctx
        .non_null_cte_col_set
        .insert((cte_name.to_owned(), field.to_owned()));
    }
    let expr_lua = expr::emit_expr_for_type(out, ctx, &item.expr, col_ty, indent)?;
    let _ = writeln!(out, "{indent}{cte_var}.{field} = {expr_lua}");
    col_set.insert(field.to_owned());
  }
  ctx.push_alias_col_li(cte_name.to_owned(), cte_var.to_owned(), col_set);
  Ok(())
}

fn step_li_uses_cte(step_li: &[TableStep], cte_name: &str) -> bool {
  step_li.iter().any(|step| {
    let access_hit = match &step.access {
      TableAccess::PkGet { key_expr } => expr_uses_cte(key_expr, cte_name),
      TableAccess::PkIn { key_expr_li }
      | TableAccess::UniqueGet { key_expr_li, .. }
      | TableAccess::UniqueIn { key_expr_li, .. } => {
        key_expr_li.iter().any(|e| expr_uses_cte(e, cte_name))
      }
      TableAccess::IndexScan {
        eq_expr_li, range, ..
      } => {
        eq_expr_li.iter().any(|e| expr_uses_cte(e, cte_name))
          || range
            .as_ref()
            .is_some_and(|r| r.iter().any(|e| expr_uses_cte(e, cte_name)))
      }
      TableAccess::IndexIn {
        eq_expr_li,
        in_expr_li,
        ..
      } => eq_expr_li
        .iter()
        .chain(in_expr_li)
        .any(|e| expr_uses_cte(e, cte_name)),
      TableAccess::PartitionUnion { eq_expr_li, .. } => {
        eq_expr_li.iter().any(|e| expr_uses_cte(e, cte_name))
      }
      TableAccess::AdaptiveScan { cand_li } => cand_li.iter().any(|c| {
        c.eq_expr_li.iter().any(|e| expr_uses_cte(e, cte_name))
          || c
            .range
            .as_ref()
            .is_some_and(|r| r.iter().any(|e| expr_uses_cte(e, cte_name)))
          || c.post_filter_li.iter().any(|e| expr_uses_cte(e, cte_name))
      }),
      TableAccess::Union { branch_li } => step_li_uses_cte(branch_li, cte_name),
      TableAccess::PkScan { .. } => false,
    };
    access_hit
      || step
        .post_filter_li
        .iter()
        .any(|e| expr_uses_cte(e, cte_name))
  })
}

fn stmt_uses_cte(stmt: &BoundStmt, cte_name: &str) -> bool {
  match stmt {
    BoundStmt::With { cte_li, main } => {
      cte_li.iter().any(|c| stmt_uses_cte(&c.stmt, cte_name)) || stmt_uses_cte(main, cte_name)
    }
    BoundStmt::Select(sel) => {
      sel.cte_source.as_deref() == Some(cte_name)
        || step_li_uses_cte(&sel.step_li, cte_name)
        || sel.proj_li.iter().any(|p| expr_uses_cte(&p.expr, cte_name))
        || sel
          .const_filter_li
          .iter()
          .any(|p| expr_uses_cte(p, cte_name))
        || sel
          .order_li
          .iter()
          .any(|o| expr_uses_cte(&o.expr, cte_name))
        || sel
          .limit
          .as_ref()
          .is_some_and(|e| expr_uses_cte(e, cte_name))
        || sel
          .offset
          .as_ref()
          .is_some_and(|e| expr_uses_cte(e, cte_name))
    }
    BoundStmt::Insert(ins) => {
      let src_hit = match &ins.source {
        BoundInsertSource::Values(v) => v.iter().any(|e| expr_uses_cte(e, cte_name)),
        BoundInsertSource::CteSelect { cte_li, proj_li } => {
          cte_li.iter().any(|c| c == cte_name) || proj_li.iter().any(|e| expr_uses_cte(e, cte_name))
        }
      };
      let conflict_hit = ins.conflict.as_ref().is_some_and(|oc| match &oc.action {
        ConflictAction::Update { set_li, where_pred } => {
          set_li.iter().any(|a| expr_uses_cte(&a.val, cte_name))
            || where_pred
              .as_ref()
              .is_some_and(|wp| expr_uses_cte(wp, cte_name))
        }
        ConflictAction::Nothing | ConflictAction::Select => false,
      });
      src_hit
        || conflict_hit
        || ins
          .returning_li
          .iter()
          .any(|r| expr_uses_cte(&r.expr, cte_name))
    }
    BoundStmt::Update(upd) => {
      upd.cte_ref_li.iter().any(|c| c == cte_name)
        || upd.set_li.iter().any(|(_, e)| expr_uses_cte(e, cte_name))
        || step_li_uses_cte(&upd.step_li, cte_name)
    }
    BoundStmt::Delete(del) => {
      del.cte_ref_li.iter().any(|c| c == cte_name)
        || step_li_uses_cte(&del.step_li, cte_name)
        || del
          .limit
          .as_ref()
          .is_some_and(|e| expr_uses_cte(e, cte_name))
    }
  }
}

fn expr_uses_cte(expr: &BoundExpr<BoundStmt>, cte_name: &str) -> bool {
  match expr {
    Expr::Col {
      qualifier: Some(q), ..
    } => q == cte_name,
    Expr::Neg(expr)
    | Expr::Not(expr)
    | Expr::Cast { expr, .. }
    | Expr::IsNull { expr, .. }
    | Expr::CountDistinct(expr) => expr_uses_cte(expr, cte_name),
    Expr::In { expr, list, .. } => {
      expr_uses_cte(expr, cte_name) || list.iter().any(|e| expr_uses_cte(e, cte_name))
    }
    Expr::Call { arg_li, .. } | Expr::Tuple(arg_li) => {
      arg_li.iter().any(|e| expr_uses_cte(e, cte_name))
    }
    Expr::Binary { lhs, rhs, .. } => expr_uses_cte(lhs, cte_name) || expr_uses_cte(rhs, cte_name),
    Expr::Subquery(sub) | Expr::Exists(sub) => stmt_uses_cte(sub, cte_name),
    _ => false,
  }
}
