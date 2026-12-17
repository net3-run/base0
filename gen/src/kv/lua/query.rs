use std::{fmt::Write, mem::replace, slice::from_ref};

use ihash::{HashMap, HashMapExt, HashSet, HashSetExt};
use itoa::Buffer as ItoaBuf;

use super::{
  EmitCtx,
  aggregate::{
    AggPart, agg_call_part, count_arg, emit_count, emit_extreme, emit_sum, infer_select_expr_type,
  },
  batch::{BatchSelectSpec, try_emit_batch_select},
  count::emit_count_grouped,
  expr::{
    emit_cond_expr, emit_expr, emit_expr_for_type, emit_int_typed, emit_select_over_cte,
    emit_sort_tuple,
  },
  proj::{emit_cte_proj_row, emit_proj_row, emit_scalar_ret, format_cell, is_guaranteed_non_null},
  table::{col_hash_slice, col_non_null_cond, emit_ukey_expr},
  zscan::{
    WindowOp, ZScanSpec, cover_expr_li, decode_limit, decode_offset, emit_idx_eq_prefix,
    emit_window_call, emit_zwindow, extract_pk_from_zmember, try_emit_zfirst_col,
    try_zmember_col_expr, u_cover_expr_li,
  },
};
use crate::{
  Result,
  kv::{
    plan::{
      AdaptiveCand, BoundExpr, BoundSelect, BoundStmt, CountQueryPlan, IndexRange, ScanOrder,
      TableAccess, TableStep, scope::collect_bound_select_used_col,
    },
    schema::{IndexDef, TableDef},
  },
  sql::ast::{Expr, FnRet, SqlType},
};

#[derive(Clone, Copy)]
struct StepLoopSpec<'a> {
  step_li: &'a [TableStep],
  idx: usize,
  z_limit: Option<&'a str>,
  z_offset: Option<&'a str>,
  alias_col_map: Option<&'a HashMap<String, HashSet<String>>>,
  stop_var: Option<&'a str>,
  indent: &'a str,
}

pub(super) fn step_needs_sort(step: &TableStep, has_order: bool) -> bool {
  step.access.needs_sort(has_order)
}

fn wrap_single_ret(ctx: &EmitCtx<'_>, expr: &BoundExpr<BoundStmt>, val_lua: String) -> String {
  match ctx.ret {
    FnRet::Table(_) => format!("{{ {{ {} }} }}", format_cell(ctx, expr, val_lua)),
    FnRet::SetOf(_) => format!("{{ {} }}", format_cell(ctx, expr, val_lua)),
    _ => emit_scalar_ret(ctx, expr, val_lua),
  }
}

pub(super) fn emit_select(
  out: &mut String,
  ctx: &mut EmitCtx<'_>,
  sel: &BoundSelect,
  indent: &str,
  is_return: bool,
) -> Result<()> {
  let is_multi = matches!(ctx.ret, FnRet::SetOf(_) | FnRet::Table(_));
  let empty_ret = if is_multi { "{}" } else { "nil" };

  if let Some(cte_name) = &sel.cte_source {
    let cte_var = format!("cte_{cte_name}");
    let is_int = ctx.int_cte_set.contains(cte_name);
    let is_meta = sel
      .proj_li
      .iter()
      .all(|p| super::expr::is_cte_meta_expr(&p.expr, cte_name));
    if is_int && !is_meta && is_return {
      let _ = writeln!(out, "{indent}if {cte_var} <= 0 then return {empty_ret} end");
    } else if ctx.nil_guarded_cte_set.contains(cte_name) && !is_meta && is_return {
      let _ = writeln!(out, "{indent}if not {cte_var} then return {empty_ret} end");
    }
    let focused = ctx.focus_alias(cte_name);
    let res = (|| -> Result<()> {
      if sel.proj_li.len() == 1 {
        let val_lua =
          emit_select_over_cte(out, ctx, &sel.proj_li[0].expr, cte_name, &cte_var, indent)?;
        if is_return {
          if is_int && !is_meta && is_multi {
            let cell = format_cell(ctx, &sel.proj_li[0].expr, val_lua);
            let elem = if matches!(ctx.ret, FnRet::Table(_)) {
              format!("{{ {cell} }}")
            } else {
              cell
            };
            let ev = format!("ev_{}", ctx.next_id());
            let rv = format!("res_{}", ctx.next_id());
            let _ = writeln!(
              out,
              "{indent}local {ev} = {elem}\n{indent}local {rv} = {{}}\n{indent}for _ = 1, {cte_var} do {rv}[#{rv} + 1] = {ev} end\n{indent}return {rv}"
            );
          } else {
            let ret_lua = wrap_single_ret(ctx, &sel.proj_li[0].expr, val_lua);
            let _ = writeln!(out, "{indent}return {ret_lua}");
          }
        }
      } else if !sel.proj_li.is_empty() {
        let row_lit = emit_cte_proj_row(out, ctx, &sel.proj_li, cte_name, &cte_var, indent)?;
        if is_return {
          if is_int && !is_meta && is_multi {
            let rv_row = format!("r_{}", ctx.next_id());
            let rv = format!("res_{}", ctx.next_id());
            let _ = writeln!(
              out,
              "{indent}local {rv_row} = {row_lit}\n{indent}local {rv} = {{}}\n{indent}for _ = 1, {cte_var} do {rv}[#{rv} + 1] = {rv_row} end\n{indent}return {rv}"
            );
          } else if is_multi {
            let _ = writeln!(out, "{indent}return {{ {row_lit} }}");
          } else {
            let _ = writeln!(out, "{indent}return {row_lit}");
          }
        }
      }
      Ok(())
    })();
    if focused {
      ctx.pop_alias();
    }
    return res;
  }

  if matches!(
    sel.count_plan.as_deref(),
    Some(CountQueryPlan::Grouped { .. })
  ) {
    return emit_count_grouped(out, ctx, sel, is_return, indent);
  }

  let (lim_const, lim_expr) = decode_limit(out, ctx, sel.limit.as_ref(), indent)?;
  let (off_const, off_expr_raw) = decode_offset(out, ctx, sel.offset.as_ref(), indent)?;
  let off_expr = if off_const == Some(0) {
    None
  } else {
    off_expr_raw
  };

  if lim_const == Some(0) {
    if is_return {
      let _ = writeln!(out, "{indent}return {empty_ret}");
    }
    return Ok(());
  }

  if is_return
    && let Some(lv) = &lim_expr
    && lim_const.is_none()
  {
    let _ = writeln!(out, "{indent}if {lv} <= 0 then return {empty_ret} end");
  }

  let count = sel.group_by_li.is_empty().then(|| count_arg(sel)).flatten();
  let ungrouped_agg = sel
    .group_by_li
    .is_empty()
    .then(|| (sel.proj_li.len() == 1).then(|| agg_call_part(&sel.proj_li[0].expr)))
    .flatten()
    .flatten()
    .filter(|p| p.arg_li.len() == 1);
  if ungrouped_agg.is_some() && is_return {
    if off_const.is_some_and(|o| o >= 1) {
      let _ = writeln!(out, "{indent}return {empty_ret}");
      return Ok(());
    }
    if off_const.is_none()
      && let Some(ov) = &off_expr
    {
      let _ = writeln!(out, "{indent}if {ov} > 0 then return {empty_ret} end");
    }
  }
  if !sel.const_filter_li.is_empty() && is_return {
    let cf_empty = if let Some((_, cast_ty)) = count {
      let zero = emit_int_typed(ctx, 0, cast_ty.unwrap_or(SqlType::U64))?;
      wrap_single_ret(ctx, &sel.proj_li[0].expr, zero)
    } else if ungrouped_agg.is_some() {
      match ctx.ret {
        FnRet::Table(_) => "{ { NULL } }".to_owned(),
        FnRet::SetOf(_) => "{ NULL }".to_owned(),
        _ => empty_ret.to_owned(),
      }
    } else {
      empty_ret.to_owned()
    };
    let mut cond_li = Vec::with_capacity(sel.const_filter_li.len());
    for cf in &sel.const_filter_li {
      cond_li.push(emit_cond_expr(out, ctx, cf, indent)?);
    }
    let _ = writeln!(
      out,
      "{indent}if not ({}) then return {cf_empty} end",
      cond_li.join(" and ")
    );
  }

  if sel.always_empty {
    if is_return {
      if let Some((_, cast_ty)) = count {
        let zero = emit_int_typed(ctx, 0, cast_ty.unwrap_or(SqlType::U64))?;
        let ret_lua = wrap_single_ret(ctx, &sel.proj_li[0].expr, zero);
        let _ = writeln!(out, "{indent}return {ret_lua}");
      } else if ungrouped_agg.is_some() {
        let ret_lua = match ctx.ret {
          FnRet::Table(_) => "{ { NULL } }",
          FnRet::SetOf(_) => "{ NULL }",
          _ => empty_ret,
        };
        let _ = writeln!(out, "{indent}return {ret_lua}");
      } else {
        let _ = writeln!(out, "{indent}return {empty_ret}");
      }
    }
    return Ok(());
  }

  if let Some((arg, cast_ty)) = count {
    let value = emit_count(out, ctx, sel, arg, cast_ty, indent)?;
    if is_return {
      let ret_lua = wrap_single_ret(ctx, &sel.proj_li[0].expr, value);
      let _ = writeln!(out, "{indent}return {ret_lua}");
    }
    return Ok(());
  }

  if sel.step_li.is_empty() {
    if is_return && off_const.is_some_and(|o| o >= 1) {
      let _ = writeln!(out, "{indent}return {empty_ret}");
      return Ok(());
    }
    let val_lua = emit_proj_row(out, ctx, &sel.proj_li, indent)?;
    if is_return {
      let wrapped = if is_multi {
        format!("{{ {val_lua} }}")
      } else {
        val_lua
      };
      if let Some(ov) = &off_expr {
        let _ = writeln!(
          out,
          "{indent}if {ov} > 0 then return {empty_ret} end\n{indent}return {wrapped}"
        );
      } else {
        let _ = writeln!(out, "{indent}return {wrapped}");
      }
    }
    return Ok(());
  }

  if let Some(AggPart {
    name: agg_name,
    arg_li,
    cast_ty,
  }) = ungrouped_agg
  {
    match agg_name {
      "min" | "max" => {
        let best_var = format!("extreme_{}", ctx.next_id());
        let _ = writeln!(out, "{indent}local {best_var}");
        emit_extreme(
          out,
          ctx,
          sel,
          &arg_li[0],
          agg_name == "max",
          &best_var,
          indent,
        )?;
        let ret_expr = if let Some(ct) = cast_ty
          && let Some(src_ty) = infer_select_expr_type(ctx, sel, &arg_li[0])
          && src_ty != ct
          && src_ty.integer()
          && ct.integer()
        {
          let w = ct.fixed_size().expect("width");
          format!(
            "int_cast({best_var}, {w}, {}, {})",
            src_ty.signed(),
            ct.signed()
          )
        } else {
          best_var
        };
        if is_return {
          let ret_lua = wrap_single_ret(ctx, &sel.proj_li[0].expr, ret_expr);
          let _ = writeln!(out, "{indent}return {ret_lua}");
        }
        return Ok(());
      }
      "sum" => {
        let value = emit_sum(out, ctx, sel, &arg_li[0], cast_ty, indent)?;
        if is_return {
          let ret_lua = wrap_single_ret(ctx, &sel.proj_li[0].expr, value);
          let _ = writeln!(out, "{indent}return {ret_lua}");
        }
        return Ok(());
      }
      _ => {}
    }
  }

  let has_order = !sel.order_li.is_empty();
  let needs_sort = sel.step_li.iter().any(|s| step_needs_sort(s, has_order));

  if !is_multi
    && is_return
    && !needs_sort
    && !sel.distinct
    && off_expr.is_none()
    && sel.step_li.len() == 1
    && sel.step_li[0].post_filter_li.is_empty()
    && sel.proj_li.len() == 1
    && (lim_const == Some(1) || sel.limit.is_none())
    && let Some(call) = try_emit_zfirst_col(
      out,
      ctx,
      &sel.step_li[0],
      &sel.proj_li[0].expr,
      None,
      indent,
    )?
  {
    let ret_lua = emit_scalar_ret(ctx, &sel.proj_li[0].expr, call);
    let _ = writeln!(out, "{indent}return {ret_lua}");
    return Ok(());
  }

  let alias_col_map = collect_bound_select_used_col(ctx.catalog, sel);
  let bounded_cap =
    (is_multi && is_return && ctx.bounded && sel.limit.is_none()).then_some(ctx.max_limit);

  let batch_sort_join = needs_sort
    && sel.step_li.len() >= 2
    && !sel.distinct
    && lim_expr.is_none()
    && off_expr.is_none();
  if is_multi
    && is_return
    && (!needs_sort || batch_sort_join)
    && try_emit_batch_select(
      out,
      ctx,
      BatchSelectSpec {
        sel,
        lim_expr: lim_expr.as_deref(),
        off_expr: off_expr.as_deref(),
        bounded_cap,
        alias_col_map: &alias_col_map,
        sort_after: batch_sort_join,
        indent,
      },
    )?
  {
    return Ok(());
  }

  if needs_sort {
    return emit_sorted_select(
      out,
      ctx,
      SortSelectSpec {
        sel,
        is_multi,
        is_return,
        lim_const,
        lim_expr: lim_expr.as_deref(),
        off_const,
        off_expr: off_expr.as_deref(),
        bounded_cap,
        alias_col_map: &alias_col_map,
        indent,
      },
    );
  }

  let single_row_table_ret = is_multi
    && is_return
    && !sel.distinct
    && off_expr.is_none()
    && (lim_expr.is_none() || lim_const.is_some_and(|n| n >= 1))
    && sel.step_li.len() == 1
    && matches!(
      sel.step_li[0].access,
      TableAccess::PkGet { .. } | TableAccess::UniqueGet { .. }
    );
  let res_var = (is_multi && !single_row_table_ret).then(|| format!("res_{}", ctx.next_id()));
  let rn_var = (is_multi && !single_row_table_ret).then(|| format!("rn_{}", ctx.next_id()));
  let can_push_limit = !sel.distinct
    && sel.step_li.len() == 1
    && sel.step_li[0].post_filter_li.is_empty()
    && matches!(
      sel.step_li[0].access,
      TableAccess::IndexScan { .. } | TableAccess::PkScan { .. }
    );
  let scalar_limit = (!is_multi && can_push_limit && lim_expr.is_none()).then_some("1");
  let probe_limit = (is_multi && can_push_limit && lim_expr.is_none())
    .then(|| bounded_cap.map(|c| (c + 1).to_string()))
    .flatten();
  let z_limit = can_push_limit
    .then(|| {
      lim_expr
        .as_deref()
        .or(probe_limit.as_deref())
        .or(scalar_limit)
    })
    .flatten();
  let z_offset = can_push_limit.then_some(off_expr.as_deref()).flatten();

  if let (Some(rv), Some(rn)) = (&res_var, &rn_var) {
    let _ = writeln!(out, "{indent}local {rv}, {rn} = {{}}, 0");
  }
  let skip_var = (!can_push_limit && off_expr.is_some()).then(|| format!("skip_{}", ctx.next_id()));
  if let Some(sv) = &skip_var {
    let _ = writeln!(out, "{indent}local {sv} = 0");
  }
  let seen_d = sel.distinct.then(|| format!("seen_d_{}", ctx.next_id()));
  if let Some(sd) = &seen_d {
    let _ = writeln!(out, "{indent}local {sd} = {{}}");
  }

  emit_step_loop_with_col_map(
    out,
    ctx,
    StepLoopSpec {
      step_li: &sel.step_li,
      idx: 0,
      z_limit,
      z_offset,
      alias_col_map: Some(&alias_col_map),
      stop_var: None,
      indent,
    },
    &mut |inner_out, c_ctx, ind| {
      let row_expr = emit_proj_row(inner_out, c_ctx, &sel.proj_li, ind)?;
      let emit_keep = |k_out: &mut String, k_ctx: &mut EmitCtx<'_>, k_ind: &str, emit_val: &str| {
        let _ = k_ctx;
        let mut bi = k_ind.to_owned();
        if let (Some(sv), Some(ov)) = (&skip_var, &off_expr) {
          let _ = writeln!(k_out, "{bi}if {sv} < {ov} then {sv} = {sv} + 1 else");
          bi.push_str("  ");
        }
        if let (Some(rv), Some(rn)) = (&res_var, &rn_var) {
          let _ = writeln!(k_out, "{bi}{rn} = {rn} + 1; {rv}[{rn}] = {emit_val}");
          if lim_expr.is_none()
            && let Some(cap) = bounded_cap
          {
            let _ = writeln!(
              k_out,
              "{bi}if {rn} > {cap} then error('result exceeds max_limit') end"
            );
          }
          if let Some(lv) = &lim_expr
            && !can_push_limit
          {
            let _ = writeln!(k_out, "{bi}if {rn} >= {lv} then return {rv} end");
          } else if can_push_limit && lim_const == Some(1) {
            let _ = writeln!(k_out, "{bi}return {rv}");
          }
        } else if single_row_table_ret {
          let _ = writeln!(k_out, "{bi}return {{ {emit_val} }}");
        } else if is_return {
          let _ = writeln!(k_out, "{bi}return {emit_val}");
        }
        if skip_var.is_some() {
          bi.truncate(bi.len() - 2);
          let _ = writeln!(k_out, "{bi}end");
        }
        Ok(())
      };
      if let Some(sd) = &seen_d {
        let dv = format!("dv_{}", c_ctx.next_id());
        let _ = writeln!(inner_out, "{ind}local {dv} = {row_expr}");
        emit_distinct_guard(inner_out, c_ctx, sel, sd, &dv, ind, |o, c, i| {
          emit_keep(o, c, i, &dv)
        })
      } else {
        emit_keep(inner_out, c_ctx, ind, &row_expr)
      }
    },
  )?;

  if is_return {
    if let Some(rv) = &res_var {
      let _ = writeln!(out, "{indent}return {rv}");
    } else if single_row_table_ret {
      let _ = writeln!(out, "{indent}return {{}}");
    } else {
      let _ = writeln!(out, "{indent}return nil");
    }
  }
  Ok(())
}

fn emit_distinct_guard(
  out: &mut String,
  ctx: &mut EmitCtx<'_>,
  sel: &BoundSelect,
  seen_d: &str,
  dv: &str,
  indent: &str,
  body: impl FnOnce(&mut String, &mut EmitCtx<'_>, &str) -> Result<()>,
) -> Result<()> {
  let n = sel.proj_li.len();
  if n > 1 {
    let mut parent = seen_d.to_owned();
    for k in 1..n {
      let map_v = format!("dm_{}", ctx.next_id());
      let _ = writeln!(
        out,
        "{indent}local {map_v} = {parent}[{dv}[{k}]]\n{indent}if not {map_v} then {map_v} = {{}}; {parent}[{dv}[{k}]] = {map_v} end"
      );
      parent = map_v;
    }
    let _ = writeln!(out, "{indent}if not {parent}[{dv}[{n}]] then");
    let sub_ind = format!("{indent}  ");
    let _ = writeln!(out, "{sub_ind}{parent}[{dv}[{n}]] = true");
    body(out, ctx, &sub_ind)?;
    let _ = writeln!(out, "{indent}end");
    return Ok(());
  }
  let elem = if matches!(ctx.ret, FnRet::Table(_)) {
    format!("{dv}[1]")
  } else {
    dv.to_owned()
  };
  let dk = format!("dk_{}", ctx.next_id());
  if infer_select_expr_type(ctx, sel, &sel.proj_li[0].expr) == Some(SqlType::Inet) {
    let _ = writeln!(
      out,
      "{indent}local {dk} = (({elem} == nil or {elem} == '') and NULL or {elem})"
    );
  } else {
    let _ = writeln!(
      out,
      "{indent}local {dk} = ({elem} == nil and NULL or {elem})"
    );
  }
  let _ = writeln!(out, "{indent}if not {seen_d}[{dk}] then");
  let sub_ind = format!("{indent}  ");
  let _ = writeln!(out, "{sub_ind}{seen_d}[{dk}] = true");
  body(out, ctx, &sub_ind)?;
  let _ = writeln!(out, "{indent}end");
  Ok(())
}

struct SortSelectSpec<'a> {
  sel: &'a BoundSelect,
  is_multi: bool,
  is_return: bool,
  lim_const: Option<u64>,
  lim_expr: Option<&'a str>,
  off_const: Option<u64>,
  off_expr: Option<&'a str>,
  bounded_cap: Option<u32>,
  alias_col_map: &'a HashMap<String, HashSet<String>>,
  indent: &'a str,
}

fn order_determined_by_proj(sel: &BoundSelect) -> bool {
  fn col_projected(sel: &BoundSelect, q: Option<&str>, name: &str) -> bool {
    sel.proj_li.iter().any(|p| {
      matches!(
        &p.expr,
        Expr::Col { qualifier: pq, name: pn }
          if pn == name && (q.is_none() || (pq.is_none() && sel.step_li.len() == 1) || pq.as_deref() == q)
      )
    })
  }
  fn expr_cols_projected(sel: &BoundSelect, expr: &BoundExpr<BoundStmt>) -> bool {
    match expr {
      Expr::Col { qualifier, name } => col_projected(sel, qualifier.as_deref(), name),
      Expr::Neg(e)
      | Expr::Not(e)
      | Expr::Cast { expr: e, .. }
      | Expr::IsNull { expr: e, .. }
      | Expr::CountDistinct(e) => expr_cols_projected(sel, e),
      Expr::Binary { lhs, rhs, .. } => {
        expr_cols_projected(sel, lhs) && expr_cols_projected(sel, rhs)
      }
      Expr::Call { arg_li, .. } | Expr::Tuple(arg_li) => {
        arg_li.iter().all(|a| expr_cols_projected(sel, a))
      }
      Expr::In { expr, list, .. } => {
        expr_cols_projected(sel, expr) && list.iter().all(|a| expr_cols_projected(sel, a))
      }
      Expr::Int(_)
      | Expr::Str(_)
      | Expr::Bool(_)
      | Expr::Null
      | Expr::Param(_)
      | Expr::NowEpoch => true,
      Expr::Subquery(_) | Expr::Exists(_) => false,
    }
  }
  fn same_pure_expr(a: &BoundExpr<BoundStmt>, b: &BoundExpr<BoundStmt>) -> bool {
    match (a, b) {
      (Expr::Param(x), Expr::Param(y)) => x == y,
      (
        Expr::Col {
          qualifier: q1,
          name: n1,
        },
        Expr::Col {
          qualifier: q2,
          name: n2,
        },
      ) => q1 == q2 && n1 == n2,
      (Expr::Int(x), Expr::Int(y)) => x == y,
      (Expr::Str(x), Expr::Str(y)) => x == y,
      (Expr::Bool(x), Expr::Bool(y)) => x == y,
      (Expr::Null, Expr::Null) | (Expr::NowEpoch, Expr::NowEpoch) => true,
      (Expr::Neg(x), Expr::Neg(y)) | (Expr::Not(x), Expr::Not(y)) => same_pure_expr(x, y),
      (Expr::Cast { expr: e1, ty: t1 }, Expr::Cast { expr: e2, ty: t2 }) => {
        t1 == t2 && same_pure_expr(e1, e2)
      }
      (
        Expr::IsNull {
          expr: e1,
          negated: n1,
        },
        Expr::IsNull {
          expr: e2,
          negated: n2,
        },
      ) => n1 == n2 && same_pure_expr(e1, e2),
      (
        Expr::Call {
          name: n1,
          arg_li: a1,
        },
        Expr::Call {
          name: n2,
          arg_li: a2,
        },
      ) => n1 == n2 && a1.len() == a2.len() && a1.iter().zip(a2).all(|(x, y)| same_pure_expr(x, y)),
      (Expr::CountDistinct(a1), Expr::CountDistinct(a2)) => same_pure_expr(a1, a2),
      (Expr::Tuple(a1), Expr::Tuple(a2)) => {
        a1.len() == a2.len() && a1.iter().zip(a2).all(|(x, y)| same_pure_expr(x, y))
      }
      (
        Expr::Binary {
          op: o1,
          lhs: l1,
          rhs: r1,
        },
        Expr::Binary {
          op: o2,
          lhs: l2,
          rhs: r2,
        },
      ) => o1 == o2 && same_pure_expr(l1, l2) && same_pure_expr(r1, r2),
      _ => false,
    }
  }
  sel.order_li.iter().all(|o| {
    sel.proj_li.iter().any(|p| same_pure_expr(&p.expr, &o.expr))
      || expr_cols_projected(sel, &o.expr)
  })
}

fn emit_sorted_select(
  out: &mut String,
  ctx: &mut EmitCtx<'_>,
  spec: SortSelectSpec<'_>,
) -> Result<()> {
  let SortSelectSpec {
    sel,
    is_multi,
    is_return,
    lim_const,
    lim_expr,
    off_const,
    off_expr,
    bounded_cap,
    alias_col_map,
    indent,
  } = spec;
  if !is_multi && off_expr.is_none() {
    let bk = format!("bk_{}", ctx.next_id());
    let bv = format!("bv_{}", ctx.next_id());
    let _ = writeln!(out, "{indent}local {bk}, {bv} = nil, nil");
    emit_step_loop_with_col_map(
      out,
      ctx,
      StepLoopSpec {
        step_li: &sel.step_li,
        idx: 0,
        z_limit: None,
        z_offset: None,
        alias_col_map: Some(alias_col_map),
        stop_var: None,
        indent,
      },
      &mut |inner_out, c_ctx, ind| {
        let sort_key = emit_sort_tuple(inner_out, c_ctx, &sel.order_li, ind)?;
        let row_expr = emit_proj_row(inner_out, c_ctx, &sel.proj_li, ind)?;
        let sk_var = format!("skv_{}", c_ctx.next_id());
        let _ = writeln!(inner_out, "{ind}local {sk_var} = {sort_key}");
        let _ = writeln!(
          inner_out,
          "{ind}if {bk} == nil or {sk_var} < {bk} then {bk}, {bv} = {sk_var}, {row_expr} end"
        );
        Ok(())
      },
    )?;
    if is_return {
      let _ = writeln!(out, "{indent}return {bv}");
    }
    return Ok(());
  }

  let eff_lim_const = if !is_multi { Some(1) } else { lim_const };
  let eff_lim_str = if !is_multi {
    Some("1".to_owned())
  } else {
    lim_expr.map(str::to_owned)
  };
  let post_distinct_sort = sel.distinct && !order_determined_by_proj(sel);
  let heap_lim = if post_distinct_sort {
    None
  } else {
    match (eff_lim_str.as_deref(), eff_lim_const, off_expr, off_const) {
      (Some(_), Some(l), Some(_), Some(o)) => {
        Some(ItoaBuf::new().format(l.saturating_add(o)).to_owned())
      }
      (Some(ls), _, Some(os), _) => {
        let hl = format!("hlim_{}", ctx.next_id());
        let _ = writeln!(out, "{indent}local {hl} = {ls} + {os}");
        Some(hl)
      }
      (Some(ls), _, None, _) => Some(ls.to_owned()),
      (None, ..) => None,
    }
  };

  // Detect fast-reject leading fixed-width NOT NULL non-signed key for Top-K.
  let fast_lead = (!sel.distinct)
    .then(|| {
      heap_lim.as_ref().and_then(|_| {
        let ord0 = sel.order_li.first()?;
        let Expr::Col { qualifier, name } = &ord0.expr else {
          return None;
        };
        let tbl = sel.step_li.iter().find_map(|s| {
          if qualifier.as_deref().is_none_or(|q| q == s.alias) {
            ctx
              .catalog
              .table(&s.table)
              .filter(|t| t.col(name).is_some())
          } else {
            None
          }
        })?;
        let col = tbl.col(name)?;
        (col.not_null && col.ty.fixed_size().is_some() && !col.ty.signed()).then_some((
          &ord0.expr,
          ord0.asc,
          sel.order_li.len() == 1,
        ))
      })
    })
    .flatten();

  // Check if late materialization applies on single-step covered-sort IndexScan.
  let late_mat = if heap_lim.is_some()
    && !sel.distinct
    && let [step] = sel.step_li.as_slice()
    && let TableAccess::IndexScan { index_idx, .. } = &step.access
  {
    let tbl = ctx.catalog.table(&step.table).expect("table");
    let idx_def = &tbl.index_li[*index_idx];
    let ord_cov = sel
      .order_li
      .iter()
      .all(|o| collect_col_ok(tbl, idx_def, step, &o.expr));
    let filt_cov = step
      .post_filter_li
      .iter()
      .all(|f| collect_col_ok(tbl, idx_def, step, f));
    let proj_cov = alias_col_map
      .get(&step.alias)
      .and_then(|cs| cover_expr_li(tbl, idx_def, "m", cs))
      .is_some();
    (ord_cov && filt_cov && !proj_cov).then_some((step, tbl, idx_def))
  } else {
    None
  };

  let sort_li = format!("sort_{}", ctx.next_id());
  let sn_var = format!("sn_{}", ctx.next_id());
  let _ = writeln!(out, "{indent}local {sort_li}, {sn_var} = {{}}, 0");
  let seen_d = (sel.distinct && !post_distinct_sort).then(|| format!("seen_d_{}", ctx.next_id()));
  if let Some(sd) = &seen_d {
    let _ = writeln!(out, "{indent}local {sd} = {{}}");
  }

  let sort_col_map = if let Some((step, tbl, _)) = late_mat {
    let mut map = HashMap::new();
    let mut req = HashSet::new();
    req.insert(tbl.pk_col.clone());
    for o in &sel.order_li {
      collect_col_set(&o.expr, &mut req);
    }
    for f in &step.post_filter_li {
      collect_col_set(f, &mut req);
    }
    map.insert(step.alias.clone(), req);
    Some(map)
  } else {
    None
  };
  let loop_map = sort_col_map.as_ref().unwrap_or(alias_col_map);

  emit_step_loop_with_col_map(
    out,
    ctx,
    StepLoopSpec {
      step_li: &sel.step_li,
      idx: 0,
      z_limit: None,
      z_offset: None,
      alias_col_map: Some(loop_map),
      stop_var: None,
      indent,
    },
    &mut |inner_out, c_ctx, ind| {
      if let Some(sd) = &seen_d {
        let row_expr = emit_proj_row(inner_out, c_ctx, &sel.proj_li, ind)?;
        let pv = format!("pv_{}", c_ctx.next_id());
        let _ = writeln!(inner_out, "{ind}local {pv} = {row_expr}");
        return emit_distinct_guard(
          inner_out,
          c_ctx,
          sel,
          sd,
          &pv,
          ind,
          |g_out, g_ctx, g_ind| {
            let sort_key = emit_sort_tuple(g_out, g_ctx, &sel.order_li, g_ind)?;
            if let Some(lim) = &heap_lim {
              let key = format!("key_{}", g_ctx.next_id());
              let _ = writeln!(g_out, "{g_ind}local {key} = {sort_key}");
              let _ = writeln!(
                g_out,
                "{g_ind}if #{sort_li} < {lim} or {key} < {sort_li}[1].k then top_put({sort_li}, {lim}, {key}, {pv}) end"
              );
            } else {
              let _ = writeln!(
                g_out,
                "{g_ind}{sn_var} = {sn_var} + 1; {sort_li}[{sn_var}] = {{ k = {sort_key}, v = {pv} }}"
              );
            }
            Ok(())
          },
        );
      }
      if let Some(lim) = &heap_lim {
        let emit_top_val = |io: &mut String, cc: &mut EmitCtx<'_>, vind: &str| -> Result<String> {
          if let Some((step, tbl, _)) = late_mat {
            let b = cc.resolve_alias_bind(Some(&step.alias)).expect("step");
            Ok(
              b.col_override(&tbl.pk_col)
                .map(str::to_owned)
                .unwrap_or_else(|| format!("{}.{}", b.lua_var, tbl.pk_col)),
            )
          } else {
            emit_proj_row(io, cc, &sel.proj_li, vind)
          }
        };
        if let Some((lead_expr, asc, single_key)) = fast_lead {
          let lead_raw = emit_expr(inner_out, c_ctx, lead_expr, ind)?;
          let k0 = format!("k0_{}", c_ctx.next_id());
          let _ = writeln!(inner_out, "{ind}local {k0} = {lead_raw}");
          let fast_cmp = match (asc, single_key) {
            (true, true) => format!("{k0} < {sort_li}[1].k0"),
            (true, false) => format!("{k0} <= {sort_li}[1].k0"),
            (false, true) => format!("{k0} > {sort_li}[1].k0"),
            (false, false) => format!("{k0} >= {sort_li}[1].k0"),
          };
          let _ = writeln!(inner_out, "{ind}if #{sort_li} < {lim} or {fast_cmp} then");
          let sub = format!("{ind}  ");
          let sort_key = emit_sort_tuple(inner_out, c_ctx, &sel.order_li, &sub)?;
          let key = format!("key_{}", c_ctx.next_id());
          let _ = writeln!(inner_out, "{sub}local {key} = {sort_key}");
          let put_ind = if single_key {
            sub.clone()
          } else {
            let _ = writeln!(
              inner_out,
              "{sub}if #{sort_li} < {lim} or {key} < {sort_li}[1].k then"
            );
            format!("{sub}  ")
          };
          let val = emit_top_val(inner_out, c_ctx, &put_ind)?;
          let _ = writeln!(
            inner_out,
            "{put_ind}top_put({sort_li}, {lim}, {key}, {val}, {k0})"
          );
          if !single_key {
            let _ = writeln!(inner_out, "{sub}end");
          }
          let _ = writeln!(inner_out, "{ind}end");
        } else {
          let sort_key = emit_sort_tuple(inner_out, c_ctx, &sel.order_li, ind)?;
          let key = format!("key_{}", c_ctx.next_id());
          let _ = writeln!(inner_out, "{ind}local {key} = {sort_key}");
          let _ = writeln!(
            inner_out,
            "{ind}if #{sort_li} < {lim} or {key} < {sort_li}[1].k then"
          );
          let sub = format!("{ind}  ");
          let val = emit_top_val(inner_out, c_ctx, &sub)?;
          let _ = writeln!(
            inner_out,
            "{sub}top_put({sort_li}, {lim}, {key}, {val})\n{ind}end"
          );
        }
      } else {
        let sort_key = emit_sort_tuple(inner_out, c_ctx, &sel.order_li, ind)?;
        let row = emit_proj_row(inner_out, c_ctx, &sel.proj_li, ind)?;
        let _ = writeln!(
          inner_out,
          "{ind}{sn_var} = {sn_var} + 1; {sort_li}[{sn_var}] = {{ k = {sort_key}, v = {row} }}"
        );
      }
      Ok(())
    },
  )?;

  if is_return {
    if post_distinct_sort {
      let _ = writeln!(out, "{indent}table.sort({sort_li}, cmp_k)");
      let sd = format!("seen_d_{}", ctx.next_id());
      let _ = writeln!(out, "{indent}local {sd} = {{}}");
      let skip_var = off_expr.map(|_| format!("skip_{}", ctx.next_id()));
      if let Some(sk) = &skip_var {
        let _ = writeln!(out, "{indent}local {sk} = 0");
      }
      let out_var = is_multi.then(|| format!("res_{}", ctx.next_id()));
      let on_var = is_multi.then(|| format!("rn_{}", ctx.next_id()));
      if let (Some(rv), Some(nv)) = (&out_var, &on_var) {
        let _ = writeln!(out, "{indent}local {rv}, {nv} = {{}}, 0");
      }
      let _ = writeln!(out, "{indent}for i = 1, #{sort_li} do");
      let sub = format!("{indent}  ");
      let dv = format!("dv_{}", ctx.next_id());
      let _ = writeln!(out, "{sub}local {dv} = {sort_li}[i].v");
      emit_distinct_guard(out, ctx, sel, &sd, &dv, &sub, |g_out, g_ctx, g_ind| {
        let mut keep_ind = g_ind.to_owned();
        if let (Some(sk), Some(ov)) = (&skip_var, off_expr) {
          let _ = writeln!(g_out, "{g_ind}if {sk} < {ov} then");
          let _ = writeln!(g_out, "{g_ind}  {sk} = {sk} + 1");
          let _ = writeln!(g_out, "{g_ind}else");
          keep_ind.push_str("  ");
        }
        if let (Some(rv), Some(nv)) = (&out_var, &on_var) {
          let _ = writeln!(g_out, "{keep_ind}{nv} = {nv} + 1; {rv}[{nv}] = {dv}");
          if let Some(lv) = lim_expr {
            let _ = writeln!(g_out, "{keep_ind}if {nv} >= {lv} then break end");
          } else if let Some(cap) = bounded_cap {
            let _ = writeln!(
              g_out,
              "{keep_ind}if {nv} > {cap} then error('result exceeds max_limit') end"
            );
          }
        } else {
          let _ = writeln!(g_out, "{keep_ind}return {dv}");
        }
        let _ = g_ctx;
        if skip_var.is_some() {
          let _ = writeln!(g_out, "{g_ind}end");
        }
        Ok(())
      })?;
      let _ = writeln!(out, "{indent}end");
      if let Some(rv) = out_var {
        let _ = writeln!(out, "{indent}return {rv}");
      } else {
        let _ = writeln!(out, "{indent}return nil");
      }
      return Ok(());
    }
    let sv_call = match off_expr {
      Some(ov) => format!("sort_vals({sort_li}, {ov})"),
      None => format!("sort_vals({sort_li})"),
    };
    if let Some((step, tbl, _)) = late_mat {
      let pks_v = format!("pks_{}", ctx.next_id());
      let rows_v = format!("rows_{}", ctx.next_id());
      let _ = writeln!(out, "{indent}local {pks_v} = {sv_call}");
      if is_multi && let Some(cap) = bounded_cap {
        let _ = writeln!(
          out,
          "{indent}if #{pks_v} > {cap} then error('result exceeds max_limit') end"
        );
      }
      if !is_multi {
        let _ = writeln!(out, "{indent}if #{pks_v} == 0 then return nil end");
        let r_v = format!("r_{}", ctx.next_id());
        let _ = writeln!(
          out,
          "{indent}local {r_v} = row_get(T_{}, {pks_v}[1])",
          tbl.name
        );
        let _ = writeln!(out, "{indent}if not {r_v} then return nil end");
        ctx.push_alias(step.alias.clone(), Some(tbl.name.clone()), r_v);
        let row_expr = emit_proj_row(out, ctx, &sel.proj_li, indent)?;
        ctx.pop_alias();
        let _ = writeln!(out, "{indent}return {row_expr}");
      } else {
        let _ = writeln!(
          out,
          "{indent}local {rows_v} = hmget_rows(T_{}, {pks_v})",
          tbl.name
        );
        let _ = writeln!(out, "{indent}for i = 1, #{rows_v} do");
        let sub = format!("{indent}  ");
        let r_v = format!("r_{}", ctx.next_id());
        let _ = writeln!(out, "{sub}local {r_v} = {rows_v}[i]");
        ctx.push_alias(step.alias.clone(), Some(tbl.name.clone()), r_v);
        let row_expr = emit_proj_row(out, ctx, &sel.proj_li, &sub)?;
        ctx.pop_alias();
        let _ = writeln!(out, "{sub}{rows_v}[i] = {row_expr}");
        let _ = writeln!(out, "{indent}end");
        let _ = writeln!(out, "{indent}return {rows_v}");
      }
      return Ok(());
    }
    if !is_multi {
      let _ = writeln!(out, "{indent}return {sv_call}[1]");
    } else if let Some(cap) = bounded_cap {
      let rv = format!("res_{}", ctx.next_id());
      let _ = writeln!(out, "{indent}local {rv} = {sv_call}");
      let _ = writeln!(
        out,
        "{indent}if #{rv} > {cap} then error('result exceeds max_limit') end"
      );
      let _ = writeln!(out, "{indent}return {rv}");
    } else {
      let _ = writeln!(out, "{indent}return {sv_call}");
    }
  }
  Ok(())
}

fn collect_col_set(expr: &BoundExpr<BoundStmt>, out: &mut HashSet<String>) {
  match expr {
    Expr::Col { name, .. } => {
      out.insert(name.clone());
    }
    Expr::Neg(e)
    | Expr::Not(e)
    | Expr::Cast { expr: e, .. }
    | Expr::IsNull { expr: e, .. }
    | Expr::CountDistinct(e) => {
      collect_col_set(e, out);
    }
    Expr::In { expr, list, .. } => {
      collect_col_set(expr, out);
      for item in list {
        collect_col_set(item, out);
      }
    }
    Expr::Call { arg_li, .. } | Expr::Tuple(arg_li) => {
      for a in arg_li {
        collect_col_set(a, out);
      }
    }
    Expr::Binary { lhs, rhs, .. } => {
      collect_col_set(lhs, out);
      collect_col_set(rhs, out);
    }
    _ => {}
  }
}

fn collect_col_ok(
  tbl: &TableDef,
  idx: &IndexDef,
  step: &TableStep,
  expr: &BoundExpr<BoundStmt>,
) -> bool {
  match expr {
    Expr::Col { qualifier, name } => {
      qualifier.as_deref().is_none_or(|q| q == step.alias) && idx.member(tbl, name).is_some()
    }
    Expr::Neg(e)
    | Expr::Not(e)
    | Expr::Cast { expr: e, .. }
    | Expr::IsNull { expr: e, .. }
    | Expr::CountDistinct(e) => collect_col_ok(tbl, idx, step, e),
    Expr::In { expr, list, .. } => {
      collect_col_ok(tbl, idx, step, expr)
        && list.iter().all(|item| collect_col_ok(tbl, idx, step, item))
    }
    Expr::Call { arg_li, .. } | Expr::Tuple(arg_li) => {
      arg_li.iter().all(|a| collect_col_ok(tbl, idx, step, a))
    }
    Expr::Binary { lhs, rhs, .. } => {
      collect_col_ok(tbl, idx, step, lhs) && collect_col_ok(tbl, idx, step, rhs)
    }
    Expr::Subquery(_) | Expr::Exists(_) => false,
    _ => true,
  }
}

pub(super) fn partition_post_filter(
  tbl: &TableDef,
  idx_def: &IndexDef,
  filter_li: &[BoundExpr<BoundStmt>],
) -> (Vec<BoundExpr<BoundStmt>>, Vec<BoundExpr<BoundStmt>>) {
  let mut idx_li = Vec::new();
  let mut row_li = Vec::new();
  for pf in filter_li {
    if !expr_has_subquery(pf) && expr_col_covered(tbl, idx_def, pf) {
      idx_li.push(pf.clone());
    } else {
      row_li.push(pf.clone());
    }
  }
  (idx_li, row_li)
}

fn expr_col_covered(tbl: &TableDef, idx: &IndexDef, expr: &BoundExpr<BoundStmt>) -> bool {
  let mut set = HashSet::new();
  collect_col_set(expr, &mut set);
  set.iter().all(|c| idx.member(tbl, c).is_some())
}

fn expr_has_subquery(expr: &BoundExpr<BoundStmt>) -> bool {
  match expr {
    Expr::Subquery(_) | Expr::Exists(_) => true,
    Expr::Neg(e)
    | Expr::Not(e)
    | Expr::Cast { expr: e, .. }
    | Expr::IsNull { expr: e, .. }
    | Expr::CountDistinct(e) => expr_has_subquery(e),
    Expr::In { expr, list, .. } => expr_has_subquery(expr) || list.iter().any(expr_has_subquery),
    Expr::Call { arg_li, .. } | Expr::Tuple(arg_li) => arg_li.iter().any(expr_has_subquery),
    Expr::Binary { lhs, rhs, .. } => expr_has_subquery(lhs) || expr_has_subquery(rhs),
    _ => false,
  }
}

/// Options controlling `emit_read_loop` pushdown and early exit.
#[derive(Clone, Copy, Default)]
pub(super) struct ReadLoopOpt<'a> {
  pub z_limit: Option<&'a str>,
  pub z_offset: Option<&'a str>,
  pub early_stop: bool,
}

pub(super) fn emit_read_loop(
  out: &mut String,
  ctx: &mut EmitCtx<'_>,
  sel: &BoundSelect,
  opt: ReadLoopOpt<'_>,
  indent: &str,
  leaf: &mut impl FnMut(&mut String, &mut EmitCtx<'_>, &str) -> Result<()>,
) -> Result<()> {
  let col_map = collect_bound_select_used_col(ctx.catalog, sel);
  let stop_var =
    (opt.early_stop && opt.z_limit.is_none()).then(|| format!("stop_{}", ctx.next_id()));
  if let Some(st) = &stop_var {
    let _ = writeln!(out, "{indent}local {st} = false");
  }
  let prev_stop = replace(&mut ctx.stop_var, stop_var.clone());
  let res = emit_step_loop_with_col_map(
    out,
    ctx,
    StepLoopSpec {
      step_li: &sel.step_li,
      idx: 0,
      z_limit: opt.z_limit,
      z_offset: opt.z_offset,
      alias_col_map: Some(&col_map),
      stop_var: stop_var.as_deref(),
      indent,
    },
    leaf,
  );
  ctx.stop_var = prev_stop;
  res
}

/// Write-safe step loop (uses `zscan` instead of paged cursors, preventing cursor drift on mutation).
pub(super) fn emit_step_loop_default(
  out: &mut String,
  ctx: &mut EmitCtx<'_>,
  step_li: &[TableStep],
  idx: usize,
  z_limit: Option<&str>,
  indent: &str,
  leaf: &mut dyn FnMut(&mut String, &mut EmitCtx<'_>, &str) -> Result<()>,
) -> Result<()> {
  emit_step_loop_with_col_map(
    out,
    ctx,
    StepLoopSpec {
      step_li,
      idx,
      z_limit,
      z_offset: None,
      alias_col_map: None,
      stop_var: None,
      indent,
    },
    leaf,
  )
}

pub(super) fn emit_step_loop_until(
  out: &mut String,
  ctx: &mut EmitCtx<'_>,
  step_li: &[TableStep],
  idx: usize,
  stop_var: &str,
  indent: &str,
  leaf: &mut dyn FnMut(&mut String, &mut EmitCtx<'_>, &str) -> Result<()>,
) -> Result<()> {
  emit_step_loop_with_col_map(
    out,
    ctx,
    StepLoopSpec {
      step_li,
      idx,
      z_limit: None,
      z_offset: None,
      alias_col_map: None,
      stop_var: Some(stop_var),
      indent,
    },
    leaf,
  )
}

fn emit_step_loop_with_col_map(
  out: &mut String,
  ctx: &mut EmitCtx<'_>,
  spec: StepLoopSpec<'_>,
  leaf: &mut dyn FnMut(&mut String, &mut EmitCtx<'_>, &str) -> Result<()>,
) -> Result<()> {
  let StepLoopSpec {
    step_li,
    idx,
    z_limit,
    z_offset,
    alias_col_map,
    stop_var,
    indent,
  } = spec;
  if idx >= step_li.len() {
    leaf(out, ctx, indent)?;
    return Ok(());
  }

  let step = &step_li[idx];
  let tbl = ctx.catalog.table(&step.table).expect("validated table");
  let needed_col_set = alias_col_map.and_then(|m| m.get(&step.alias));

  match &step.access {
    TableAccess::PkGet { key_expr } => {
      let row_var = format!("r_{}_{}", step.alias, ctx.next_id());
      let k_lua = emit_expr(out, ctx, key_expr, indent)?;
      if let Some((_, _, map)) = ctx
        .page_lookup
        .iter()
        .find(|(table, key, _)| *table == tbl.name && *key == k_lua)
      {
        let _ = writeln!(out, "{indent}local {row_var} = {map}[{k_lua}]");
        return emit_row_step_body(out, ctx, spec, tbl, row_var, &step.post_filter_li, leaf);
      }
      if step.post_filter_li.is_empty()
        && let Some(col_set) = needed_col_set
        && col_set.len() == 1
        && let Some(col_name) = col_set.iter().next()
        && let Some(slice) = col_hash_slice(tbl, col_name)
      {
        let raw_var = format!("raw_{}", ctx.next_id());
        if is_guaranteed_non_null(ctx, key_expr) {
          let _ = writeln!(
            out,
            "{indent}local {raw_var} = HGET('t:{}', {k_lua})",
            tbl.name
          );
        } else {
          let pk_var = format!("pk_{}", ctx.next_id());
          let _ = writeln!(out, "{indent}local {pk_var} = {k_lua}");
          let _ = writeln!(
            out,
            "{indent}local {raw_var} = ({pk_var} ~= nil) and HGET('t:{}', {pk_var}) or nil",
            tbl.name
          );
        }
        return emit_single_col_step(out, ctx, spec, &tbl.name, (col_name, &raw_var, slice), leaf);
      }

      let _ = writeln!(
        out,
        "{indent}local {row_var} = row_get(T_{}, {k_lua})",
        tbl.name
      );
      emit_row_step_body(out, ctx, spec, tbl, row_var, &step.post_filter_li, leaf)
    }
    TableAccess::PkIn { key_expr_li } => emit_pk_in_step(out, ctx, spec, tbl, key_expr_li, leaf),
    TableAccess::PkScan { asc } => {
      let row_var = format!("r_{}_{}", step.alias, ctx.next_id());
      let asc_str = if *asc { "true" } else { "false" };
      let pks_v = format!("pks_{}", ctx.next_id());
      let pk_var = format!("pk_{}", ctx.next_id());
      if alias_col_map.is_some() && z_limit.is_none() && z_offset.is_none() {
        let cur_v = format!("cur_{}", ctx.next_id());
        let edge = if *asc { "'-'" } else { "'+'" };
        let zrange = if *asc {
          format!(
            "ZRANGE('pk:{}', {cur_v}, '+', 'BYLEX', 'LIMIT', 0, CHUNK)",
            tbl.name
          )
        } else {
          format!(
            "ZRANGE('pk:{}', {cur_v}, '-', 'BYLEX', 'REV', 'LIMIT', 0, CHUNK)",
            tbl.name
          )
        };
        let _ = writeln!(out, "{indent}local {cur_v} = {edge}");
        let _ = writeln!(out, "{indent}repeat");
        let p_ind = format!("{indent}  ");
        let _ = writeln!(out, "{p_ind}local {pks_v} = {zrange}");
        let _ = writeln!(out, "{p_ind}for i = 1, #{pks_v} do");
        let l_ind = format!("{p_ind}  ");
        let _ = writeln!(out, "{l_ind}local {pk_var} = {pks_v}[i]");
        let _ = writeln!(
          out,
          "{l_ind}local {row_var} = row_get(T_{}, {pk_var})",
          tbl.name
        );
        emit_row_step_body(
          out,
          ctx,
          StepLoopSpec {
            indent: &l_ind,
            ..spec
          },
          tbl,
          row_var,
          &step.post_filter_li,
          leaf,
        )?;
        if let Some(st) = stop_var {
          let _ = writeln!(out, "{l_ind}if {st} then break end");
        }
        let _ = writeln!(out, "{p_ind}end");
        let stop_check = stop_var.map_or(String::new(), |st| format!("{st} or "));
        let _ = writeln!(out, "{p_ind}if {stop_check}#{pks_v} < CHUNK then break end");
        let _ = writeln!(out, "{p_ind}{cur_v} = '(' .. {pks_v}[#{pks_v}]");
        let _ = writeln!(out, "{indent}until false");
      } else {
        let scan_call = match (z_limit, z_offset) {
          (lim, Some(off)) => format!(
            "pk_scan('pk:{}', {asc_str}, {}, {off})",
            tbl.name,
            lim.unwrap_or("nil")
          ),
          (Some(lim), None) => format!("pk_scan('pk:{}', {asc_str}, {lim})", tbl.name),
          (None, None) => format!("pk_scan('pk:{}', {asc_str})", tbl.name),
        };
        let _ = writeln!(out, "{indent}local {pks_v} = {scan_call}");
        let _ = writeln!(out, "{indent}for i = 1, #{pks_v} do");
        let sub_ind = format!("{indent}  ");
        let _ = writeln!(out, "{sub_ind}local {pk_var} = {pks_v}[i]");
        let _ = writeln!(
          out,
          "{sub_ind}local {row_var} = row_get(T_{}, {pk_var})",
          tbl.name
        );
        emit_row_step_body(
          out,
          ctx,
          StepLoopSpec {
            indent: &sub_ind,
            ..spec
          },
          tbl,
          row_var,
          &step.post_filter_li,
          leaf,
        )?;
        if let Some(st) = spec.stop_var {
          let _ = writeln!(out, "{sub_ind}if {st} then break end");
        }
        let _ = writeln!(out, "{indent}end");
      }
      Ok(())
    }
    TableAccess::UniqueGet {
      index_idx,
      key_expr_li,
    } => emit_unique_get_step(out, ctx, spec, tbl, *index_idx, key_expr_li, leaf),
    TableAccess::UniqueIn {
      index_idx,
      key_expr_li,
    } => emit_unique_in_step(out, ctx, spec, tbl, *index_idx, key_expr_li, leaf),
    TableAccess::IndexScan {
      index_idx,
      eq_expr_li,
      range,
      order,
    } => emit_index_scan_step(
      out,
      ctx,
      spec,
      tbl,
      IndexScanSpec {
        index_idx: *index_idx,
        eq_expr_li,
        range: range.as_ref(),
        order: *order,
        z_limit,
        z_offset,
      },
      &step.post_filter_li,
      leaf,
    ),
    TableAccess::IndexIn {
      index_idx,
      eq_expr_li,
      in_expr_li,
      order,
    } => emit_index_in_step(
      out,
      ctx,
      spec,
      tbl,
      (*index_idx, eq_expr_li, in_expr_li, *order),
      leaf,
    ),
    TableAccess::PartitionUnion {
      index_idx_li,
      eq_expr_li,
    } => {
      for (i, &idx_pos) in index_idx_li.iter().enumerate() {
        let mut branch_ind = spec.indent.to_owned();
        if i > 0
          && let Some(st) = spec.stop_var
        {
          let _ = writeln!(out, "{}if not {st} then", spec.indent);
          branch_ind.push_str("  ");
        }
        emit_index_scan_step(
          out,
          ctx,
          StepLoopSpec {
            indent: &branch_ind,
            ..spec
          },
          tbl,
          IndexScanSpec {
            index_idx: idx_pos,
            eq_expr_li,
            range: None,
            order: ScanOrder::Forward,
            z_limit: None,
            z_offset: None,
          },
          &step.post_filter_li,
          leaf,
        )?;
        if i > 0 && spec.stop_var.is_some() {
          let _ = writeln!(out, "{}end", spec.indent);
        }
      }
      Ok(())
    }
    TableAccess::AdaptiveScan { cand_li } => {
      emit_adaptive_scan_step(out, ctx, spec, tbl, cand_li, leaf)
    }
    TableAccess::Union { branch_li } => emit_union_step(out, ctx, spec, tbl, branch_li, leaf),
  }
}

fn emit_unique_get_step(
  out: &mut String,
  ctx: &mut EmitCtx<'_>,
  spec: StepLoopSpec<'_>,
  tbl: &TableDef,
  index_idx: usize,
  key_expr_li: &[BoundExpr<BoundStmt>],
  leaf: &mut dyn FnMut(&mut String, &mut EmitCtx<'_>, &str) -> Result<()>,
) -> Result<()> {
  let step = &spec.step_li[spec.idx];
  let idx_def = &tbl.index_li[index_idx];
  let needed_col_set = spec.alias_col_map.and_then(|m| m.get(&step.alias));
  let ukey_expr = emit_ukey_expr(out, ctx, tbl, idx_def, key_expr_li, spec.indent)?;

  if step.post_filter_li.is_empty()
    && let Some(col_set) = needed_col_set
  {
    let u_var = format!("u_{}_{}", step.alias, ctx.next_id());
    if let Some(col_expr_li) = u_cover_expr_li(tbl, idx_def, &u_var, col_set) {
      let _ = writeln!(
        out,
        "{}local {u_var} = uidx_pk('u:{}', {ukey_expr})",
        spec.indent, idx_def.name
      );
      let _ = writeln!(out, "{}if {u_var} then", spec.indent);
      let sub_ind = format!("{}  ", spec.indent);
      ctx.push_cover(step, u_var, col_expr_li);
      emit_step_loop_with_col_map(
        out,
        ctx,
        StepLoopSpec {
          idx: spec.idx + 1,
          indent: &sub_ind,
          ..spec
        },
        leaf,
      )?;
      ctx.pop_alias();
      let _ = writeln!(out, "{}end", spec.indent);
      return Ok(());
    }
    if col_set.len() == 1
      && let Some(col_name) = col_set.iter().next()
      && let Some(slice) = col_hash_slice(tbl, col_name)
    {
      let pk_var = format!("pk_{}_{}", step.alias, ctx.next_id());
      let raw_var = format!("raw_{}", ctx.next_id());
      let _ = writeln!(
        out,
        "{}local {pk_var} = uidx_pk('u:{}', {ukey_expr})",
        spec.indent, idx_def.name
      );
      let _ = writeln!(out, "{}if {pk_var} then", spec.indent);
      let sub_ind = format!("{}  ", spec.indent);
      let pk_arg = if idx_def.u_include_li.is_empty() {
        pk_var
      } else {
        format!("ssub({pk_var}, 1, 8)")
      };
      let _ = writeln!(
        out,
        "{sub_ind}local {raw_var} = HGET('t:{}', {pk_arg})",
        tbl.name
      );
      emit_single_col_step(
        out,
        ctx,
        StepLoopSpec {
          indent: &sub_ind,
          ..spec
        },
        &tbl.name,
        (col_name, &raw_var, slice),
        leaf,
      )?;
      let _ = writeln!(out, "{}end", spec.indent);
      return Ok(());
    }
  }

  let row_var = format!("r_{}_{}", step.alias, ctx.next_id());
  let inc_arg = if idx_def.u_include_li.is_empty() {
    ""
  } else {
    ", true"
  };
  let _ = writeln!(
    out,
    "{}local {row_var} = uidx_get(T_{}, 'u:{}', {ukey_expr}{inc_arg})",
    spec.indent, tbl.name, idx_def.name
  );
  emit_row_step_body(out, ctx, spec, tbl, row_var, &step.post_filter_li, leaf)
}

fn emit_pk_in_step(
  out: &mut String,
  ctx: &mut EmitCtx<'_>,
  spec: StepLoopSpec<'_>,
  tbl: &TableDef,
  key_expr_li: &[BoundExpr<BoundStmt>],
  leaf: &mut dyn FnMut(&mut String, &mut EmitCtx<'_>, &str) -> Result<()>,
) -> Result<()> {
  let step = &spec.step_li[spec.idx];
  let gid = ctx.next_id();
  let list_v = format!("in_{gid}");
  let seen_v = format!("seen_in_{gid}");
  let _ = writeln!(
    out,
    "{}local {list_v}, {seen_v}, nk_{gid} = {{}}, {{}}, 0",
    spec.indent
  );
  for ex in key_expr_li {
    let v = emit_expr(out, ctx, ex, spec.indent)?;
    let kv = format!("ik_{}", ctx.next_id());
    let _ = writeln!(
      out,
      "{}local {kv} = {v}\n{}if {kv} ~= nil and not {seen_v}[{kv}] then {seen_v}[{kv}] = true; nk_{gid} = nk_{gid} + 1; {list_v}[nk_{gid}] = {kv} end",
      spec.indent, spec.indent
    );
  }
  let rows_v = format!("rows_{gid}");
  let row_var = format!("r_{}_{}", step.alias, gid);
  let _ = writeln!(
    out,
    "{}local {rows_v} = hmget_rows(T_{}, {list_v})",
    spec.indent, tbl.name
  );
  let _ = writeln!(out, "{}for i = 1, #{rows_v} do", spec.indent);
  let sub = format!("{}  ", spec.indent);
  let _ = writeln!(out, "{sub}local {row_var} = {rows_v}[i]");
  emit_row_step_body_inner(
    out,
    ctx,
    StepLoopSpec {
      indent: &sub,
      ..spec
    },
    tbl,
    row_var,
    &step.post_filter_li,
    leaf,
  )?;
  if let Some(st) = spec.stop_var {
    let _ = writeln!(out, "{sub}if {st} then break end");
  }
  let _ = writeln!(out, "{}end", spec.indent);
  Ok(())
}

fn emit_unique_in_step(
  out: &mut String,
  ctx: &mut EmitCtx<'_>,
  spec: StepLoopSpec<'_>,
  tbl: &TableDef,
  index_idx: usize,
  key_expr_li: &[BoundExpr<BoundStmt>],
  leaf: &mut dyn FnMut(&mut String, &mut EmitCtx<'_>, &str) -> Result<()>,
) -> Result<()> {
  let step = &spec.step_li[spec.idx];
  let idx_def = &tbl.index_li[index_idx];
  let needed_col_set = spec.alias_col_map.and_then(|m| m.get(&step.alias));
  let gid = ctx.next_id();
  let uk_li = format!("uks_{gid}");
  let seen_v = format!("seen_u_{gid}");
  let _ = writeln!(
    out,
    "{}local {uk_li}, {seen_v}, nk_{gid} = {{}}, {{}}, 0",
    spec.indent
  );
  for ex in key_expr_li {
    let uk = emit_ukey_expr(out, ctx, tbl, idx_def, from_ref(ex), spec.indent)?;
    let uv = format!("uk_{}", ctx.next_id());
    let _ = writeln!(
      out,
      "{}local {uv} = {uk}\n{}if {uv} ~= nil and not {seen_v}[{uv}] then {seen_v}[{uv}] = true; nk_{gid} = nk_{gid} + 1; {uk_li}[nk_{gid}] = {uv} end",
      spec.indent, spec.indent
    );
  }
  let _ = writeln!(out, "{}if nk_{gid} > 0 then", spec.indent);
  let bi = format!("{}  ", spec.indent);
  let umap = format!("umap_{gid}");
  let _ = writeln!(
    out,
    "{bi}local {umap} = hmget_raw_map('u:{}', {uk_li})",
    idx_def.name
  );

  let uv_name = format!("uv_{gid}");
  if step.post_filter_li.is_empty()
    && let Some(col_set) = needed_col_set
    && let Some(col_expr_li) = u_cover_expr_li(tbl, idx_def, &uv_name, col_set)
  {
    let _ = writeln!(out, "{bi}for i = 1, nk_{gid} do");
    let li = format!("{bi}  ");
    let _ = writeln!(out, "{li}local {uv_name} = {umap}[{uk_li}[i]]");
    let _ = writeln!(out, "{li}if {uv_name} then");
    let ii = format!("{li}  ");
    ctx.push_cover(step, uv_name, col_expr_li);
    emit_step_loop_with_col_map(
      out,
      ctx,
      StepLoopSpec {
        idx: spec.idx + 1,
        indent: &ii,
        ..spec
      },
      leaf,
    )?;
    ctx.pop_alias();
    let _ = writeln!(out, "{li}end");
    if let Some(st) = spec.stop_var {
      let _ = writeln!(out, "{li}if {st} then break end");
    }
    let _ = writeln!(out, "{bi}end");
    let _ = writeln!(out, "{}end", spec.indent);
    return Ok(());
  }

  let pk_li = format!("pks_{gid}");
  let _ = writeln!(out, "{bi}local {pk_li}, np_{gid} = {{}}, 0");
  let _ = writeln!(out, "{bi}for i = 1, nk_{gid} do");
  let _ = writeln!(out, "{bi}  local uv = {umap}[{uk_li}[i]]");
  if idx_def.u_include_li.is_empty() {
    let _ = writeln!(
      out,
      "{bi}  if uv then np_{gid} = np_{gid} + 1; {pk_li}[np_{gid}] = uv end"
    );
  } else {
    let _ = writeln!(
      out,
      "{bi}  if uv then np_{gid} = np_{gid} + 1; {pk_li}[np_{gid}] = ssub(uv, 1, 8) end"
    );
  }
  let _ = writeln!(out, "{bi}end");
  let rows_v = format!("rows_{gid}");
  let row_var = format!("r_{}_{}", step.alias, gid);
  let _ = writeln!(
    out,
    "{bi}local {rows_v} = hmget_rows(T_{}, {pk_li})",
    tbl.name
  );
  let _ = writeln!(out, "{bi}for i = 1, #{rows_v} do");
  let r_ind = format!("{bi}  ");
  let _ = writeln!(out, "{r_ind}local {row_var} = {rows_v}[i]");
  emit_row_step_body_inner(
    out,
    ctx,
    StepLoopSpec {
      indent: &r_ind,
      ..spec
    },
    tbl,
    row_var,
    &step.post_filter_li,
    leaf,
  )?;
  if let Some(st) = spec.stop_var {
    let _ = writeln!(out, "{r_ind}if {st} then break end");
  }
  let _ = writeln!(out, "{bi}end");
  let _ = writeln!(out, "{}end", spec.indent);
  Ok(())
}

struct IndexScanSpec<'a> {
  index_idx: usize,
  eq_expr_li: &'a [BoundExpr<BoundStmt>],
  range: Option<&'a IndexRange>,
  order: ScanOrder,
  z_limit: Option<&'a str>,
  z_offset: Option<&'a str>,
}

fn emit_index_scan_step(
  out: &mut String,
  ctx: &mut EmitCtx<'_>,
  spec: StepLoopSpec<'_>,
  tbl: &TableDef,
  scan_arg: IndexScanSpec<'_>,
  post_filter_li: &[BoundExpr<BoundStmt>],
  leaf: &mut dyn FnMut(&mut String, &mut EmitCtx<'_>, &str) -> Result<()>,
) -> Result<()> {
  let IndexScanSpec {
    index_idx,
    eq_expr_li,
    range,
    order,
    z_limit,
    z_offset,
  } = scan_arg;
  let step = &spec.step_li[spec.idx];
  let idx_def = &tbl.index_li[index_idx];
  let z_spec = ZScanSpec {
    tbl,
    idx_def,
    eq_expr_li,
    range,
    reverse: order == ScanOrder::Reverse,
    z_limit,
    indent: spec.indent,
  };
  let paged = spec.alias_col_map.is_some() && z_limit.is_none() && z_offset.is_none();

  if paged {
    emit_paged_zscan_step(out, ctx, spec, z_spec, post_filter_li, leaf)
  } else {
    let scan_expr = emit_window_call(out, ctx, z_spec, WindowOp::ScanWithOff(z_offset))?;
    let zv = format!("z_{}", ctx.next_id());
    let m_var = format!("zm_{}", ctx.next_id());
    let _ = writeln!(out, "{}local {zv} = {scan_expr}", spec.indent);
    let _ = writeln!(out, "{}for i = 1, #{zv} do", spec.indent);
    let sub_ind = format!("{}  ", spec.indent);
    let _ = writeln!(out, "{sub_ind}local {m_var} = {zv}[i]");
    emit_zmember_body(
      out,
      ctx,
      StepLoopSpec {
        indent: &sub_ind,
        ..spec
      },
      ZMemberSpec {
        tbl,
        idx_def,
        step,
        m_var: &m_var,
        post_filter_li,
      },
      leaf,
    )?;
    if let Some(st) = spec.stop_var {
      let _ = writeln!(out, "{sub_ind}if {st} then break end");
    }
    let _ = writeln!(out, "{}end", spec.indent);
    Ok(())
  }
}

fn emit_paged_zscan_step(
  out: &mut String,
  ctx: &mut EmitCtx<'_>,
  spec: StepLoopSpec<'_>,
  z_spec: ZScanSpec<'_>,
  post_filter_li: &[BoundExpr<BoundStmt>],
  leaf: &mut dyn FnMut(&mut String, &mut EmitCtx<'_>, &str) -> Result<()>,
) -> Result<()> {
  let tbl = z_spec.tbl;
  let idx_def = z_spec.idx_def;
  let step = &spec.step_li[spec.idx];
  let pfx_expr = emit_idx_eq_prefix(out, ctx, tbl, idx_def, z_spec.eq_expr_li, spec.indent)?;
  let mut guard_li = Vec::new();
  let pfx_var = if z_spec.eq_expr_li.is_empty() {
    "''".to_owned()
  } else {
    let pv = format!("pfx_{}", ctx.next_id());
    let _ = writeln!(out, "{}local {pv} = {pfx_expr}", spec.indent);
    guard_li.push(format!("{pv} ~= nil"));
    pv
  };

  let mut window = emit_zwindow(out, ctx, &z_spec, &pfx_var)?;
  guard_li.append(&mut window.guard_li);

  let (body_ind, has_guard) = if guard_li.is_empty() {
    (spec.indent.to_owned(), false)
  } else {
    let _ = writeln!(out, "{}if {} then", spec.indent, guard_li.join(" and "));
    (format!("{}  ", spec.indent), true)
  };

  let (start, stop) = if z_spec.reverse {
    (window.max, window.min)
  } else {
    (window.min, window.max)
  };
  let stop = if stop == "nil" {
    stop
  } else {
    let sv = format!("stop_{}", ctx.next_id());
    let _ = writeln!(out, "{body_ind}local {sv} = {stop}");
    sv
  };
  let cur_v = format!("cur_{}", ctx.next_id());
  let _ = writeln!(out, "{body_ind}local {cur_v} = {start}");
  let _ = writeln!(out, "{body_ind}repeat");
  let rep_ind = format!("{body_ind}  ");
  let call = if z_spec.reverse {
    z_spec.scan(&pfx_var, &stop, &cur_v, Some("CHUNK"))
  } else {
    z_spec.scan(&pfx_var, &cur_v, &stop, Some("CHUNK"))
  };
  let zv = format!("z_{}", ctx.next_id());
  let m_var = format!("zm_{}", ctx.next_id());
  let _ = writeln!(out, "{rep_ind}local {zv} = {call}");
  let _ = writeln!(out, "{rep_ind}for i = 1, #{zv} do");
  let loop_ind = format!("{rep_ind}  ");
  let _ = writeln!(out, "{loop_ind}local {m_var} = {zv}[i]");
  emit_zmember_body(
    out,
    ctx,
    StepLoopSpec {
      indent: &loop_ind,
      ..spec
    },
    ZMemberSpec {
      tbl,
      idx_def,
      step,
      m_var: &m_var,
      post_filter_li,
    },
    leaf,
  )?;
  if let Some(st) = spec.stop_var {
    let _ = writeln!(out, "{loop_ind}if {st} then break end");
  }
  let _ = writeln!(out, "{rep_ind}end");
  let stop_check = spec
    .stop_var
    .map_or(String::new(), |st| format!("{st} or "));
  let _ = writeln!(out, "{rep_ind}if {stop_check}#{zv} < CHUNK then break end");
  let _ = writeln!(out, "{rep_ind}{cur_v} = '(' .. {zv}[#{zv}]");
  let _ = writeln!(out, "{body_ind}until false");
  if has_guard {
    let _ = writeln!(out, "{}end", spec.indent);
  }
  Ok(())
}

struct ZMemberSpec<'a> {
  tbl: &'a TableDef,
  idx_def: &'a IndexDef,
  step: &'a TableStep,
  m_var: &'a str,
  post_filter_li: &'a [BoundExpr<BoundStmt>],
}

fn emit_zmember_body(
  out: &mut String,
  ctx: &mut EmitCtx<'_>,
  spec: StepLoopSpec<'_>,
  zmem: ZMemberSpec<'_>,
  leaf: &mut dyn FnMut(&mut String, &mut EmitCtx<'_>, &str) -> Result<()>,
) -> Result<()> {
  let ZMemberSpec {
    tbl,
    idx_def,
    step,
    m_var,
    post_filter_li,
  } = zmem;
  let needed_col_set = spec.alias_col_map.and_then(|m| m.get(&step.alias));
  if let Some(col_set) = needed_col_set
    && let Some(col_expr_li) = cover_expr_li(tbl, idx_def, m_var, col_set)
    && post_filter_li
      .iter()
      .all(|pf| expr_col_covered(tbl, idx_def, pf))
  {
    ctx.push_cover(step, m_var.to_owned(), col_expr_li);
    emit_post_filter(out, ctx, post_filter_li, spec.indent, |o, c, ind| {
      emit_step_loop_with_col_map(
        o,
        c,
        StepLoopSpec {
          idx: spec.idx + 1,
          indent: ind,
          ..spec
        },
        leaf,
      )
    })?;
    ctx.pop_alias();
    return Ok(());
  }

  let (idx_filter_li, row_filter_li) = partition_post_filter(tbl, idx_def, post_filter_li);
  if !idx_filter_li.is_empty() {
    let mut filter_col_set = HashSet::new();
    for f in &idx_filter_li {
      collect_col_set(f, &mut filter_col_set);
    }
    let cover_li: Vec<(String, String)> = tbl
      .col_li
      .iter()
      .filter(|c| filter_col_set.contains(&c.name))
      .filter_map(|c| {
        Some((
          c.name.clone(),
          try_zmember_col_expr(tbl, idx_def, m_var, &c.name)?,
        ))
      })
      .collect();
    ctx.push_cover(step, m_var.to_owned(), cover_li);
    let pk_expr = extract_pk_from_zmember(tbl, idx_def, m_var);
    emit_post_filter(out, ctx, &idx_filter_li, spec.indent, |o, c, ind| {
      let row_var = format!("r_{}_{}", step.alias, c.next_id());
      let _ = writeln!(
        o,
        "{ind}local {row_var} = row_get(T_{}, {pk_expr})",
        tbl.name
      );
      emit_row_step_body(
        o,
        c,
        StepLoopSpec {
          indent: ind,
          ..spec
        },
        tbl,
        row_var,
        &row_filter_li,
        leaf,
      )
    })?;
    ctx.pop_alias();
    return Ok(());
  }

  let row_var = format!("r_{}_{}", step.alias, ctx.next_id());
  let pk_expr = extract_pk_from_zmember(tbl, idx_def, m_var);
  let _ = writeln!(
    out,
    "{}local {row_var} = row_get(T_{}, {pk_expr})",
    spec.indent, tbl.name
  );
  emit_row_step_body(out, ctx, spec, tbl, row_var, &row_filter_li, leaf)
}

fn emit_index_in_step(
  out: &mut String,
  ctx: &mut EmitCtx<'_>,
  spec: StepLoopSpec<'_>,
  tbl: &TableDef,
  (index_idx, eq_expr_li, in_expr_li, order): (
    usize,
    &[BoundExpr<BoundStmt>],
    &[BoundExpr<BoundStmt>],
    ScanOrder,
  ),
  leaf: &mut dyn FnMut(&mut String, &mut EmitCtx<'_>, &str) -> Result<()>,
) -> Result<()> {
  let step = &spec.step_li[spec.idx];
  let idx_def = &tbl.index_li[index_idx];
  let key_pos = eq_expr_li.len();
  let in_col = tbl.col(&idx_def.key_li[key_pos].name).expect("col");
  let gid = ctx.next_id();
  let vals_v = format!("invals_{gid}");
  let seen_v = format!("seen_in_{gid}");
  let _ = writeln!(
    out,
    "{}local {vals_v}, {seen_v}, ni_{gid} = {{}}, {{}}, 0",
    spec.indent
  );
  for ex in in_expr_li {
    let raw = emit_expr_for_type(out, ctx, ex, Some(in_col.ty), spec.indent)?;
    let kv = format!("inv_{}", ctx.next_id());
    let cond = col_non_null_cond(&kv, in_col.ty);
    let _ = writeln!(
      out,
      "{}local {kv} = {raw}\n{}if {cond} and not {seen_v}[{kv}] then {seen_v}[{kv}] = true; ni_{gid} = ni_{gid} + 1; {vals_v}[ni_{gid}] = {kv} end",
      spec.indent, spec.indent
    );
  }
  let _ = writeln!(out, "{}for i = 1, ni_{gid} do", spec.indent);
  let li = format!("{}  ", spec.indent);
  let in_var = format!("in_{gid}");
  let _ = writeln!(out, "{li}local {in_var} = {vals_v}[i]");
  // Temporarily push a Param-like binding or emit prefix with in_var directly.
  let pfx_base = if eq_expr_li.is_empty() {
    String::new()
  } else {
    let p = emit_idx_eq_prefix(out, ctx, tbl, idx_def, eq_expr_li, &li)?;
    let pv = format!("pfx_{}", ctx.next_id());
    let _ = writeln!(out, "{li}local {pv} = {p}");
    pv
  };
  let k_in = &idx_def.key_li[key_pos];
  let enc_in = super::table::encode_key_part_lua(
    &in_var,
    in_col.ty,
    in_col.not_null,
    k_in.asc,
    k_in.nulls_first,
  );
  let full_pfx = if pfx_base.is_empty() {
    enc_in
  } else {
    format!("({pfx_base} and ({pfx_base} .. {enc_in}) or nil)")
  };
  let spec_scan = ZScanSpec {
    tbl,
    idx_def,
    eq_expr_li,
    range: None,
    reverse: order == ScanOrder::Reverse,
    z_limit: None,
    indent: &li,
  };
  let z_call = spec_scan.scan(&full_pfx, "nil", "nil", None);
  let zv = format!("z_{gid}");
  let m_var = format!("zm_{gid}");
  let _ = writeln!(out, "{li}local {zv} = {z_call}");
  let _ = writeln!(out, "{li}for j = 1, #{zv} do");
  let l2 = format!("{li}  ");
  let _ = writeln!(out, "{l2}local {m_var} = {zv}[j]");
  emit_zmember_body(
    out,
    ctx,
    StepLoopSpec {
      indent: &l2,
      ..spec
    },
    ZMemberSpec {
      tbl,
      idx_def,
      step,
      m_var: &m_var,
      post_filter_li: &step.post_filter_li,
    },
    leaf,
  )?;
  if let Some(st) = spec.stop_var {
    let _ = writeln!(out, "{l2}if {st} then break end");
  }
  let _ = writeln!(out, "{li}end");
  if let Some(st) = spec.stop_var {
    let _ = writeln!(out, "{li}if {st} then break end");
  }
  let _ = writeln!(out, "{}end", spec.indent);
  Ok(())
}

fn emit_adaptive_scan_step(
  out: &mut String,
  ctx: &mut EmitCtx<'_>,
  spec: StepLoopSpec<'_>,
  tbl: &TableDef,
  cand_li: &[AdaptiveCand],
  leaf: &mut dyn FnMut(&mut String, &mut EmitCtx<'_>, &str) -> Result<()>,
) -> Result<()> {
  let mut cnt_var_li = Vec::with_capacity(cand_li.len());
  for c in cand_li {
    let idx_def = &tbl.index_li[c.index_idx];
    let cnt_expr = emit_window_call(
      out,
      ctx,
      ZScanSpec {
        tbl,
        idx_def,
        eq_expr_li: &c.eq_expr_li,
        range: c.range.as_ref(),
        reverse: false,
        z_limit: None,
        indent: spec.indent,
      },
      WindowOp::Count,
    )?;
    let cv = format!("ac_{}", ctx.next_id());
    let _ = writeln!(out, "{}local {cv} = {cnt_expr}", spec.indent);
    cnt_var_li.push(cv);
  }
  let non_empty = cnt_var_li
    .iter()
    .map(|cv| format!("{cv} > 0"))
    .collect::<Vec<_>>()
    .join(" and ");
  let _ = writeln!(out, "{}if {non_empty} then", spec.indent);
  let outer_ind = format!("{}  ", spec.indent);
  for (i, c) in cand_li.iter().enumerate() {
    let kw = if i == 0 {
      "if"
    } else if i + 1 == cand_li.len() {
      "else"
    } else {
      "elseif"
    };
    if i + 1 == cand_li.len() {
      let _ = writeln!(out, "{outer_ind}{kw}");
    } else {
      let cmp = cnt_var_li[i + 1..]
        .iter()
        .map(|other| format!("{} <= {other}", cnt_var_li[i]))
        .collect::<Vec<_>>()
        .join(" and ");
      let _ = writeln!(out, "{outer_ind}{kw} {cmp} then");
    }
    let bi = format!("{outer_ind}  ");
    emit_index_scan_step(
      out,
      ctx,
      StepLoopSpec {
        indent: &bi,
        ..spec
      },
      tbl,
      IndexScanSpec {
        index_idx: c.index_idx,
        eq_expr_li: &c.eq_expr_li,
        range: c.range.as_ref(),
        order: c.order,
        z_limit: spec.z_limit,
        z_offset: spec.z_offset,
      },
      &c.post_filter_li,
      leaf,
    )?;
  }
  let _ = writeln!(out, "{outer_ind}end");
  let _ = writeln!(out, "{}end", spec.indent);
  Ok(())
}

fn emit_union_step(
  out: &mut String,
  ctx: &mut EmitCtx<'_>,
  spec: StepLoopSpec<'_>,
  tbl: &TableDef,
  branch_li: &[TableStep],
  leaf: &mut dyn FnMut(&mut String, &mut EmitCtx<'_>, &str) -> Result<()>,
) -> Result<()> {
  let step_alias = &spec.step_li[spec.idx].alias;
  let mut patched_map = spec
    .alias_col_map
    .filter(|m| m.get(step_alias).is_some_and(|s| !s.contains(&tbl.pk_col)))
    .cloned();
  if let Some(m) = &mut patched_map
    && let Some(s) = m.get_mut(step_alias)
  {
    s.insert(tbl.pk_col.clone());
  }
  let map_ref = patched_map.as_ref().or(spec.alias_col_map);

  let seen_u = format!("seen_u_{}", ctx.next_id());
  let _ = writeln!(out, "{}local {seen_u} = {{}}", spec.indent);
  for (i, b_step) in branch_li.iter().enumerate() {
    let mut branch_ind = spec.indent.to_owned();
    if i > 0
      && let Some(st) = spec.stop_var
    {
      let _ = writeln!(out, "{}if not {st} then", spec.indent);
      branch_ind.push_str("  ");
    }
    let mut one_step = vec![b_step.clone()];
    one_step.extend_from_slice(&spec.step_li[spec.idx + 1..]);
    let b_spec = StepLoopSpec {
      step_li: &one_step,
      idx: 0,
      alias_col_map: map_ref,
      indent: &branch_ind,
      ..spec
    };
    let mut wrapped_leaf = |o: &mut String, c: &mut EmitCtx<'_>, ind: &str| {
      let alias_bind = c
        .resolve_alias_bind(Some(&b_step.alias))
        .expect("branch alias");
      let pk_expr = alias_bind
        .col_override(&tbl.pk_col)
        .map(str::to_owned)
        .unwrap_or_else(|| format!("{}.{}", alias_bind.lua_var, tbl.pk_col));
      let pk_v = format!("upk_{}", c.next_id());
      let _ = writeln!(o, "{ind}local {pk_v} = {pk_expr}");
      let _ = writeln!(o, "{ind}if not {seen_u}[{pk_v}] then");
      let _ = writeln!(o, "{ind}  {seen_u}[{pk_v}] = true");
      leaf(o, c, &format!("{ind}  "))?;
      let _ = writeln!(o, "{ind}end");
      Ok(())
    };
    emit_step_loop_with_col_map(out, ctx, b_spec, &mut wrapped_leaf)?;
    if i > 0 && spec.stop_var.is_some() {
      let _ = writeln!(out, "{}end", spec.indent);
    }
  }
  Ok(())
}

fn emit_single_col_step(
  out: &mut String,
  ctx: &mut EmitCtx<'_>,
  spec: StepLoopSpec<'_>,
  tbl_name: &str,
  (col_name, raw_var, slice): (&str, &str, super::table::HashSlice),
  leaf: &mut dyn FnMut(&mut String, &mut EmitCtx<'_>, &str) -> Result<()>,
) -> Result<()> {
  let step = &spec.step_li[spec.idx];
  let _ = writeln!(out, "{}if {raw_var} then", spec.indent);
  let sub_ind = format!("{}  ", spec.indent);
  let val_var = format!("v_{}_{}", step.alias, ctx.next_id());
  let _ = writeln!(out, "{sub_ind}local {val_var} = {}", slice.emit(raw_var));
  ctx.push_alias_single(
    step.alias.clone(),
    Some(tbl_name.to_owned()),
    col_name.to_owned(),
    val_var,
  );
  emit_step_loop_with_col_map(
    out,
    ctx,
    StepLoopSpec {
      idx: spec.idx + 1,
      indent: &sub_ind,
      ..spec
    },
    leaf,
  )?;
  ctx.pop_alias();
  let _ = writeln!(out, "{}end", spec.indent);
  Ok(())
}

fn emit_row_step_body(
  out: &mut String,
  ctx: &mut EmitCtx<'_>,
  spec: StepLoopSpec<'_>,
  tbl: &TableDef,
  row_var: String,
  post_filter_li: &[BoundExpr<BoundStmt>],
  leaf: &mut dyn FnMut(&mut String, &mut EmitCtx<'_>, &str) -> Result<()>,
) -> Result<()> {
  let _ = writeln!(out, "{}if {row_var} then", spec.indent);
  let sub_ind = format!("{}  ", spec.indent);
  emit_row_step_body_inner(
    out,
    ctx,
    StepLoopSpec {
      indent: &sub_ind,
      ..spec
    },
    tbl,
    row_var,
    post_filter_li,
    leaf,
  )?;
  let _ = writeln!(out, "{}end", spec.indent);
  Ok(())
}

fn emit_row_step_body_inner(
  out: &mut String,
  ctx: &mut EmitCtx<'_>,
  spec: StepLoopSpec<'_>,
  tbl: &TableDef,
  row_var: String,
  post_filter_li: &[BoundExpr<BoundStmt>],
  leaf: &mut dyn FnMut(&mut String, &mut EmitCtx<'_>, &str) -> Result<()>,
) -> Result<()> {
  let step = &spec.step_li[spec.idx];
  ctx.push_alias(step.alias.clone(), Some(tbl.name.clone()), row_var);
  emit_post_filter(out, ctx, post_filter_li, spec.indent, |o, c, ind| {
    emit_step_loop_with_col_map(
      o,
      c,
      StepLoopSpec {
        idx: spec.idx + 1,
        indent: ind,
        ..spec
      },
      leaf,
    )
  })?;
  ctx.pop_alias();
  Ok(())
}

/// Evaluate cheaper column predicates before subquery/EXISTS predicates via nested `if` blocks.
pub(super) fn emit_post_filter<F>(
  out: &mut String,
  ctx: &mut EmitCtx<'_>,
  filter_li: &[BoundExpr<BoundStmt>],
  indent: &str,
  mut body: F,
) -> Result<()>
where
  F: FnMut(&mut String, &mut EmitCtx<'_>, &str) -> Result<()>,
{
  if filter_li.is_empty() {
    return body(out, ctx, indent);
  }
  let mut cheap = Vec::new();
  let mut expensive = Vec::new();
  for f in filter_li {
    if expr_has_subquery(f) {
      expensive.push(f);
    } else {
      cheap.push(f);
    }
  }
  let mut cur_ind = indent.to_owned();
  let mut close_cnt = 0usize;
  if !cheap.is_empty() {
    let mut cond_li = Vec::with_capacity(cheap.len());
    for f in cheap {
      cond_li.push(emit_cond_expr(out, ctx, f, &cur_ind)?);
    }
    let _ = writeln!(out, "{cur_ind}if {} then", cond_li.join(" and "));
    cur_ind.push_str("  ");
    close_cnt += 1;
  }
  for f in expensive {
    let c = emit_cond_expr(out, ctx, f, &cur_ind)?;
    let _ = writeln!(out, "{cur_ind}if {c} then");
    cur_ind.push_str("  ");
    close_cnt += 1;
  }
  body(out, ctx, &cur_ind)?;
  for _ in 0..close_cnt {
    cur_ind.truncate(cur_ind.len() - 2);
    let _ = writeln!(out, "{cur_ind}end");
  }
  Ok(())
}
