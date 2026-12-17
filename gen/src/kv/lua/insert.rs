use std::fmt::Write;

use ihash::HashSet;

use super::{
  EmitCtx,
  dml::{build_insert_row_lit, emit_dml_void_ret, is_nextval_expr},
  expr::emit_expr_for_type,
  proj::{emit_proj_row, is_guaranteed_non_null},
  proj_field_name,
  table::{idx_has_nullable_col, partial_guard_expr},
  update::{RowUpdateSpec, emit_row_update_core},
  usage::is_pk_only_returning,
};
use crate::{
  Error, Result,
  kv::{
    plan::{BoundAssign, BoundConflict, BoundExpr, BoundInsert, BoundInsertSource, BoundStmt},
    schema::TableDef,
  },
  sql::ast::{ConflictAction, FnRet},
};

struct InsertBodySpec<'a> {
  ins: &'a BoundInsert,
  indent: &'a str,
  is_return: bool,
  cte_name: Option<&'a str>,
  pre_declared_cte: bool,
}

struct CteRowSpec<'a> {
  ins: &'a BoundInsert,
  tbl: &'a TableDef,
  r_var: &'a str,
  cte_name: &'a str,
  indent: &'a str,
  nil_guarded: bool,
  pre_declared: bool,
}

pub(super) fn emit_insert(
  out: &mut String,
  ctx: &mut EmitCtx<'_>,
  ins: &BoundInsert,
  indent: &str,
  is_return: bool,
  cte_name: Option<&str>,
) -> Result<()> {
  let guarded_cte_li: Vec<&str> = match &ins.source {
    BoundInsertSource::Values(_) => Vec::new(),
    BoundInsertSource::CteSelect { cte_li, .. } => cte_li
      .iter()
      .filter(|c| ctx.nil_guarded_cte_set.contains(c.as_str()))
      .map(String::as_str)
      .collect(),
  };

  if !guarded_cte_li.is_empty() {
    if cte_name.is_some() || !is_return {
      if let Some(cn) = cte_name {
        let _ = writeln!(out, "{indent}local cte_{cn} = nil");
      }
      let cond = guarded_cte_li
        .iter()
        .map(|c| format!("cte_{c}"))
        .collect::<Vec<_>>()
        .join(" and ");
      let _ = writeln!(out, "{indent}if {cond} then");
      let sub_ind = format!("{indent}  ");
      let spec = InsertBodySpec {
        ins,
        indent: &sub_ind,
        is_return,
        cte_name,
        pre_declared_cte: cte_name.is_some(),
      };
      emit_insert_body(out, ctx, spec)?;
      let _ = writeln!(out, "{indent}end");
      return Ok(());
    }
    let cond = guarded_cte_li
      .iter()
      .map(|c| format!("not cte_{c}"))
      .collect::<Vec<_>>()
      .join(" or ");
    let empty_ret = if matches!(ctx.ret, FnRet::Void) && ins.returning_li.is_empty() {
      ""
    } else if matches!(ctx.ret, FnRet::SetOf(_) | FnRet::Table(_)) {
      " {}"
    } else {
      " nil"
    };
    let _ = writeln!(out, "{indent}if {cond} then return{empty_ret} end");
  }

  emit_insert_body(
    out,
    ctx,
    InsertBodySpec {
      ins,
      indent,
      is_return,
      cte_name,
      pre_declared_cte: false,
    },
  )
}

fn emit_insert_body(
  out: &mut String,
  ctx: &mut EmitCtx<'_>,
  spec: InsertBodySpec<'_>,
) -> Result<()> {
  let InsertBodySpec {
    ins,
    indent,
    is_return,
    cte_name,
    pre_declared_cte,
  } = spec;
  let tbl = ctx.catalog.table(&ins.table).expect("validated table");
  let id_n = ctx.next_id();
  let r_var = format!("ins_{id_n}");

  let mut val_pair_li = Vec::with_capacity(ins.col_li.len());
  match &ins.source {
    BoundInsertSource::Values(val_li) => {
      for (col_name, expr) in ins.col_li.iter().zip(val_li.iter()) {
        let ty = tbl.col(col_name).map(|c| c.ty);
        let non_null = is_guaranteed_non_null(ctx, expr);
        let ex_lua = emit_expr_for_type(out, ctx, expr, ty, indent)?;
        val_pair_li.push((col_name.as_str(), ex_lua, non_null));
      }
    }
    BoundInsertSource::CteSelect { cte_li, proj_li } => {
      let focused = (cte_li.len() == 1) && ctx.focus_alias(&cte_li[0]);
      let res = (|| -> Result<()> {
        for (col_name, expr) in ins.col_li.iter().zip(proj_li.iter()) {
          let ty = tbl.col(col_name).map(|c| c.ty);
          let non_null = is_guaranteed_non_null(ctx, expr);
          let ex_lua = emit_expr_for_type(out, ctx, expr, ty, indent)?;
          val_pair_li.push((col_name.as_str(), ex_lua, non_null));
        }
        Ok(())
      })();
      if focused {
        ctx.pop_alias();
      }
      res?;
    }
  }

  if ins.table == "audit_log" && ins.col_li.iter().any(|c| c == "dispatch") {
    return Err(Error::Check(
      "audit dispatch is reserved for generated triggers".to_owned(),
    ));
  }
  let explicit_pk = ins.col_li.iter().any(|c| c == &tbl.pk_col)
    || tbl
      .col(&tbl.pk_col)
      .and_then(|c| c.default.as_ref())
      .is_some_and(|e| !is_nextval_expr(e));
  let tbl_lit = build_insert_row_lit(out, ctx, tbl, &val_pair_li, indent)?;

  if let Some(BoundConflict { index_idx, action }) = &ins.conflict {
    let (ukey_hash, ukey_fn, has_inc) = if let Some(idx_pos) = index_idx {
      let idx = &tbl.index_li[*idx_pos];
      (
        format!("'u:{}'", idx.name),
        format!("T_{}.uk_{}", tbl.name, idx.name),
        !idx.u_include_li.is_empty(),
      )
    } else {
      ("nil".to_owned(), "nil".to_owned(), false)
    };
    let inc_arg = if has_inc { ", true" } else { "" };
    let conflict_is_pk = index_idx.is_none();
    let has_other_unique = tbl
      .index_li
      .iter()
      .enumerate()
      .any(|(p, i)| i.unique && *index_idx != Some(p));
    let check_other_pk = explicit_pk && !conflict_is_pk;
    let need_extra_guard = has_other_unique || check_other_pk;

    match action {
      ConflictAction::Select => {
        if is_pk_only_returning(ctx.catalog, &ins.table, &ins.returning_li) {
          if !need_extra_guard {
            let _ = writeln!(
              out,
              "{indent}local {r_var} = row_intern_pk(T_{}, {ukey_hash}, {ukey_fn}, {tbl_lit}{inc_arg})",
              tbl.name
            );
          } else {
            let row_tmp = format!("row_{id_n}");
            let _ = writeln!(out, "{indent}local {row_tmp} = {tbl_lit}");
            let _ = writeln!(
              out,
              "{indent}local {r_var} = row_hit(T_{}, {ukey_hash}, {ukey_fn}, {row_tmp}{inc_arg})",
              tbl.name
            );
            let _ = writeln!(out, "{indent}if not {r_var} then");
            let sub_ind = format!("{indent}  ");
            emit_unique_conflict_guard(
              out,
              ctx,
              tbl,
              &row_tmp,
              *index_idx,
              check_other_pk,
              &sub_ind,
            );
            let _ = writeln!(out, "{sub_ind}{r_var} = row_ins(T_{}, {row_tmp})", tbl.name);
            let _ = writeln!(out, "{indent}end");
          }
          if let Some(cn) = cte_name {
            let cv = format!("cte_{cn}");
            let cf = ins
              .returning_li
              .first()
              .map(proj_field_name)
              .unwrap_or(tbl.pk_col.as_str());
            if let Some(pk) = tbl.col(&tbl.pk_col) {
              ctx
                .cte_col_ty_map
                .insert((cn.to_owned(), cf.to_owned()), pk.ty);
            }
            if !pre_declared_cte {
              ctx
                .non_null_cte_col_set
                .insert((cn.to_owned(), cf.to_owned()));
              let scalar = format!("{cv}_{cf}");
              let _ = writeln!(out, "{indent}local {scalar} = {r_var}");
              ctx.push_alias_single(cn.to_owned(), None, cf.to_owned(), scalar.clone());
              ctx.scalar_cte_map.insert(cn.to_owned(), scalar);
              return Ok(());
            }
            let _ = writeln!(out, "{indent}{cv} = {{ {cf} = {r_var} }}");
            ctx.push_alias_col_li(cn.to_owned(), cv, HashSet::from_iter([cf.to_owned()]));
            ctx.nil_guarded_cte_set.insert(cn.to_owned());
            return Ok(());
          }
          if is_return {
            match ctx.ret {
              FnRet::SetOf(_) => {
                let _ = writeln!(out, "{indent}return {{ {r_var} }}");
              }
              FnRet::Table(_) => {
                let _ = writeln!(out, "{indent}return {{ {{ {r_var} }} }}");
              }
              FnRet::Void => {
                let _ = writeln!(out, "{indent}return");
              }
              FnRet::Scalar(_) => {
                let _ = writeln!(out, "{indent}return {r_var}");
              }
            }
          }
          return Ok(());
        }
        if !need_extra_guard {
          let _ = writeln!(
            out,
            "{indent}local {r_var} = row_intern(T_{}, {ukey_hash}, {ukey_fn}, {tbl_lit}{inc_arg})",
            tbl.name
          );
        } else {
          let hit_var = format!("hit_{id_n}");
          let cur_var = format!("cur_{id_n}");
          let _ = writeln!(out, "{indent}local {r_var} = {tbl_lit}");
          let _ = writeln!(
            out,
            "{indent}local {hit_var}, {cur_var} = row_hit_get(T_{}, {ukey_hash}, {ukey_fn}, {r_var}{inc_arg})",
            tbl.name
          );
          let _ = writeln!(out, "{indent}if {cur_var} then");
          let sub_ind = format!("{indent}  ");
          let _ = writeln!(out, "{sub_ind}{r_var} = {cur_var}");
          let _ = writeln!(out, "{indent}else");
          emit_unique_conflict_guard(out, ctx, tbl, &r_var, *index_idx, check_other_pk, &sub_ind);
          let _ = writeln!(out, "{sub_ind}row_ins(T_{}, {r_var})", tbl.name);
          let _ = writeln!(out, "{indent}end");
        }
        if let Some(cn) = cte_name {
          return emit_insert_cte_row(
            out,
            ctx,
            CteRowSpec {
              ins,
              tbl,
              r_var: &r_var,
              cte_name: cn,
              indent,
              nil_guarded: pre_declared_cte,
              pre_declared: pre_declared_cte,
            },
          );
        }
      }
      ConflictAction::Nothing => {
        if !need_extra_guard {
          let _ = writeln!(
            out,
            "{indent}local {r_var} = row_ins_nx(T_{}, {ukey_hash}, {ukey_fn}, {tbl_lit})",
            tbl.name
          );
        } else {
          let _ = writeln!(out, "{indent}local {r_var} = {tbl_lit}");
          let _ = writeln!(
            out,
            "{indent}if row_conflict(T_{}, {ukey_hash}, {ukey_fn}, {r_var}) then",
            tbl.name
          );
          let sub_ind = format!("{indent}  ");
          let _ = writeln!(out, "{sub_ind}{r_var} = nil");
          let _ = writeln!(out, "{indent}else");
          emit_unique_conflict_guard(out, ctx, tbl, &r_var, *index_idx, check_other_pk, &sub_ind);
          let _ = writeln!(out, "{sub_ind}row_ins(T_{}, {r_var})", tbl.name);
          let _ = writeln!(out, "{indent}end");
        }
        if cte_name.is_none() && is_return {
          let empty = match ctx.ret {
            FnRet::Void => "",
            FnRet::SetOf(_) | FnRet::Table(_) => " {}",
            FnRet::Scalar(_) => " nil",
          };
          let _ = writeln!(out, "{indent}if not {r_var} then return{empty} end");
        }
        if let Some(cn) = cte_name {
          return emit_insert_cte_row(
            out,
            ctx,
            CteRowSpec {
              ins,
              tbl,
              r_var: &r_var,
              cte_name: cn,
              indent,
              nil_guarded: true,
              pre_declared: pre_declared_cte,
            },
          );
        }
      }
      ConflictAction::Update { set_li, where_pred } => {
        let _ = writeln!(out, "{indent}local {r_var} = {tbl_lit}");
        let hit_var = format!("hit_id_{id_n}");
        let cur_var = format!("cur_{id_n}");
        let _ = writeln!(
          out,
          "{indent}local {hit_var}, {cur_var} = row_hit_get(T_{}, {ukey_hash}, {ukey_fn}, {r_var}{inc_arg})",
          tbl.name
        );
        let ok_var = where_pred.as_ref().map(|_| format!("ins_ok_{id_n}"));
        if let Some(ov) = &ok_var {
          let _ = writeln!(out, "{indent}local {ov} = true");
        }
        let _ = writeln!(out, "{indent}if {hit_var} then");
        let sub_ind = format!("{indent}  ");
        ctx.push_alias("excluded".to_owned(), Some(tbl.name.clone()), r_var.clone());
        ctx.push_alias(tbl.name.clone(), Some(tbl.name.clone()), cur_var.clone());
        let touched: HashSet<String> = set_li.iter().map(|a| a.col.clone()).collect();
        let pair_li: Vec<(&str, &BoundExpr<BoundStmt>)> = set_li
          .iter()
          .map(|a: &BoundAssign<BoundStmt>| (a.col.as_str(), &a.val))
          .collect();
        let need_r_assign = !ins.returning_li.is_empty() || cte_name.is_some();
        if let Some(wp) = where_pred {
          let wp_lua = super::expr::emit_cond_expr(out, ctx, wp, &sub_ind)?;
          let _ = writeln!(out, "{sub_ind}if {wp_lua} then");
          let mut_ind = format!("{sub_ind}  ");
          emit_row_update_core(
            out,
            ctx,
            RowUpdateSpec {
              tbl,
              row_var: &cur_var,
              set_li: &pair_li,
              touched: &touched,
              batch: None,
              scan: None,
              old_filter: (&[], None),
              ind: &mut_ind,
            },
          )?;
          if need_r_assign {
            let _ = writeln!(out, "{mut_ind}{r_var} = {cur_var}");
          }
          let _ = writeln!(out, "{sub_ind}else");
          if let Some(ov) = &ok_var {
            let _ = writeln!(out, "{mut_ind}{ov} = false");
          }
          let _ = writeln!(out, "{sub_ind}end");
        } else {
          emit_row_update_core(
            out,
            ctx,
            RowUpdateSpec {
              tbl,
              row_var: &cur_var,
              set_li: &pair_li,
              touched: &touched,
              batch: None,
              scan: None,
              old_filter: (&[], None),
              ind: &sub_ind,
            },
          )?;
          if need_r_assign {
            let _ = writeln!(out, "{sub_ind}{r_var} = {cur_var}");
          }
        }
        ctx.pop_alias();
        ctx.pop_alias();
        let _ = writeln!(out, "{indent}else");
        emit_unique_conflict_guard(out, ctx, tbl, &r_var, *index_idx, check_other_pk, &sub_ind);
        let _ = writeln!(out, "{sub_ind}row_ins(T_{}, {r_var})", tbl.name);
        let _ = writeln!(out, "{indent}end");

        if let Some(ov) = &ok_var {
          if cte_name.is_none() {
            if is_return {
              let empty = match ctx.ret {
                FnRet::Void => "",
                FnRet::SetOf(_) | FnRet::Table(_) => " {}",
                FnRet::Scalar(_) => " nil",
              };
              let _ = writeln!(out, "{indent}if not {ov} then return{empty} end");
            }
          } else if let Some(cn) = cte_name {
            let _ = writeln!(out, "{indent}if not {ov} then {r_var} = nil end");
            return emit_insert_cte_row(
              out,
              ctx,
              CteRowSpec {
                ins,
                tbl,
                r_var: &r_var,
                cte_name: cn,
                indent,
                nil_guarded: true,
                pre_declared: pre_declared_cte,
              },
            );
          }
        } else if let Some(cn) = cte_name {
          return emit_insert_cte_row(
            out,
            ctx,
            CteRowSpec {
              ins,
              tbl,
              r_var: &r_var,
              cte_name: cn,
              indent,
              nil_guarded: pre_declared_cte,
              pre_declared: pre_declared_cte,
            },
          );
        }
      }
    }
  } else {
    let _ = writeln!(out, "{indent}local {r_var} = {tbl_lit}");
    emit_unique_conflict_guard(out, ctx, tbl, &r_var, None, explicit_pk, indent);
    let _ = writeln!(out, "{indent}row_ins(T_{}, {r_var})", tbl.name);
    if let Some(cn) = cte_name {
      return emit_insert_cte_row(
        out,
        ctx,
        CteRowSpec {
          ins,
          tbl,
          r_var: &r_var,
          cte_name: cn,
          indent,
          nil_guarded: pre_declared_cte,
          pre_declared: pre_declared_cte,
        },
      );
    }
  }

  if is_return && cte_name.is_none() {
    if ins.returning_li.is_empty() {
      emit_dml_void_ret(out, ctx.ret, indent);
    } else {
      ctx.push_alias(tbl.name.clone(), Some(tbl.name.clone()), r_var);
      let ret_val = emit_proj_row(out, ctx, &ins.returning_li, indent)?;
      ctx.pop_alias();
      if matches!(ctx.ret, FnRet::SetOf(_) | FnRet::Table(_)) {
        let _ = writeln!(out, "{indent}return {{ {ret_val} }}");
      } else {
        let _ = writeln!(out, "{indent}return {ret_val}");
      }
    }
  }
  Ok(())
}

fn emit_unique_conflict_guard(
  out: &mut String,
  ctx: &mut EmitCtx<'_>,
  tbl: &TableDef,
  r_var: &str,
  skip_idx: Option<usize>,
  explicit_pk: bool,
  indent: &str,
) {
  if explicit_pk {
    let _ = writeln!(
      out,
      "{indent}if HEXISTS('t:{}', {r_var}.{}) == 1 then return redis.error_reply('ERR unique violation: {}_pkey') end",
      tbl.name, tbl.pk_col, tbl.name
    );
  }
  for (pos, idx) in tbl.index_li.iter().enumerate() {
    if !idx.unique || skip_idx == Some(pos) {
      continue;
    }
    let guard = partial_guard_expr(tbl, idx.partial.as_ref(), r_var);
    let nullable = idx_has_nullable_col(tbl, idx);
    if nullable || guard.is_some() {
      let uk_v = format!("ug_{pos}_{}", ctx.next_id());
      if let Some(g) = &guard {
        let _ = writeln!(
          out,
          "{indent}local {uk_v} = ({g}) and T_{}.uk_{}({r_var}) or nil",
          tbl.name, idx.name
        );
      } else {
        let _ = writeln!(
          out,
          "{indent}local {uk_v} = T_{}.uk_{}({r_var})",
          tbl.name, idx.name
        );
      }
      let _ = writeln!(
        out,
        "{indent}if {uk_v} ~= nil and HEXISTS('u:{}', {uk_v}) == 1 then return redis.error_reply('ERR unique violation: {}') end",
        idx.name, idx.name
      );
    } else {
      let _ = writeln!(
        out,
        "{indent}if HEXISTS('u:{}', T_{}.uk_{}({r_var})) == 1 then return redis.error_reply('ERR unique violation: {}') end",
        idx.name, tbl.name, idx.name, idx.name
      );
    }
  }
}

fn emit_insert_cte_row(
  out: &mut String,
  ctx: &mut EmitCtx<'_>,
  spec: CteRowSpec<'_>,
) -> Result<()> {
  let (ind, cn, r_var) = (spec.indent, spec.cte_name, spec.r_var);
  let cv = format!("cte_{cn}");
  let decl = if spec.pre_declared { "" } else { "local " };
  let guard_block = spec.nil_guarded && !spec.ins.returning_li.is_empty();
  if guard_block {
    if !spec.pre_declared {
      let _ = writeln!(out, "{ind}local {cv} = nil");
    }
    let _ = writeln!(out, "{ind}if {r_var} then");
  }
  let sub_ind = if guard_block {
    format!("{ind}  ")
  } else {
    ind.to_owned()
  };

  let name = &spec.tbl.name;
  ctx.push_alias(name.clone(), Some(name.clone()), r_var.to_owned());
  let pair_li = if spec.ins.returning_li.is_empty() {
    if let Some(pk) = spec.tbl.col(&spec.tbl.pk_col) {
      ctx
        .cte_col_ty_map
        .insert((cn.to_owned(), pk.name.clone()), pk.ty);
    }
    vec![(
      spec.tbl.pk_col.clone(),
      format!("{r_var}.{}", spec.tbl.pk_col),
    )]
  } else {
    let mut out_li = Vec::with_capacity(spec.ins.returning_li.len());
    for item in &spec.ins.returning_li {
      let field = proj_field_name(item).to_owned();
      let col_ty = super::expr::infer_expr_type(ctx, &item.expr);
      if let Some(ty) = col_ty {
        ctx
          .cte_col_ty_map
          .insert((cn.to_owned(), field.clone()), ty);
      }
      if !spec.nil_guarded
        && !spec.pre_declared
        && super::proj::is_guaranteed_non_null(ctx, &item.expr)
      {
        ctx
          .non_null_cte_col_set
          .insert((cn.to_owned(), field.clone()));
      }
      let val = super::expr::emit_expr_for_type(out, ctx, &item.expr, col_ty, &sub_ind)?;
      out_li.push((field, val));
    }
    out_li
  };
  ctx.pop_alias();

  if pair_li.len() == 1 && !spec.nil_guarded && !spec.pre_declared {
    let (cf, ret_val) = &pair_li[0];
    let scalar = format!("{cv}_{cf}");
    let _ = writeln!(out, "{ind}local {scalar} = {ret_val}");
    ctx.push_alias_single(cn.to_owned(), None, cf.clone(), scalar.clone());
    ctx.scalar_cte_map.insert(cn.to_owned(), scalar);
    return Ok(());
  }

  let kv_str = pair_li
    .iter()
    .map(|(f, v)| format!("{f} = {v}"))
    .collect::<Vec<_>>()
    .join(", ");
  let tbl_ctor = format!("{{ {kv_str} }}");
  if guard_block {
    let _ = writeln!(out, "{sub_ind}{cv} = {tbl_ctor}");
    let _ = writeln!(out, "{ind}end");
  } else if spec.nil_guarded {
    let _ = writeln!(out, "{ind}{decl}{cv} = {r_var} and {tbl_ctor} or nil");
  } else {
    let _ = writeln!(out, "{ind}{decl}{cv} = {tbl_ctor}");
  }
  let col_set: HashSet<String> = pair_li.into_iter().map(|(f, _)| f).collect();
  ctx.push_alias_col_li(cn.to_owned(), cv, col_set);
  if spec.nil_guarded || spec.pre_declared {
    ctx.nil_guarded_cte_set.insert(cn.to_owned());
  }
  Ok(())
}
