use std::{ops::ControlFlow, result::Result};

use ihash::{HashMap, HashMapExt, HashSet};

use super::{
  BoundInsertSource, BoundSelect, BoundStmt, TableAccess, TableStep, for_each_count_plan_expr,
};
use crate::{
  kv::schema::{Catalog, TableDef},
  sql::ast::{ConflictAction, Expr, OrderItem, SelectItem, TableRef},
};

pub(super) struct ColScope<'a> {
  pub catalog: &'a Catalog,
  pub tbl: &'a TableDef,
  pub alias: &'a str,
  pub is_only_ref: bool,
  pub unique_col_owner: &'a HashMap<String, String>,
  pub ambiguous_col_set: &'a HashSet<String>,
  pub outer_col_set: &'a HashSet<String>,
}

impl ColScope<'_> {
  #[inline]
  pub fn owns_unqual(&self, col: &str) -> bool {
    self.tbl.col(col).is_some()
      && (self.is_only_ref
        || self.unique_col_owner.get(col).map(String::as_str) == Some(self.alias))
  }
}

pub(super) struct Scope<'a> {
  pub catalog: &'a Catalog,
  parent: Option<&'a Scope<'a>>,
  step_li: &'a [TableStep],
  extra_alias_li: Vec<&'a str>,
  pub unqual_blocked: bool,
  pub in_subquery: bool,
}

impl<'a> Scope<'a> {
  pub fn new(catalog: &'a Catalog) -> Self {
    Self {
      catalog,
      parent: None,
      step_li: &[],
      extra_alias_li: Vec::new(),
      unqual_blocked: false,
      in_subquery: false,
    }
  }

  fn enter_step_li(
    &'a self,
    step_li: &'a [TableStep],
    extra_alias: Option<&'a str>,
    block_unqual: bool,
  ) -> Self {
    Self {
      catalog: self.catalog,
      parent: Some(self),
      step_li,
      extra_alias_li: extra_alias.into_iter().collect(),
      unqual_blocked: self.unqual_blocked || block_unqual,
      in_subquery: true,
    }
  }

  fn enter_plain(&'a self) -> Self {
    Self {
      catalog: self.catalog,
      parent: Some(self),
      step_li: &[],
      extra_alias_li: Vec::new(),
      unqual_blocked: self.unqual_blocked,
      in_subquery: true,
    }
  }

  fn has_alias(&self, alias: &str) -> bool {
    self.extra_alias_li.contains(&alias)
      || self.step_li.iter().any(|s| s.alias == alias)
      || self.parent.is_some_and(|p| p.has_alias(alias))
  }

  fn shadows_col(&self, col: &str) -> bool {
    self.step_li.iter().any(|s| {
      self
        .catalog
        .table(&s.table)
        .is_some_and(|t| t.col(col).is_some())
    }) || self.parent.is_some_and(|p| p.shadows_col(col))
  }
}

/// Walk every free column reference inside `expr` with lexical subquery shadowing.
pub(super) fn walk_expr_free_col<F>(
  expr: &Expr<BoundStmt>,
  scope: &Scope<'_>,
  on_col: &mut F,
) -> ControlFlow<()>
where
  F: FnMut(&Scope<'_>, Option<&str>, &str, bool) -> ControlFlow<()>,
{
  match expr {
    Expr::Col { qualifier, name } if name != "*" => match qualifier.as_deref() {
      Some(q) => {
        if !scope.has_alias(q) {
          on_col(scope, Some(q), name, true)?;
        }
        ControlFlow::Continue(())
      }
      None => {
        let allow_unqual = !scope.unqual_blocked && !scope.shadows_col(name);
        on_col(scope, None, name, allow_unqual)
      }
    },
    Expr::Neg(expr)
    | Expr::Not(expr)
    | Expr::Cast { expr, .. }
    | Expr::IsNull { expr, .. }
    | Expr::CountDistinct(expr) => walk_expr_free_col(expr, scope, on_col),
    Expr::In { expr, list, .. } => {
      walk_expr_free_col(expr, scope, on_col)?;
      list
        .iter()
        .try_for_each(|a| walk_expr_free_col(a, scope, on_col))
    }
    Expr::Binary { lhs, rhs, .. } => {
      walk_expr_free_col(lhs, scope, on_col)?;
      walk_expr_free_col(rhs, scope, on_col)
    }
    Expr::Call { arg_li, .. } | Expr::Tuple(arg_li) => arg_li
      .iter()
      .try_for_each(|a| walk_expr_free_col(a, scope, on_col)),
    Expr::Subquery(sub) | Expr::Exists(sub) => walk_stmt_free_col(sub, scope, on_col),
    _ => ControlFlow::Continue(()),
  }
}

fn walk_step_li_free_col<F>(
  step_li: &[TableStep],
  scope: &Scope<'_>,
  on_col: &mut F,
) -> ControlFlow<()>
where
  F: FnMut(&Scope<'_>, Option<&str>, &str, bool) -> ControlFlow<()>,
{
  for step in step_li {
    match &step.access {
      TableAccess::PkGet { key_expr } => walk_expr_free_col(key_expr, scope, on_col)?,
      TableAccess::PkIn { key_expr_li } => {
        key_expr_li
          .iter()
          .try_for_each(|e| walk_expr_free_col(e, scope, on_col))?;
      }
      TableAccess::UniqueGet { key_expr_li, .. } | TableAccess::UniqueIn { key_expr_li, .. } => {
        key_expr_li
          .iter()
          .try_for_each(|e| walk_expr_free_col(e, scope, on_col))?;
      }
      TableAccess::IndexScan {
        eq_expr_li, range, ..
      } => {
        eq_expr_li
          .iter()
          .try_for_each(|e| walk_expr_free_col(e, scope, on_col))?;
        if let Some(r) = range {
          r.iter()
            .try_for_each(|e| walk_expr_free_col(e, scope, on_col))?;
        }
      }
      TableAccess::IndexIn {
        eq_expr_li,
        in_expr_li,
        ..
      } => {
        eq_expr_li
          .iter()
          .chain(in_expr_li)
          .try_for_each(|e| walk_expr_free_col(e, scope, on_col))?;
      }
      TableAccess::PartitionUnion { eq_expr_li, .. } => {
        eq_expr_li
          .iter()
          .try_for_each(|e| walk_expr_free_col(e, scope, on_col))?;
      }
      TableAccess::AdaptiveScan { cand_li } => {
        for cand in cand_li {
          cand
            .eq_expr_li
            .iter()
            .try_for_each(|e| walk_expr_free_col(e, scope, on_col))?;
          if let Some(r) = &cand.range {
            r.iter()
              .try_for_each(|e| walk_expr_free_col(e, scope, on_col))?;
          }
          cand
            .post_filter_li
            .iter()
            .try_for_each(|e| walk_expr_free_col(e, scope, on_col))?;
        }
      }
      TableAccess::Union { branch_li } => {
        walk_step_li_free_col(branch_li, scope, on_col)?;
      }
      TableAccess::PkScan { .. } => {}
    }
    step
      .post_filter_li
      .iter()
      .try_for_each(|pf| walk_expr_free_col(pf, scope, on_col))?;
  }
  ControlFlow::Continue(())
}

fn walk_stmt_free_col<F>(stmt: &BoundStmt, scope: &Scope<'_>, on_col: &mut F) -> ControlFlow<()>
where
  F: FnMut(&Scope<'_>, Option<&str>, &str, bool) -> ControlFlow<()>,
{
  match stmt {
    BoundStmt::With { cte_li, main } => {
      let mut sub = scope.enter_plain();
      for c in cte_li {
        walk_stmt_free_col(&c.stmt, &sub, on_col)?;
        sub.extra_alias_li.push(c.name.as_str());
      }
      walk_stmt_free_col(main, &sub, on_col)
    }
    BoundStmt::Select(sel) => {
      let sub = scope.enter_step_li(
        &sel.step_li,
        sel.cte_source.as_deref(),
        sel.cte_source.is_some(),
      );
      sel
        .proj_li
        .iter()
        .try_for_each(|i| walk_expr_free_col(&i.expr, &sub, on_col))?;
      sel
        .const_filter_li
        .iter()
        .try_for_each(|p| walk_expr_free_col(p, &sub, on_col))?;
      sel
        .group_by_li
        .iter()
        .try_for_each(|g| walk_expr_free_col(g, &sub, on_col))?;
      sel
        .order_li
        .iter()
        .try_for_each(|o| walk_expr_free_col(&o.expr, &sub, on_col))?;
      if let Some(lim) = &sel.limit {
        walk_expr_free_col(lim, &sub, on_col)?;
      }
      if let Some(off) = &sel.offset {
        walk_expr_free_col(off, &sub, on_col)?;
      }
      if let Some(cp) = &sel.count_plan {
        let mut flow = ControlFlow::Continue(());
        for_each_count_plan_expr(cp, &mut |ex| {
          if flow.is_continue() {
            flow = walk_expr_free_col(ex, &sub, on_col);
          }
        });
        flow?;
      }
      walk_step_li_free_col(&sel.step_li, &sub, on_col)
    }
    BoundStmt::Insert(ins) => {
      let sub = scope.enter_plain();
      match &ins.source {
        BoundInsertSource::Values(v) => v
          .iter()
          .try_for_each(|e| walk_expr_free_col(e, &sub, on_col))?,
        BoundInsertSource::CteSelect { proj_li, .. } => proj_li
          .iter()
          .try_for_each(|e| walk_expr_free_col(e, &sub, on_col))?,
      }
      if let Some(oc) = &ins.conflict
        && let ConflictAction::Update { set_li, where_pred } = &oc.action
      {
        set_li
          .iter()
          .try_for_each(|a| walk_expr_free_col(&a.val, &sub, on_col))?;
        if let Some(wp) = where_pred {
          walk_expr_free_col(wp, &sub, on_col)?;
        }
      }
      ins
        .returning_li
        .iter()
        .try_for_each(|p| walk_expr_free_col(&p.expr, &sub, on_col))
    }
    BoundStmt::Update(upd) => {
      let sub = scope.enter_step_li(&upd.step_li, None, false);
      upd
        .set_li
        .iter()
        .try_for_each(|(_, e)| walk_expr_free_col(e, &sub, on_col))?;
      walk_step_li_free_col(&upd.step_li, &sub, on_col)
    }
    BoundStmt::Delete(del) => {
      let sub = scope.enter_step_li(&del.step_li, None, false);
      walk_step_li_free_col(&del.step_li, &sub, on_col)?;
      if let Some(lim) = &del.limit {
        walk_expr_free_col(lim, &sub, on_col)?;
      }
      ControlFlow::Continue(())
    }
  }
}

pub(super) fn expr_any_free_col(
  expr: &Expr<BoundStmt>,
  scope: &Scope<'_>,
  pred: &mut impl FnMut(Option<&str>, &str, bool) -> bool,
) -> bool {
  walk_expr_free_col(expr, scope, &mut |_, q, name, allow_unqual| {
    if pred(q, name, allow_unqual) {
      ControlFlow::Break(())
    } else {
      ControlFlow::Continue(())
    }
  })
  .is_break()
}

pub(super) fn validate_plan_expr_col(
  expr: &Expr<BoundStmt>,
  scope: &Scope<'_>,
  ref_li: &[(&TableRef, &TableDef)],
  ambiguous_col_set: &HashSet<String>,
  bound_alias_set: &HashSet<String>,
  outer_col_set: &HashSet<String>,
) -> Result<(), String> {
  let mut err = None;
  let _ = walk_expr_free_col(expr, scope, &mut |_, q, name, allow_unqual| {
    if let Some(q) = q {
      if let Some((_, tbl)) = ref_li
        .iter()
        .find(|(r, _)| r.alias.as_deref().unwrap_or(&r.name) == q)
      {
        if tbl.col(name).is_none() {
          err = Some(format!("unknown column {q}.{name}"));
          return ControlFlow::Break(());
        }
      } else if !bound_alias_set.contains(q) {
        err = Some(format!("unknown table qualifier {q}.{name}"));
        return ControlFlow::Break(());
      }
      return ControlFlow::Continue(());
    }
    if !allow_unqual {
      return ControlFlow::Continue(());
    }
    if ambiguous_col_set.contains(name) {
      err = Some(format!("ambiguous unqualified column {name}"));
      return ControlFlow::Break(());
    }
    let known = ref_li.iter().any(|(_, tbl)| tbl.col(name).is_some())
      || !bound_alias_set.is_empty()
      || outer_col_set.contains(name);
    if !known {
      err = Some(format!("unknown column {name}"));
      return ControlFlow::Break(());
    }
    ControlFlow::Continue(())
  });
  match err {
    Some(msg) => Err(msg),
    None => Ok(()),
  }
}

pub(crate) fn pred_mentions_any_col<S>(expr: &Expr<S>) -> bool {
  match expr {
    Expr::Col { .. } => true,
    Expr::Neg(expr)
    | Expr::Not(expr)
    | Expr::Cast { expr, .. }
    | Expr::IsNull { expr, .. }
    | Expr::CountDistinct(expr) => pred_mentions_any_col(expr),
    Expr::In { expr, list, .. } => {
      pred_mentions_any_col(expr) || list.iter().any(pred_mentions_any_col)
    }
    Expr::Binary { lhs, rhs, .. } => pred_mentions_any_col(lhs) || pred_mentions_any_col(rhs),
    Expr::Call { arg_li, .. } | Expr::Tuple(arg_li) => arg_li.iter().any(pred_mentions_any_col),
    Expr::Subquery(_) | Expr::Exists(_) => true,
    _ => false,
  }
}

#[inline]
fn record_used_col(out: &mut HashMap<String, HashSet<String>>, key: &str, col_name: &str) {
  if !key.is_empty() {
    out
      .entry(key.to_owned())
      .or_default()
      .insert(col_name.to_owned());
  }
}

fn record_scope_col(
  outer_scope: &[(&str, &str)],
  scope: &Scope<'_>,
  qualifier: Option<&str>,
  name: &str,
  allow_unqual: bool,
  out: &mut HashMap<String, HashSet<String>>,
) {
  if let Some(q) = qualifier {
    record_used_col(out, q, name);
    return;
  }
  if !allow_unqual {
    return;
  }
  let mut matched = false;
  for &(alias, tbl_name) in outer_scope {
    if !scope.has_alias(alias)
      && scope
        .catalog
        .table(tbl_name)
        .is_some_and(|t| t.col(name).is_some())
    {
      record_used_col(out, alias, name);
      matched = true;
    }
  }
  if !matched && !scope.in_subquery && outer_scope.len() == 1 && !scope.has_alias(outer_scope[0].0)
  {
    record_used_col(out, outer_scope[0].0, name);
  }
}

pub(super) fn collect_used_col(
  catalog: &Catalog,
  proj_li: &[SelectItem<BoundStmt>],
  from_li: &[TableRef],
  pred_li: &[Expr<BoundStmt>],
  order_li: &[OrderItem<BoundStmt>],
) -> HashMap<String, HashSet<String>> {
  let mut out: HashMap<String, HashSet<String>> = HashMap::new();
  let outer_scope: Vec<(&str, &str)> = from_li
    .iter()
    .map(|r| (r.alias.as_deref().unwrap_or(&r.name), r.name.as_str()))
    .collect();
  let scope = Scope::new(catalog);
  let mut rec = |sc: &Scope<'_>, q: Option<&str>, name: &str, allow_unqual: bool| {
    record_scope_col(&outer_scope, sc, q, name, allow_unqual, &mut out);
    ControlFlow::Continue(())
  };
  for item in proj_li {
    let _ = walk_expr_free_col(&item.expr, &scope, &mut rec);
  }
  for pred in pred_li {
    let _ = walk_expr_free_col(pred, &scope, &mut rec);
  }
  for ord in order_li {
    let _ = walk_expr_free_col(&ord.expr, &scope, &mut rec);
  }
  out
}

pub(crate) fn collect_bound_select_used_col(
  catalog: &Catalog,
  sel: &BoundSelect,
) -> HashMap<String, HashSet<String>> {
  let mut out: HashMap<String, HashSet<String>> = HashMap::new();
  let outer_scope: Vec<(&str, &str)> = sel
    .step_li
    .iter()
    .map(|s| (s.alias.as_str(), s.table.as_str()))
    .collect();
  let scope = Scope::new(catalog);
  let mut rec = |sc: &Scope<'_>, q: Option<&str>, name: &str, allow_unqual: bool| {
    record_scope_col(&outer_scope, sc, q, name, allow_unqual, &mut out);
    ControlFlow::Continue(())
  };
  for item in &sel.proj_li {
    let _ = walk_expr_free_col(&item.expr, &scope, &mut rec);
  }
  for ord in &sel.order_li {
    let _ = walk_expr_free_col(&ord.expr, &scope, &mut rec);
  }
  let _ = walk_step_li_free_col(&sel.step_li, &scope, &mut rec);
  for step in &sel.step_li {
    if matches!(step.access, TableAccess::Union { .. })
      && let Some(set) = out.get_mut(&step.alias)
      && let Some(tbl) = catalog.table(&step.table)
    {
      set.insert(tbl.pk_col.clone());
    }
  }
  out
}
