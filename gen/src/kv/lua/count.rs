use std::fmt::Write;

use ihash::{HashMap, HashMapExt, HashSet, HashSetExt};

use super::{
  EmitCtx,
  aggregate::format_count_ret,
  expr::{emit_cond_expr, emit_expr_for_type, lua_byte_lit, lua_str_lit},
  proj::is_guaranteed_non_null,
  table::{col_non_null_cond, encode_key_part_lua},
  zscan::{WindowOp, ZScanSpec, decode_limit, decode_offset, emit_window_call},
};
use crate::{
  Result,
  kv::{
    plan::{
      BoundExpr, BoundSelect, BoundStmt, CountCombine, CountConst, CountGroupProj, CountLookup,
      CountLookupKind, CountPred, CountQueryPlan, CountViewDef, CountViewKind, GroupOrderItem,
      GroupOrderTarget, IndexBound, IndexRange, RangeBound,
    },
    schema::{Catalog, TableDef},
  },
  sql::ast::{Expr, FnRet, SqlType},
};

fn lua_const_bytes(ty: SqlType, c: &CountConst, flip_signed_msb: bool) -> String {
  match c {
    CountConst::Bool(b) => {
      if *b {
        "'\\001'".to_owned()
      } else {
        "ZERO1".to_owned()
      }
    }
    CountConst::Str(s) => lua_str_lit(s),
    CountConst::UInt(v) => {
      let w = ty.fixed_size().unwrap_or(8);
      let raw = v.to_be_bytes();
      lua_byte_lit(&raw[16 - w..], false)
    }
    CountConst::Int(v) => {
      let mut bytes = match ty {
        SqlType::I64 => (*v as i64).to_be_bytes().to_vec(),
        SqlType::I128 => v.to_be_bytes().to_vec(),
        _ => (*v as i64).to_be_bytes().to_vec(),
      };
      if flip_signed_msb && !bytes.is_empty() {
        bytes[0] ^= 0x80;
      }
      lua_byte_lit(&bytes, false)
    }
  }
}

/// Emit a Lua boolean expression evaluating `pred_li` against unpacked row `row_var`.
pub(super) fn emit_cnt_pred_lua(
  tbl: &TableDef,
  pred_li: &[CountPred],
  row_var: &str,
) -> Option<String> {
  if pred_li.is_empty() {
    return None;
  }
  let mut cond_li = Vec::with_capacity(pred_li.len());
  let mut nn_cols: HashSet<&str> = HashSet::new();
  for p in pred_li {
    if !matches!(p, CountPred::IsNull(_) | CountPred::IsNotNull(_)) {
      nn_cols.insert(p.col());
    }
  }

  for p in pred_li {
    let col = tbl.col(p.col()).expect("validated count pred col");
    let rv = format!("{row_var}.{}", col.name);
    let nn = (!col.not_null).then(|| col_non_null_cond(&rv, col.ty));
    let wrap = |expr: String| match &nn {
      Some(g) => format!("({g} and {expr})"),
      None => expr,
    };
    match p {
      CountPred::IsNull(_) => {
        if col.ty == SqlType::Inet {
          cond_li.push(format!("({rv} == nil or {rv} == '')"));
        } else {
          cond_li.push(format!("({rv} == nil)"));
        }
      }
      CountPred::IsNotNull(c) => {
        if !col.not_null && !nn_cols.contains(c.as_str()) {
          cond_li.push(format!("({})", col_non_null_cond(&rv, col.ty)));
        }
      }
      CountPred::Eq(_, v) => {
        let lit = lua_const_bytes(col.ty, v, false);
        cond_li.push(wrap(format!("{rv} == {lit}")));
      }
      CountPred::Ne(_, v) => {
        let lit = lua_const_bytes(col.ty, v, false);
        cond_li.push(wrap(format!("{rv} ~= {lit}")));
      }
      CountPred::Lt(_, v) | CountPred::Le(_, v) | CountPred::Gt(_, v) | CountPred::Ge(_, v) => {
        let op = match p {
          CountPred::Lt(..) => "<",
          CountPred::Le(..) => "<=",
          CountPred::Gt(..) => ">",
          CountPred::Ge(..) => ">=",
          _ => unreachable!(),
        };
        let lhs = if col.ty.signed() {
          format!("signed_ord({rv})")
        } else {
          rv.clone()
        };
        let lit = lua_const_bytes(col.ty, v, col.ty.signed());
        cond_li.push(wrap(format!("{lhs} {op} {lit}")));
      }
      CountPred::In(_, v_li) => {
        let mut alt = Vec::with_capacity(v_li.len());
        for v in v_li {
          let lit = lua_const_bytes(col.ty, v, false);
          alt.push(format!("{rv} == {lit}"));
        }
        let body = format!("({})", alt.join(" or "));
        cond_li.push(wrap(body));
      }
      CountPred::NotIn(_, v_li) => {
        let mut alt = Vec::with_capacity(v_li.len());
        for v in v_li {
          let lit = lua_const_bytes(col.ty, v, false);
          alt.push(format!("{rv} ~= {lit}"));
        }
        let body = format!("({})", alt.join(" and "));
        cond_li.push(wrap(body));
      }
    }
  }
  if cond_li.is_empty() {
    None
  } else {
    Some(cond_li.join(" and "))
  }
}

fn emit_cnt_key_expr(
  tbl: &TableDef,
  key_col_li: &[String],
  include_null_key: bool,
  tail_is_last: bool,
  mut col_expr_fn: impl FnMut(&str) -> String,
) -> (String, Option<String>) {
  let n = key_col_li.len();
  let mut part_li = Vec::with_capacity(n);
  let mut guard_li = Vec::new();
  for (pos, cname) in key_col_li.iter().enumerate() {
    let col = tbl.col(cname).expect("validated col");
    let is_last = tail_is_last && (pos + 1 == n);
    let rv = col_expr_fn(cname);
    let val_enc = if col.ty.fixed_size().is_some() || is_last {
      rv.clone()
    } else {
      format!("lex_esc({rv})")
    };
    if col.not_null {
      part_li.push(val_enc);
    } else if include_null_key {
      let nn_c = col_non_null_cond(&rv, col.ty);
      part_li.push(format!("(({nn_c}) and ('\\001' .. {val_enc}) or '\\000')"));
    } else {
      guard_li.push(col_non_null_cond(&rv, col.ty));
      part_li.push(val_enc);
    }
  }
  let expr = part_li.join(" .. ");
  let guard = (!guard_li.is_empty()).then(|| guard_li.join(" and "));
  (expr, guard)
}

fn emit_cnt_zmem_lua(
  tbl: &TableDef,
  view: &CountViewDef,
  range_col: &str,
  row_var: &str,
) -> (String, Option<String>) {
  let mut part_li = Vec::with_capacity(view.key_col_li.len() + 2);
  let mut guard_li = Vec::new();
  for cname in &view.key_col_li {
    let col = tbl.col(cname).expect("validated col");
    let rv = format!("{row_var}.{cname}");
    if !col.not_null {
      guard_li.push(col_non_null_cond(&rv, col.ty));
    }
    part_li.push(encode_key_part_lua(&rv, col.ty, true, true, false));
  }
  let rc = tbl.col(range_col).expect("validated range col");
  let r_rv = format!("{row_var}.{range_col}");
  if !rc.not_null {
    guard_li.push(col_non_null_cond(&r_rv, rc.ty));
  }
  part_li.push(encode_key_part_lua(&r_rv, rc.ty, true, true, false));
  part_li.push(format!("{row_var}.{}", tbl.pk_col));
  let guard = (!guard_li.is_empty()).then(|| guard_li.join(" and "));
  (part_li.join(" .. "), guard)
}

#[inline]
fn combine_cond(a: Option<String>, b: Option<String>) -> Option<String> {
  match (a, b) {
    (Some(x), Some(y)) => Some(format!("{x} and {y}")),
    (Some(x), None) | (None, Some(x)) => Some(x),
    (None, None) => None,
  }
}

fn key_expr_with_pfx(pfx_var: Option<&str>, suffix: &str) -> String {
  match pfx_var {
    Some(p) => format!("{p} .. '{suffix}'"),
    None => format!("'{suffix}'"),
  }
}

fn gk_lua(view: &CountViewDef, pfx_var: Option<&str>) -> String {
  if view.need_group_zset {
    format!(
      ", {}",
      key_expr_with_pfx(pfx_var, &format!("cg:{}", view.name))
    )
  } else {
    String::new()
  }
}

/// Emit per-row materialized count maintenance for one `CountViewDef` (`pfx_var` prepends key names).
pub(super) fn emit_cnt_view_mut(
  out: &mut String,
  tbl: &TableDef,
  view: &CountViewDef,
  pfx_var: Option<&str>,
  is_add: bool,
  indent: &str,
) {
  if matches!(view.kind, CountViewKind::TableTotal) || view.reuse_index_idx.is_some() {
    return;
  }
  let delta = if is_add { "1" } else { "-1" };
  let zcmd = if is_add { "ZADD" } else { "ZREM" };
  let pred_cond = emit_cnt_pred_lua(tbl, &view.pred_li, "r");
  match &view.kind {
    CountViewKind::TableTotal => unreachable!(),
    CountViewKind::GlobalFiltered => {
      let cg = key_expr_with_pfx(pfx_var, "c:g");
      if let Some(c) = pred_cond {
        let _ = writeln!(
          out,
          "{indent}if {c} then cnt_adj({cg}, '{}', {delta}) end",
          view.name
        );
      } else {
        let _ = writeln!(out, "{indent}cnt_adj({cg}, '{}', {delta})", view.name);
      }
    }
    CountViewKind::GroupHash => {
      let (k_expr, k_guard) =
        emit_cnt_key_expr(tbl, &view.key_col_li, view.include_null_key, true, |c| {
          format!("r.{c}")
        });
      let cond = combine_cond(pred_cond, k_guard);
      let ck = key_expr_with_pfx(pfx_var, &format!("c:{}", view.name));
      let gk = gk_lua(view, pfx_var);
      if let Some(c) = cond {
        let _ = writeln!(
          out,
          "{indent}if {c} then cnt_adj({ck}, {k_expr}, {delta}{gk}) end"
        );
      } else {
        let _ = writeln!(out, "{indent}cnt_adj({ck}, {k_expr}, {delta}{gk})");
      }
    }
    CountViewKind::Range { range_col } => {
      let (zm, k_guard) = emit_cnt_zmem_lua(tbl, view, range_col, "r");
      let cond = combine_cond(pred_cond, k_guard);
      let cz = key_expr_with_pfx(pfx_var, &format!("cz:{}", view.name));
      if let Some(c) = cond {
        let _ = writeln!(out, "{indent}if {c} then {zcmd}({cz}, {zm}) end");
      } else {
        let _ = writeln!(out, "{indent}{zcmd}({cz}, {zm})");
      }
    }
    CountViewKind::Distinct { distinct_col } => {
      let dc = tbl.col(distinct_col).expect("validated distinct col");
      let d_rv = format!("r.{distinct_col}");
      let d_guard = (!dc.not_null).then(|| col_non_null_cond(&d_rv, dc.ty));
      let (cf_expr, k_guard, ck_lit, gk) = if view.key_col_li.is_empty() {
        (
          format!("'{}'", view.name),
          None,
          key_expr_with_pfx(pfx_var, "c:g"),
          String::new(),
        )
      } else {
        let (k_e, kg) =
          emit_cnt_key_expr(tbl, &view.key_col_li, view.include_null_key, true, |c| {
            format!("r.{c}")
          });
        let gk_arg = if view.need_group_zset {
          format!(
            ", {}",
            key_expr_with_pfx(pfx_var, &format!("cg:{}", view.name))
          )
        } else {
          String::new()
        };
        (
          k_e,
          kg,
          key_expr_with_pfx(pfx_var, &format!("c:{}", view.name)),
          gk_arg,
        )
      };
      let rf_expr = if view.key_col_li.is_empty() {
        d_rv
      } else {
        let (pfx_e, _) =
          emit_cnt_key_expr(tbl, &view.key_col_li, view.include_null_key, false, |c| {
            format!("r.{c}")
          });
        format!("{pfx_e} .. {d_rv}")
      };
      let rk = key_expr_with_pfx(pfx_var, &format!("cr:{}", view.name));
      let cond = combine_cond(pred_cond, combine_cond(k_guard, d_guard));
      if let Some(c) = cond {
        let _ = writeln!(
          out,
          "{indent}if {c} then cnt_ref_adj({rk}, {rf_expr}, {ck_lit}, {cf_expr}, {delta}{gk}) end"
        );
      } else {
        let _ = writeln!(
          out,
          "{indent}cnt_ref_adj({rk}, {rf_expr}, {ck_lit}, {cf_expr}, {delta}{gk})"
        );
      }
    }
  }
}

/// Emit per-row materialized count maintenance inside `T_<table>.idx_add(r)` / `idx_del(r)`.
pub(super) fn emit_cnt_mut_body(
  out: &mut String,
  tbl: &TableDef,
  catalog: &Catalog,
  view_li: &[usize],
  is_add: bool,
  indent: &str,
) {
  for &vidx in view_li {
    let view = &catalog.count_view_li[vidx];
    emit_cnt_view_mut(out, tbl, view, None, is_add, indent);
  }
}

/// Emit batched count-view decrement maintenance inside `T_<table>.idx_del_batch(row_li, skip_z)`.
pub(super) fn emit_cnt_del_batch(
  out: &mut String,
  tbl: &TableDef,
  catalog: &Catalog,
  view_li: &[usize],
) {
  let active_li: Vec<(usize, &CountViewDef)> = view_li
    .iter()
    .enumerate()
    .map(|(i, &vidx)| (i, &catalog.count_view_li[vidx]))
    .filter(|(_, v)| !matches!(v.kind, CountViewKind::TableTotal) && v.reuse_index_idx.is_none())
    .collect();
  if active_li.is_empty() {
    return;
  }

  for &(slot, view) in &active_li {
    match &view.kind {
      CountViewKind::TableTotal => unreachable!(),
      CountViewKind::GlobalFiltered => {
        let _ = writeln!(out, "  local cd_{slot} = 0");
      }
      CountViewKind::GroupHash => {
        let _ = writeln!(out, "  local cd_{slot} = {{}}");
      }
      CountViewKind::Range { .. } => {
        let _ = writeln!(out, "  local cz_{slot}, czn_{slot} = {{}}, 0");
      }
      CountViewKind::Distinct { .. } => {
        let _ = writeln!(out, "  local cd_{slot}, ck_{slot} = {{}}, {{}}");
      }
    }
  }

  out.push_str("  for i = 1, #row_li do\n    local r = row_li[i]\n");
  for &(slot, view) in &active_li {
    let pred_cond = emit_cnt_pred_lua(tbl, &view.pred_li, "r");
    match &view.kind {
      CountViewKind::TableTotal => unreachable!(),
      CountViewKind::GlobalFiltered => {
        if let Some(c) = pred_cond {
          let _ = writeln!(out, "    if {c} then cd_{slot} = cd_{slot} - 1 end");
        } else {
          let _ = writeln!(out, "    cd_{slot} = cd_{slot} - 1");
        }
      }
      CountViewKind::GroupHash => {
        let (k_expr, k_guard) =
          emit_cnt_key_expr(tbl, &view.key_col_li, view.include_null_key, true, |c| {
            format!("r.{c}")
          });
        let cond = combine_cond(pred_cond, k_guard);
        if let Some(c) = cond {
          let _ = writeln!(
            out,
            "    if {c} then local k = {k_expr}; cd_{slot}[k] = (cd_{slot}[k] or 0) - 1 end"
          );
        } else {
          let _ = writeln!(
            out,
            "    local k = {k_expr}; cd_{slot}[k] = (cd_{slot}[k] or 0) - 1"
          );
        }
      }
      CountViewKind::Range { range_col } => {
        let (zm, k_guard) = emit_cnt_zmem_lua(tbl, view, range_col, "r");
        let cond = combine_cond(pred_cond, k_guard);
        if let Some(c) = cond {
          let _ = writeln!(
            out,
            "    if {c} then czn_{slot} = czn_{slot} + 1; cz_{slot}[czn_{slot}] = {zm} end"
          );
        } else {
          let _ = writeln!(
            out,
            "    czn_{slot} = czn_{slot} + 1; cz_{slot}[czn_{slot}] = {zm}"
          );
        }
      }
      CountViewKind::Distinct { distinct_col } => {
        let dc = tbl.col(distinct_col).expect("validated distinct col");
        let d_rv = format!("r.{distinct_col}");
        let d_guard = (!dc.not_null).then(|| col_non_null_cond(&d_rv, dc.ty));
        let (cf_expr, k_guard) = if view.key_col_li.is_empty() {
          (format!("'{}'", view.name), None)
        } else {
          emit_cnt_key_expr(tbl, &view.key_col_li, view.include_null_key, true, |c| {
            format!("r.{c}")
          })
        };
        let rf_expr = if view.key_col_li.is_empty() {
          d_rv
        } else {
          let (pfx_e, _) =
            emit_cnt_key_expr(tbl, &view.key_col_li, view.include_null_key, false, |c| {
              format!("r.{c}")
            });
          format!("{pfx_e} .. {d_rv}")
        };
        let cond = combine_cond(pred_cond, combine_cond(k_guard, d_guard));
        if let Some(c) = cond {
          let _ = writeln!(
            out,
            "    if {c} then local rf = {rf_expr}; cd_{slot}[rf] = (cd_{slot}[rf] or 0) - 1; ck_{slot}[rf] = {cf_expr} end"
          );
        } else {
          let _ = writeln!(
            out,
            "    local rf = {rf_expr}; cd_{slot}[rf] = (cd_{slot}[rf] or 0) - 1; ck_{slot}[rf] = {cf_expr}"
          );
        }
      }
    }
  }
  out.push_str("  end\n");

  for &(slot, view) in &active_li {
    match &view.kind {
      CountViewKind::TableTotal => unreachable!(),
      CountViewKind::GlobalFiltered => {
        let _ = writeln!(
          out,
          "  if cd_{slot} ~= 0 then cnt_adj('c:g', '{}', cd_{slot}) end",
          view.name
        );
      }
      CountViewKind::GroupHash => {
        let gk = gk_lua(view, None);
        let _ = writeln!(out, "  cnt_batch_flush('c:{}', cd_{slot}{gk})", view.name);
      }
      CountViewKind::Range { .. } => {
        let _ = writeln!(
          out,
          "  if czn_{slot} > 0 then ZREM_M('cz:{}', cz_{slot}) end",
          view.name
        );
      }
      CountViewKind::Distinct { .. } => {
        let ck_lit = if view.key_col_li.is_empty() {
          "'c:g'".to_owned()
        } else {
          format!("'c:{}'", view.name)
        };
        let gk = if !view.key_col_li.is_empty() && view.need_group_zset {
          format!(", 'cg:{}'", view.name)
        } else {
          ", nil".to_owned()
        };
        let _ = writeln!(
          out,
          "  cnt_ref_batch_flush('cr:{}', cd_{slot}, {ck_lit}, ck_{slot}{gk})",
          view.name
        );
      }
    }
  }
}

/// Per-view state for batched/direct `UPDATE` & `ON CONFLICT DO UPDATE` maintenance.
#[derive(Clone)]
pub(super) struct CntBatchSlot {
  pub view_idx: usize,
  pub delta_var: String,
  pub extra_var: String,
  pub rem_var: String,
  pub nr_var: String,
  pub add_var: String,
  pub na_var: String,
}

pub(super) struct CntRowOld {
  pub key_var: String,
  pub cf_var: Option<String>,
}

pub(super) fn build_cnt_batch_slots(
  catalog: &Catalog,
  view_li: &[usize],
  touched: &HashSet<String>,
  next_id: &mut usize,
) -> Vec<CntBatchSlot> {
  let mut out = Vec::new();
  for &vidx in view_li {
    let view = &catalog.count_view_li[vidx];
    if matches!(view.kind, CountViewKind::TableTotal) || view.reuse_index_idx.is_some() {
      continue;
    }
    let refs = view.referenced_cols();
    if !refs.iter().any(|c| touched.contains(*c)) {
      continue;
    }
    *next_id += 1;
    let id = *next_id;
    out.push(CntBatchSlot {
      view_idx: vidx,
      delta_var: format!("cd_{vidx}_{id}"),
      extra_var: format!("ck_{vidx}_{id}"),
      rem_var: format!("cr_{vidx}_{id}"),
      nr_var: format!("cnr_{vidx}_{id}"),
      add_var: format!("ca_{vidx}_{id}"),
      na_var: format!("cna_{vidx}_{id}"),
    });
  }
  out
}

pub(super) fn emit_cnt_batch_init(
  out: &mut String,
  catalog: &Catalog,
  slot_li: &[CntBatchSlot],
  indent: &str,
) {
  for s in slot_li {
    let view = &catalog.count_view_li[s.view_idx];
    match &view.kind {
      CountViewKind::GlobalFiltered => {
        let _ = writeln!(out, "{indent}local {} = 0", s.delta_var);
      }
      CountViewKind::GroupHash => {
        let _ = writeln!(out, "{indent}local {} = {{}}", s.delta_var);
      }
      CountViewKind::Range { .. } => {
        let _ = writeln!(
          out,
          "{indent}local {}, {}, {}, {} = {{}}, 0, {{}}, 0",
          s.rem_var, s.nr_var, s.add_var, s.na_var
        );
      }
      CountViewKind::Distinct { .. } => {
        let _ = writeln!(
          out,
          "{indent}local {}, {} = {{}}, {{}}",
          s.delta_var, s.extra_var
        );
      }
      CountViewKind::TableTotal => unreachable!(),
    }
  }
}

fn emit_row_view_state(
  out: &mut String,
  tbl: &TableDef,
  view: &CountViewDef,
  row_var: &str,
  kv: &str,
  cfv: Option<&str>,
  indent: &str,
) {
  let pred_cond = emit_cnt_pred_lua(tbl, &view.pred_li, row_var);
  match &view.kind {
    CountViewKind::TableTotal => unreachable!(),
    CountViewKind::GlobalFiltered => {
      if let Some(c) = pred_cond {
        let _ = writeln!(out, "{indent}local {kv} = ({c})");
      } else {
        let _ = writeln!(out, "{indent}local {kv} = true");
      }
    }
    CountViewKind::GroupHash => {
      let (ke, kg) = emit_cnt_key_expr(tbl, &view.key_col_li, view.include_null_key, true, |c| {
        format!("{row_var}.{c}")
      });
      if let Some(c) = combine_cond(pred_cond, kg) {
        let _ = writeln!(out, "{indent}local {kv} = ({c}) and ({ke}) or nil");
      } else {
        let _ = writeln!(out, "{indent}local {kv} = {ke}");
      }
    }
    CountViewKind::Range { range_col } => {
      let (zm, kg) = emit_cnt_zmem_lua(tbl, view, range_col, row_var);
      if let Some(c) = combine_cond(pred_cond, kg) {
        let _ = writeln!(out, "{indent}local {kv} = ({c}) and ({zm}) or nil");
      } else {
        let _ = writeln!(out, "{indent}local {kv} = {zm}");
      }
    }
    CountViewKind::Distinct { distinct_col } => {
      let dc = tbl.col(distinct_col).expect("validated distinct col");
      let d_rv = format!("{row_var}.{distinct_col}");
      let d_guard = (!dc.not_null).then(|| col_non_null_cond(&d_rv, dc.ty));
      let (cf_e, k_guard) = if view.key_col_li.is_empty() {
        (format!("'{}'", view.name), None)
      } else {
        emit_cnt_key_expr(tbl, &view.key_col_li, view.include_null_key, true, |c| {
          format!("{row_var}.{c}")
        })
      };
      let rf_e = if view.key_col_li.is_empty() {
        d_rv
      } else {
        let (pfx_e, _) =
          emit_cnt_key_expr(tbl, &view.key_col_li, view.include_null_key, false, |c| {
            format!("{row_var}.{c}")
          });
        format!("{pfx_e} .. {d_rv}")
      };
      let cond = combine_cond(pred_cond, combine_cond(k_guard, d_guard));
      let cf_name = cfv.expect("distinct cf var");
      if let Some(c) = cond {
        let _ = writeln!(
          out,
          "{indent}local {kv}, {cf_name} = nil, nil\n{indent}if {c} then {kv}, {cf_name} = {rf_e}, {cf_e} end"
        );
      } else {
        let _ = writeln!(out, "{indent}local {kv}, {cf_name} = {rf_e}, {cf_e}");
      }
    }
  }
}

pub(super) fn emit_cnt_old_snapshot(
  out: &mut String,
  tbl: &TableDef,
  catalog: &Catalog,
  slot_li: &[CntBatchSlot],
  row_var: &str,
  next_id: &mut usize,
  indent: &str,
) -> Vec<CntRowOld> {
  let mut out_li = Vec::with_capacity(slot_li.len());
  for s in slot_li {
    let view = &catalog.count_view_li[s.view_idx];
    *next_id += 1;
    let id = *next_id;
    let kv = format!("oc_{}_{id}", s.view_idx);
    let cfv = matches!(view.kind, CountViewKind::Distinct { .. })
      .then(|| format!("ocf_{}_{id}", s.view_idx));
    emit_row_view_state(out, tbl, view, row_var, &kv, cfv.as_deref(), indent);
    out_li.push(CntRowOld {
      key_var: kv,
      cf_var: cfv,
    });
  }
  out_li
}

pub(super) struct CntNewApplySpec<'a> {
  pub tbl: &'a TableDef,
  pub catalog: &'a Catalog,
  pub slot_li: &'a [CntBatchSlot],
  pub old_li: &'a [CntRowOld],
  pub row_var: &'a str,
  pub is_batch: bool,
  pub indent: &'a str,
}

pub(super) fn emit_cnt_new_apply(
  out: &mut String,
  spec: &CntNewApplySpec<'_>,
  next_id: &mut usize,
) {
  let CntNewApplySpec {
    tbl,
    catalog,
    slot_li,
    old_li,
    row_var,
    is_batch,
    indent,
  } = *spec;
  for (s, old) in slot_li.iter().zip(old_li) {
    let view = &catalog.count_view_li[s.view_idx];
    *next_id += 1;
    let id = *next_id;
    let nkv = format!("nc_{}_{id}", s.view_idx);
    let ncf = matches!(view.kind, CountViewKind::Distinct { .. })
      .then(|| format!("ncf_{}_{id}", s.view_idx));
    emit_row_view_state(out, tbl, view, row_var, &nkv, ncf.as_deref(), indent);
    let okv = &old.key_var;

    match &view.kind {
      CountViewKind::TableTotal => unreachable!(),
      CountViewKind::GlobalFiltered => {
        let _ = writeln!(out, "{indent}if {okv} ~= {nkv} then");
        if is_batch {
          let dv = &s.delta_var;
          let _ = writeln!(out, "{indent}  {dv} = {dv} + ({nkv} and 1 or -1)");
        } else {
          let _ = writeln!(
            out,
            "{indent}  cnt_adj('c:g', '{}', ({nkv} and 1 or -1))",
            view.name
          );
        }
        let _ = writeln!(out, "{indent}end");
      }
      CountViewKind::GroupHash => {
        let _ = writeln!(out, "{indent}if {okv} ~= {nkv} then");
        if is_batch {
          let dv = &s.delta_var;
          let _ = writeln!(
            out,
            "{indent}  if {okv} ~= nil then {dv}[{okv}] = ({dv}[{okv}] or 0) - 1 end"
          );
          let _ = writeln!(
            out,
            "{indent}  if {nkv} ~= nil then {dv}[{nkv}] = ({dv}[{nkv}] or 0) + 1 end"
          );
        } else {
          let gk = gk_lua(view, None);
          let _ = writeln!(
            out,
            "{indent}  if {okv} ~= nil then cnt_adj('c:{}', {okv}, -1{gk}) end",
            view.name
          );
          let _ = writeln!(
            out,
            "{indent}  if {nkv} ~= nil then cnt_adj('c:{}', {nkv}, 1{gk}) end",
            view.name
          );
        }
        let _ = writeln!(out, "{indent}end");
      }
      CountViewKind::Range { .. } => {
        let _ = writeln!(out, "{indent}if {okv} ~= {nkv} then");
        if is_batch {
          let rv = &s.rem_var;
          let nr = &s.nr_var;
          let av = &s.add_var;
          let na = &s.na_var;
          let _ = writeln!(
            out,
            "{indent}  if {okv} ~= nil then {nr} = {nr} + 1; {rv}[{nr}] = {okv} end"
          );
          let _ = writeln!(
            out,
            "{indent}  if {nkv} ~= nil then {av}[{na} + 1], {av}[{na} + 2], {na} = 0, {nkv}, {na} + 2 end"
          );
        } else {
          let _ = writeln!(
            out,
            "{indent}  if {okv} ~= nil then ZREM('cz:{}', {okv}) end",
            view.name
          );
          let _ = writeln!(
            out,
            "{indent}  if {nkv} ~= nil then ZADD('cz:{}', {nkv}) end",
            view.name
          );
        }
        let _ = writeln!(out, "{indent}end");
      }
      CountViewKind::Distinct { .. } => {
        let ocf = old.cf_var.as_deref().expect("ocf");
        let ncf_s = ncf.as_deref().expect("ncf");
        let _ = writeln!(out, "{indent}if {okv} ~= {nkv} then");
        if is_batch {
          let dv = &s.delta_var;
          let ev = &s.extra_var;
          let _ = writeln!(
            out,
            "{indent}  if {okv} ~= nil then {dv}[{okv}] = ({dv}[{okv}] or 0) - 1; {ev}[{okv}] = {ocf} end"
          );
          let _ = writeln!(
            out,
            "{indent}  if {nkv} ~= nil then {dv}[{nkv}] = ({dv}[{nkv}] or 0) + 1; {ev}[{nkv}] = {ncf_s} end"
          );
        } else {
          let ck_lit = if view.key_col_li.is_empty() {
            "'c:g'".to_owned()
          } else {
            format!("'c:{}'", view.name)
          };
          let gk = if !view.key_col_li.is_empty() && view.need_group_zset {
            format!(", 'cg:{}'", view.name)
          } else {
            ", nil".to_owned()
          };
          let _ = writeln!(
            out,
            "{indent}  if {okv} ~= nil then cnt_ref_adj('cr:{}', {okv}, {ck_lit}, {ocf}, -1{gk}) end",
            view.name
          );
          let _ = writeln!(
            out,
            "{indent}  if {nkv} ~= nil then cnt_ref_adj('cr:{}', {nkv}, {ck_lit}, {ncf_s}, 1{gk}) end",
            view.name
          );
        }
        let _ = writeln!(out, "{indent}end");
      }
    }
  }
}

pub(super) fn emit_cnt_batch_flush(
  out: &mut String,
  catalog: &Catalog,
  slot_li: &[CntBatchSlot],
  indent: &str,
) {
  for s in slot_li {
    let view = &catalog.count_view_li[s.view_idx];
    match &view.kind {
      CountViewKind::TableTotal => unreachable!(),
      CountViewKind::GlobalFiltered => {
        let _ = writeln!(
          out,
          "{indent}if {} ~= 0 then cnt_adj('c:g', '{}', {}) end",
          s.delta_var, view.name, s.delta_var
        );
      }
      CountViewKind::GroupHash => {
        let gk = gk_lua(view, None);
        let _ = writeln!(
          out,
          "{indent}cnt_batch_flush('c:{}', {}{gk})",
          view.name, s.delta_var
        );
      }
      CountViewKind::Range { .. } => {
        let _ = writeln!(
          out,
          "{indent}if {} > 0 then ZREM_M('cz:{}', {}) end",
          s.nr_var, view.name, s.rem_var
        );
        let _ = writeln!(
          out,
          "{indent}if {} > 0 then ZADD_M('cz:{}', {}) end",
          s.na_var, view.name, s.add_var
        );
      }
      CountViewKind::Distinct { .. } => {
        let ck_lit = if view.key_col_li.is_empty() {
          "'c:g'".to_owned()
        } else {
          format!("'c:{}'", view.name)
        };
        let gk = if !view.key_col_li.is_empty() && view.need_group_zset {
          format!(", 'cg:{}'", view.name)
        } else {
          ", nil".to_owned()
        };
        let _ = writeln!(
          out,
          "{indent}cnt_ref_batch_flush('cr:{}', {}, {ck_lit}, {}{gk})",
          view.name, s.delta_var, s.extra_var
        );
      }
    }
  }
}

fn emit_eq_param_key(
  out: &mut String,
  ctx: &mut EmitCtx<'_>,
  tbl: &TableDef,
  view: &CountViewDef,
  eq_li: &[(String, BoundExpr<BoundStmt>)],
  tail_is_last: bool,
  indent: &str,
) -> Result<(String, Option<String>)> {
  let mut val_map: HashMap<&str, String> = HashMap::with_capacity(eq_li.len());
  let mut guard_li = Vec::new();
  for (cname, ex) in eq_li {
    let col = tbl.col(cname).expect("validated col");
    let raw = emit_expr_for_type(out, ctx, ex, Some(col.ty), indent)?;
    let var = format!("eq_{}_{}", cname, ctx.next_id());
    let _ = writeln!(out, "{indent}local {var} = {raw}");
    if !(col.not_null && super::proj::is_guaranteed_non_null(ctx, ex)) {
      guard_li.push(col_non_null_cond(&var, col.ty));
    }
    val_map.insert(cname.as_str(), var);
  }
  let used_cols = &view.key_col_li[..eq_li.len()];
  let (key_expr, _) = emit_cnt_key_expr(tbl, used_cols, view.include_null_key, tail_is_last, |c| {
    val_map[c].clone()
  });
  let guard = (!guard_li.is_empty()).then(|| guard_li.join(" and "));
  Ok((key_expr, guard))
}

fn emit_lookup_num(
  out: &mut String,
  ctx: &mut EmitCtx<'_>,
  lk: &CountLookup,
  indent: &str,
) -> Result<String> {
  let view = &ctx.catalog.count_view_li[lk.view_idx];
  let tbl = ctx.catalog.table(&view.table).expect("validated table");
  let res_var = format!("cv_{}", ctx.next_id());
  let _ = writeln!(out, "{indent}local {res_var} = 0");

  let guard_cond = if lk.guard_li.is_empty() {
    None
  } else {
    let mut parts = Vec::with_capacity(lk.guard_li.len());
    for g in &lk.guard_li {
      parts.push(emit_cond_expr(out, ctx, g, indent)?);
    }
    Some(parts.join(" and "))
  };
  let body_ind = if let Some(c) = &guard_cond {
    let _ = writeln!(out, "{indent}if {c} then");
    format!("{indent}  ")
  } else {
    indent.to_owned()
  };

  match &lk.kind {
    CountLookupKind::Total => {
      let _ = writeln!(out, "{body_ind}{res_var} = HLEN('t:{}')", tbl.name);
    }
    CountLookupKind::Global => {
      let _ = writeln!(
        out,
        "{body_ind}{res_var} = tonumber(HGET('c:g', '{}')) or 0",
        view.name
      );
    }
    CountLookupKind::Eq(eq_li) => {
      let (ke, kg) = emit_eq_param_key(out, ctx, tbl, view, eq_li, true, &body_ind)?;
      if let Some(g) = kg {
        let _ = writeln!(
          out,
          "{body_ind}if {g} then {res_var} = tonumber(HGET('c:{}', {ke})) or 0 end",
          view.name
        );
      } else {
        let _ = writeln!(
          out,
          "{body_ind}{res_var} = tonumber(HGET('c:{}', {ke})) or 0",
          view.name
        );
      }
    }
    CountLookupKind::In {
      eq_li,
      in_col,
      in_expr_li,
    } => {
      let mut val_map: HashMap<&str, String> = HashMap::with_capacity(eq_li.len());
      let mut eq_guard = Vec::new();
      for (cname, ex) in eq_li {
        let col = tbl.col(cname).expect("validated col");
        let raw = emit_expr_for_type(out, ctx, ex, Some(col.ty), &body_ind)?;
        let var = format!("eq_{}_{}", cname, ctx.next_id());
        let _ = writeln!(out, "{body_ind}local {var} = {raw}");
        if !(col.not_null && super::proj::is_guaranteed_non_null(ctx, ex)) {
          eq_guard.push(col_non_null_cond(&var, col.ty));
        }
        val_map.insert(cname.as_str(), var);
      }
      let inner_ind = if eq_guard.is_empty() {
        body_ind.clone()
      } else {
        let _ = writeln!(out, "{body_ind}if {} then", eq_guard.join(" and "));
        format!("{body_ind}  ")
      };
      let fk_var = format!("fk_{}", ctx.next_id());
      let fn_var = format!("fn_{}", ctx.next_id());
      let _ = writeln!(out, "{inner_ind}local {fk_var}, {fn_var} = {{}}, 0");
      let ic = tbl.col(in_col).expect("validated in col");
      for item in in_expr_li {
        let rv = emit_expr_for_type(out, ctx, item, Some(ic.ty), &inner_ind)?;
        let iv = format!("in_{}", ctx.next_id());
        let _ = writeln!(out, "{inner_ind}local {iv} = {rv}");
        let (ke, _) = emit_cnt_key_expr(tbl, &view.key_col_li, view.include_null_key, true, |c| {
          if c == in_col {
            iv.clone()
          } else {
            val_map[c].clone()
          }
        });
        if super::proj::is_guaranteed_non_null(ctx, item) {
          let _ = writeln!(
            out,
            "{inner_ind}{fn_var} = {fn_var} + 1; {fk_var}[{fn_var}] = {ke}"
          );
        } else {
          let cond = col_non_null_cond(&iv, ic.ty);
          let _ = writeln!(
            out,
            "{inner_ind}if {cond} then {fn_var} = {fn_var} + 1; {fk_var}[{fn_var}] = {ke} end"
          );
        }
      }
      let _ = writeln!(
        out,
        "{inner_ind}if {fn_var} > 0 then {res_var} = cnt_hmget_sum('c:{}', {fk_var}) end",
        view.name
      );
      if !eq_guard.is_empty() {
        let _ = writeln!(out, "{body_ind}end");
      }
    }
    CountLookupKind::Range {
      eq_li,
      range_col,
      lower,
      upper,
    } => {
      if let Some(idx_pos) = view.reuse_index_idx {
        let idx_def = &tbl.index_li[idx_pos];
        let mut reordered_eq = Vec::with_capacity(eq_li.len());
        for ik in &idx_def.key_li[..eq_li.len()] {
          let ex = &eq_li
            .iter()
            .find(|(c, _)| c == &ik.name)
            .expect("matched eq col")
            .1;
          reordered_eq.push(ex.clone());
        }
        let range = IndexRange {
          lower: lower.as_ref().map(|b| IndexBound {
            inclusive: b.inclusive,
            expr_li: vec![b.expr.clone()],
          }),
          upper: upper.as_ref().map(|b| IndexBound {
            inclusive: b.inclusive,
            expr_li: vec![b.expr.clone()],
          }),
        };
        let spec = ZScanSpec {
          tbl,
          idx_def,
          eq_expr_li: &reordered_eq,
          range: Some(&range),
          reverse: false,
          z_limit: None,
          indent: &body_ind,
        };
        let call = emit_window_call(out, ctx, spec, WindowOp::Count)?;
        let _ = writeln!(out, "{body_ind}{res_var} = {call}");
      } else {
        emit_synth_range_zcount(
          out,
          ctx,
          SynthRangeSpec {
            tbl,
            view,
            eq_li,
            range_col,
            lower: lower.as_ref(),
            upper: upper.as_ref(),
            res_var: &res_var,
            indent: &body_ind,
          },
        )?;
      }
    }
  }

  if guard_cond.is_some() {
    let _ = writeln!(out, "{indent}end");
  }
  Ok(res_var)
}

struct SynthRangeSpec<'a> {
  tbl: &'a TableDef,
  view: &'a CountViewDef,
  eq_li: &'a [(String, BoundExpr<BoundStmt>)],
  range_col: &'a str,
  lower: Option<&'a RangeBound>,
  upper: Option<&'a RangeBound>,
  res_var: &'a str,
  indent: &'a str,
}

fn emit_synth_range_zcount(
  out: &mut String,
  ctx: &mut EmitCtx<'_>,
  spec: SynthRangeSpec<'_>,
) -> Result<()> {
  let SynthRangeSpec {
    tbl,
    view,
    eq_li,
    range_col,
    lower,
    upper,
    res_var,
    indent,
  } = spec;
  let mut guard_li = Vec::new();
  let pfx_expr = if eq_li.is_empty() {
    "''".to_owned()
  } else {
    let mut val_map: HashMap<&str, String> = HashMap::with_capacity(eq_li.len());
    for (cname, ex) in eq_li {
      let col = tbl.col(cname).expect("validated col");
      let raw = emit_expr_for_type(out, ctx, ex, Some(col.ty), indent)?;
      let var = format!("req_{}_{}", cname, ctx.next_id());
      let _ = writeln!(out, "{indent}local {var} = {raw}");
      if !(col.not_null && is_guaranteed_non_null(ctx, ex)) {
        guard_li.push(col_non_null_cond(&var, col.ty));
      }
      val_map.insert(cname.as_str(), var);
    }
    let part_li: Vec<String> = view
      .key_col_li
      .iter()
      .map(|cname| {
        let col = tbl.col(cname).expect("validated col");
        encode_key_part_lua(&val_map[cname.as_str()], col.ty, true, true, false)
      })
      .collect();
    let pfx_var = format!("pfx_{}", ctx.next_id());
    let _ = writeln!(out, "{indent}local {pfx_var} = {}", part_li.join(" .. "));
    pfx_var
  };

  let rc = tbl.col(range_col).expect("validated range col");
  let mut emit_bound = |bound: Option<&RangeBound>, is_upper: bool| -> Result<String> {
    let Some(b) = bound else {
      return Ok("nil".to_owned());
    };
    let raw = emit_expr_for_type(out, ctx, &b.expr, Some(rc.ty), indent)?;
    let arg_v = format!("rb_{}", ctx.next_id());
    let _ = writeln!(out, "{indent}local {arg_v} = {raw}");
    if !is_guaranteed_non_null(ctx, &b.expr) {
      guard_li.push(col_non_null_cond(&arg_v, rc.ty));
    } else if rc.ty == SqlType::Inet && matches!(&b.expr, Expr::Str(_)) {
      guard_li.push(format!("{arg_v} ~= ''"));
    }
    let enc = encode_key_part_lua(&arg_v, rc.ty, true, true, false);
    let key = if eq_li.is_empty() {
      enc
    } else {
      format!("{pfx_expr} .. {enc}")
    };
    Ok(match (is_upper, b.inclusive) {
      (true, true) => format!("lex_le({key})"),
      (false, false) => format!("lex_gt({key})"),
      (_, true) => format!("'[' .. {key}"),
      (_, false) => format!("'(' .. {key}"),
    })
  };

  let lo_expr = emit_bound(lower, false)?;
  let hi_expr = emit_bound(upper, true)?;
  let call = format!(
    "zcount('cz:{}', {pfx_expr}, {lo_expr}, {hi_expr})",
    view.name
  );
  if guard_li.is_empty() {
    let _ = writeln!(out, "{indent}{res_var} = {call}");
  } else {
    let _ = writeln!(
      out,
      "{indent}if {} then {res_var} = {call} end",
      guard_li.join(" and ")
    );
  }
  Ok(())
}

/// Emit Lua code for a scalar `SELECT count(...)` query returning a binary-encoded integer value.
pub(super) fn emit_count_scalar(
  out: &mut String,
  ctx: &mut EmitCtx<'_>,
  cast_ty: Option<SqlType>,
  combine: &CountCombine,
  indent: &str,
) -> Result<String> {
  let num_expr = match combine {
    CountCombine::Zero => "0".to_owned(),
    CountCombine::Single(lk) => emit_lookup_num(out, ctx, lk, indent)?,
    CountCombine::Sum(li) => {
      let mut part_li = Vec::with_capacity(li.len());
      for lk in li {
        part_li.push(emit_lookup_num(out, ctx, lk, indent)?);
      }
      format!("({})", part_li.join(" + "))
    }
    CountCombine::InclExcl { a, b, ab } => {
      let va = emit_lookup_num(out, ctx, a, indent)?;
      let vb = emit_lookup_num(out, ctx, b, indent)?;
      let vab = emit_lookup_num(out, ctx, ab, indent)?;
      format!("({va} + {vb} - {vab})")
    }
  };
  Ok(format_count_ret(&num_expr, cast_ty))
}

#[inline]
fn format_grouped_key_cell(col_ty: SqlType, not_null: bool, var: &str) -> String {
  if col_ty == SqlType::Bool {
    if not_null {
      format!("bool_out(sql_bool({var}))")
    } else {
      format!("({var} ~= nil and bool_out(sql_bool({var})) or NULL)")
    }
  } else if !not_null {
    if col_ty == SqlType::Inet {
      format!("inet_out({var})")
    } else {
      format!("({var} or NULL)")
    }
  } else {
    var.to_owned()
  }
}

fn emit_cnt_key_decode(
  out: &mut String,
  ctx: &mut EmitCtx<'_>,
  tbl: &TableDef,
  view: &CountViewDef,
  k_var: &str,
  needed_pos: &HashSet<usize>,
  indent: &str,
) -> Vec<Option<String>> {
  let mut vars = vec![None; view.key_col_li.len()];
  let Some(&last_pos) = needed_pos.iter().max() else {
    return vars;
  };
  let pos_var = format!("kp_{}", ctx.next_id());
  let mut static_off: Option<usize> = Some(1);
  let mut declared_pos = false;

  for (i, cname) in view.key_col_li.iter().enumerate().take(last_pos + 1) {
    let col = tbl.col(cname).expect("validated key col");
    let need = needed_pos.contains(&i);
    let need_next = i < last_pos;
    let is_last_in_key = i + 1 == view.key_col_li.len();
    let cur_pos = || {
      static_off
        .map(|o| o.to_string())
        .unwrap_or_else(|| pos_var.clone())
    };
    let ensure_pos = |out: &mut String, declared: &mut bool, cur_static: Option<usize>| {
      if !*declared {
        let init = cur_static.unwrap_or(1);
        let _ = writeln!(out, "{indent}local {pos_var} = {init}");
        *declared = true;
      }
    };

    if col.not_null || !view.include_null_key {
      if let Some(w) = col.ty.fixed_size() {
        if need {
          let cv = format!("gk_{}_{}", cname, ctx.next_id());
          if let Some(off) = static_off {
            let _ = writeln!(
              out,
              "{indent}local {cv} = ssub({k_var}, {off}, {})",
              off + w - 1
            );
          } else {
            let _ = writeln!(
              out,
              "{indent}local {cv} = ssub({k_var}, {pos_var}, {pos_var} + {})",
              w - 1
            );
          }
          vars[i] = Some(cv);
        }
        if let Some(off) = static_off {
          static_off = Some(off + w);
        } else if need_next {
          let _ = writeln!(out, "{indent}{pos_var} = {pos_var} + {w}");
        }
      } else if is_last_in_key {
        if need {
          let cv = format!("gk_{}_{}", cname, ctx.next_id());
          let cp = cur_pos();
          let _ = writeln!(out, "{indent}local {cv} = ssub({k_var}, {cp})");
          vars[i] = Some(cv);
        }
      } else {
        let cp = cur_pos();
        ensure_pos(out, &mut declared_pos, static_off);
        static_off = None;
        if need {
          let cv = format!("gk_{}_{}", cname, ctx.next_id());
          let _ = writeln!(
            out,
            "{indent}local {cv}, {pos_var} = lex_dec({k_var}, {cp})"
          );
          vars[i] = Some(cv);
        } else if need_next {
          let _ = writeln!(out, "{indent}local _, {pos_var} = lex_dec({k_var}, {cp})");
        }
      }
    } else {
      ensure_pos(out, &mut declared_pos, static_off);
      static_off = None;
      let cv = need.then(|| format!("gk_{}_{}", cname, ctx.next_id()));
      if let Some(v) = &cv {
        let _ = writeln!(out, "{indent}local {v}");
      }
      let _ = writeln!(out, "{indent}if sbyte({k_var}, {pos_var}) == 0 then");
      if need_next {
        let _ = writeln!(out, "{indent}  {pos_var} = {pos_var} + 1");
      }
      let _ = writeln!(out, "{indent}else");
      if let Some(w) = col.ty.fixed_size() {
        if let Some(v) = &cv {
          let _ = writeln!(
            out,
            "{indent}  {v} = ssub({k_var}, {pos_var} + 1, {pos_var} + {w})"
          );
        }
        if need_next {
          let _ = writeln!(out, "{indent}  {pos_var} = {pos_var} + {}", w + 1);
        }
      } else if is_last_in_key {
        if let Some(v) = &cv {
          let _ = writeln!(out, "{indent}  {v} = ssub({k_var}, {pos_var} + 1)");
        }
      } else if let Some(v) = &cv {
        let _ = writeln!(
          out,
          "{indent}  {v}, {pos_var} = lex_dec({k_var}, {pos_var} + 1)"
        );
      } else if need_next {
        let _ = writeln!(
          out,
          "{indent}  _, {pos_var} = lex_dec({k_var}, {pos_var} + 1)"
        );
      }
      let _ = writeln!(out, "{indent}end");
      vars[i] = cv;
    }
  }
  vars
}

struct GroupedRowFmtSpec<'a> {
  tbl: &'a TableDef,
  view: &'a CountViewDef,
  key_vars: &'a [Option<String>],
  eq_override: Option<&'a HashMap<usize, String>>,
  cnt_var: &'a str,
  sub_vars: &'a [Option<String>],
  proj_li: &'a [CountGroupProj],
}

fn format_grouped_row_literal(ctx: &EmitCtx<'_>, spec: &GroupedRowFmtSpec<'_>) -> String {
  let GroupedRowFmtSpec {
    tbl,
    view,
    key_vars,
    eq_override,
    cnt_var,
    sub_vars,
    proj_li,
  } = *spec;
  let is_tbl = matches!(ctx.ret, FnRet::Table(_));
  let mut cells = Vec::with_capacity(proj_li.len());
  for (pidx, p) in proj_li.iter().enumerate() {
    let cell = match p {
      CountGroupProj::KeyCol {
        key_pos, not_null, ..
      } => {
        let cname = &view.key_col_li[*key_pos];
        let col = tbl.col(cname).expect("validated col");
        let kv = eq_override
          .and_then(|m| m.get(key_pos))
          .or(key_vars[*key_pos].as_ref())
          .expect("decoded key var");
        let nn = *not_null || eq_override.is_some_and(|m| m.contains_key(key_pos));
        format_grouped_key_cell(col.ty, nn, kv)
      }
      CountGroupProj::CountAll { cast_ty } => format_count_ret(cnt_var, *cast_ty),
      CountGroupProj::CountZero { cast_ty } => format_count_ret("0", *cast_ty),
      CountGroupProj::CountSubView { cast_ty, .. } => {
        let sv = sub_vars[pidx].as_deref().expect("sub view var");
        format_count_ret(sv, *cast_ty)
      }
    };
    cells.push(cell);
  }
  if !is_tbl && cells.len() == 1 {
    cells.into_iter().next().expect("single cell")
  } else {
    format!("{{ {} }}", cells.join(", "))
  }
}

fn emit_subview_hmget(
  out: &mut String,
  view: &CountViewDef,
  k_var: &str,
  indent: &str,
  id: usize,
) -> String {
  let var = format!("sv_{id}");
  let _ = writeln!(
    out,
    "{indent}local {var} = tonumber(HGET('c:{}', {k_var})) or 0",
    view.name
  );
  var
}

fn emit_batch_hmget_into(
  out: &mut String,
  hash_key: &str,
  keys_var: &str,
  n_var: &str,
  vals_var: &str,
  indent: &str,
) {
  let _ = writeln!(out, "{indent}local {vals_var} = {{}}");
  let _ = writeln!(out, "{indent}for _ci = 1, {n_var}, CHUNK do");
  let _ = writeln!(out, "{indent}  local _cj = _ci + CHUNK - 1");
  let _ = writeln!(out, "{indent}  if _cj > {n_var} then _cj = {n_var} end");
  let _ = writeln!(
    out,
    "{indent}  local _chunk = redis.call('HMGET', {hash_key}, tunpack({keys_var}, _ci, _cj))"
  );
  let _ = writeln!(out, "{indent}  for _m = 1, _cj - _ci + 1 do");
  let _ = writeln!(
    out,
    "{indent}    {vals_var}[_ci + _m - 1] = tonumber(_chunk[_m]) or 0"
  );
  let _ = writeln!(out, "{indent}  end");
  let _ = writeln!(out, "{indent}end");
}

struct GroupOrderSpec<'a> {
  tbl: &'a TableDef,
  view: &'a CountViewDef,
  key_vars: &'a [Option<String>],
  cnt_var: &'a str,
  sub_vars: &'a [Option<String>],
  order_li: &'a [GroupOrderItem],
}

fn emit_group_sort_key(
  out: &mut String,
  ctx: &mut EmitCtx<'_>,
  spec: &GroupOrderSpec<'_>,
  indent: &str,
) -> String {
  let mut part_li = Vec::with_capacity(spec.order_li.len());
  for ord in spec.order_li {
    match ord.target {
      GroupOrderTarget::KeyCol { key_pos } => {
        let cname = &spec.view.key_col_li[key_pos];
        let col = spec.tbl.col(cname).expect("validated col");
        let kv = spec.key_vars[key_pos].as_deref().expect("decoded key");
        part_li.push(encode_key_part_lua(
          kv,
          col.ty,
          col.not_null,
          ord.asc,
          ord.nulls_first,
        ));
      }
      GroupOrderTarget::ProjCount { proj_idx } => {
        let val_var = if let Some(sv) = &spec.sub_vars[proj_idx] {
          sv.as_str()
        } else {
          spec.cnt_var
        };
        let be_v = format!("sbe_{}", ctx.next_id());
        let _ = writeln!(out, "{indent}local {be_v} = be8({val_var})");
        part_li.push(encode_key_part_lua(
          &be_v,
          SqlType::U64,
          true,
          ord.asc,
          ord.nulls_first,
        ));
      }
    }
  }
  part_li.join(" .. ")
}

/// Emit Lua code for a `GROUP BY` count query.
pub(super) fn emit_count_grouped(
  out: &mut String,
  ctx: &mut EmitCtx<'_>,
  sel: &BoundSelect,
  is_return: bool,
  indent: &str,
) -> Result<()> {
  let Some(CountQueryPlan::Grouped {
    view_idx,
    eq_bind_li,
    proj_li,
    order_li,
    ..
  }) = sel.count_plan.as_deref()
  else {
    unreachable!("expected Grouped count_plan");
  };

  let empty_ret = "{}";
  let (lim_const, lim_expr) = decode_limit(out, ctx, sel.limit.as_ref(), indent)?;
  let (off_const, off_expr_raw) = decode_offset(out, ctx, sel.offset.as_ref(), indent)?;
  let off_expr = if off_const == Some(0) {
    None
  } else {
    off_expr_raw
  };

  if lim_const == Some(0) || sel.always_empty {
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
  if !sel.const_filter_li.is_empty() && is_return {
    let mut cond_li = Vec::with_capacity(sel.const_filter_li.len());
    for cf in &sel.const_filter_li {
      cond_li.push(emit_cond_expr(out, ctx, cf, indent)?);
    }
    let _ = writeln!(
      out,
      "{indent}if not ({}) then return {empty_ret} end",
      cond_li.join(" and ")
    );
  }

  let view = &ctx.catalog.count_view_li[*view_idx];
  let tbl = ctx.catalog.table(&view.table).expect("validated table");

  // Case A: Every `key_col_li` is bound by an equality predicate -> direct O(1) point lookup.
  if eq_bind_li.len() == view.key_col_li.len() {
    if is_return && off_const.is_some_and(|o| o >= 1) {
      let _ = writeln!(out, "{indent}return {empty_ret}");
      return Ok(());
    }
    let mut eq_override: HashMap<usize, String> = HashMap::with_capacity(eq_bind_li.len());
    let mut guard_li = Vec::new();
    for (cname, ex) in eq_bind_li {
      let col = tbl.col(cname).expect("validated col");
      let raw = emit_expr_for_type(out, ctx, ex, Some(col.ty), indent)?;
      let var = format!("eq_{}_{}", cname, ctx.next_id());
      let _ = writeln!(out, "{indent}local {var} = {raw}");
      if !(col.not_null && is_guaranteed_non_null(ctx, ex)) {
        guard_li.push(col_non_null_cond(&var, col.ty));
      }
      let pos = view
        .key_col_li
        .iter()
        .position(|k| k == cname)
        .expect("eq key col");
      eq_override.insert(pos, var);
    }
    if !guard_li.is_empty() {
      let _ = writeln!(
        out,
        "{indent}if not ({}) then return {empty_ret} end",
        guard_li.join(" and ")
      );
    }
    if let Some(ov) = &off_expr
      && off_const.is_none()
    {
      let _ = writeln!(out, "{indent}if {ov} > 0 then return {empty_ret} end");
    }

    let (ke, _) = emit_cnt_key_expr(tbl, &view.key_col_li, view.include_null_key, true, |c| {
      let pos = view
        .key_col_li
        .iter()
        .position(|k| k == c)
        .expect("eq key col");
      eq_override[&pos].clone()
    });
    let k_var = format!("gk_{}", ctx.next_id());
    let c_var = format!("gn_{}", ctx.next_id());
    let _ = writeln!(out, "{indent}local {k_var} = {ke}");
    let _ = writeln!(
      out,
      "{indent}local {c_var} = tonumber(HGET('c:{}', {k_var})) or 0",
      view.name
    );
    let _ = writeln!(out, "{indent}if {c_var} <= 0 then return {empty_ret} end");

    let mut sub_vars = vec![None; proj_li.len()];
    for (pidx, p) in proj_li.iter().enumerate() {
      if let CountGroupProj::CountSubView {
        view_idx: sub_idx, ..
      } = p
      {
        let sub_view = &ctx.catalog.count_view_li[*sub_idx];
        let id = ctx.next_id();
        sub_vars[pidx] = Some(emit_subview_hmget(out, sub_view, &k_var, indent, id));
      }
    }
    let key_vars = vec![None; view.key_col_li.len()];
    let row_lit = format_grouped_row_literal(
      ctx,
      &GroupedRowFmtSpec {
        tbl,
        view,
        key_vars: &key_vars,
        eq_override: Some(&eq_override),
        cnt_var: &c_var,
        sub_vars: &sub_vars,
        proj_li,
      },
    );
    let _ = writeln!(out, "{indent}return {{ {row_lit} }}");
    return Ok(());
  }

  // Case B: Unfiltered full group scan (`HGETALL`) or strict-prefix `cg:<view>` scan + batched `HMGET`.
  let keys_var = format!("gks_{}", ctx.next_id());
  let cnts_var = format!("gns_{}", ctx.next_id());
  let n_var = format!("gn_{}", ctx.next_id());

  let sub_ind = if eq_bind_li.is_empty() {
    let hmap_var = format!("hm_{}", ctx.next_id());
    let _ = writeln!(
      out,
      "{indent}local {hmap_var} = redis.call('HGETALL', 'c:{}').map",
      view.name
    );
    let _ = writeln!(
      out,
      "{indent}local {keys_var}, {cnts_var}, {n_var} = {{}}, {{}}, 0"
    );
    let _ = writeln!(out, "{indent}if {hmap_var} then");
    let _ = writeln!(out, "{indent}  for _k, _v in pairs({hmap_var}) do");
    let _ = writeln!(out, "{indent}    local _nv = tonumber(_v) or 0");
    let _ = writeln!(out, "{indent}    if _nv > 0 then");
    let _ = writeln!(
      out,
      "{indent}      {n_var} = {n_var} + 1; {keys_var}[{n_var}] = _k; {cnts_var}[{n_var}] = _nv"
    );
    if ctx.bounded && lim_expr.is_none() {
      let _ = writeln!(
        out,
        "{indent}      if {n_var} > {} then error('result exceeds max_limit') end",
        ctx.max_limit
      );
    }
    let _ = writeln!(out, "{indent}    end");
    let _ = writeln!(out, "{indent}  end");
    let _ = writeln!(out, "{indent}end");
    indent.to_owned()
  } else {
    let (pfx_expr, pfx_guard) = emit_eq_param_key(out, ctx, tbl, view, eq_bind_li, false, indent)?;
    let pfx_var = format!("gpfx_{}", ctx.next_id());
    let _ = writeln!(out, "{indent}local {pfx_var} = {pfx_expr}");
    if let Some(g) = pfx_guard {
      let _ = writeln!(out, "{indent}if not ({g}) then return {empty_ret} end");
    }
    let raw_keys = format!("zgk_{}", ctx.next_id());
    let _ = writeln!(
      out,
      "{indent}local {raw_keys} = zscan('cg:{}', {pfx_var})",
      view.name
    );
    let _ = writeln!(out, "{indent}local {n_var} = #{raw_keys}");
    let _ = writeln!(out, "{indent}if {n_var} == 0 then return {empty_ret} end");
    if ctx.bounded && lim_expr.is_none() {
      let _ = writeln!(
        out,
        "{indent}if {n_var} > {} then error('result exceeds max_limit') end",
        ctx.max_limit
      );
    }
    let raw_cnts = format!("zgv_{}", ctx.next_id());
    emit_batch_hmget_into(
      out,
      &format!("'c:{}'", view.name),
      &raw_keys,
      &n_var,
      &raw_cnts,
      indent,
    );
    let _ = writeln!(
      out,
      "{indent}local {keys_var}, {cnts_var}, _kept = {{}}, {{}}, 0"
    );
    let _ = writeln!(out, "{indent}for _i = 1, {n_var} do");
    let _ = writeln!(out, "{indent}  local _nv = {raw_cnts}[_i]");
    let _ = writeln!(
      out,
      "{indent}  if _nv > 0 then _kept = _kept + 1; {keys_var}[_kept] = {raw_keys}[_i]; {cnts_var}[_kept] = _nv end"
    );
    let _ = writeln!(out, "{indent}end");
    let _ = writeln!(out, "{indent}{n_var} = _kept");
    indent.to_owned()
  };

  let _ = writeln!(out, "{sub_ind}if {n_var} == 0 then return {empty_ret} end");

  let mut needed_key_pos = HashSet::new();
  let mut sub_views: Vec<(usize, &CountViewDef, String)> = Vec::new();
  for (pidx, p) in proj_li.iter().enumerate() {
    match p {
      CountGroupProj::KeyCol { key_pos, .. } => {
        needed_key_pos.insert(*key_pos);
      }
      CountGroupProj::CountSubView { view_idx: sidx, .. } => {
        let sv_def = &ctx.catalog.count_view_li[*sidx];
        let sv_arr = format!("gsv_{pidx}_{}", ctx.next_id());
        sub_views.push((pidx, sv_def, sv_arr));
      }
      CountGroupProj::CountAll { .. } | CountGroupProj::CountZero { .. } => {}
    }
  }
  for ord in order_li {
    if let GroupOrderTarget::KeyCol { key_pos } = ord.target {
      needed_key_pos.insert(key_pos);
    }
  }

  // Fast unordered slice before key decoding/sub-view fetches when ORDER BY is absent.
  if order_li.is_empty() {
    let start_v = if let Some(ov) = &off_expr {
      format!("({ov} + 1)")
    } else {
      "1".to_owned()
    };
    let stop_v = if let Some(lv) = &lim_expr {
      let off_add = off_expr.as_deref().unwrap_or("0");
      format!("math.min({n_var}, {off_add} + {lv})")
    } else {
      n_var.clone()
    };
    let s_v = format!("gs_{}", ctx.next_id());
    let e_v = format!("ge_{}", ctx.next_id());
    let _ = writeln!(out, "{sub_ind}local {s_v}, {e_v} = {start_v}, {stop_v}");
    let _ = writeln!(out, "{sub_ind}if {s_v} > {e_v} then return {empty_ret} end");

    let mut sub_map: HashMap<usize, String> = HashMap::new();
    for (pidx, sv_def, sv_arr) in &sub_views {
      let sub_keys = format!("sk_{pidx}_{}", ctx.next_id());
      let sub_n = format!("sn_{pidx}_{}", ctx.next_id());
      let _ = writeln!(out, "{sub_ind}local {sub_keys}, {sub_n} = {{}}, 0");
      let _ = writeln!(
        out,
        "{sub_ind}for _i = {s_v}, {e_v} do {sub_n} = {sub_n} + 1; {sub_keys}[{sub_n}] = {keys_var}[_i] end"
      );
      emit_batch_hmget_into(
        out,
        &format!("'c:{}'", sv_def.name),
        &sub_keys,
        &sub_n,
        sv_arr,
        &sub_ind,
      );
      sub_map.insert(*pidx, sv_arr.clone());
    }

    let out_v = format!("res_{}", ctx.next_id());
    let _ = writeln!(out, "{sub_ind}local {out_v}, _on = {{}}, 0");
    let _ = writeln!(out, "{sub_ind}for _i = {s_v}, {e_v} do");
    let bi = format!("{sub_ind}  ");
    let _ = writeln!(out, "{bi}_on = _on + 1");
    let kv = format!("_k_{}", ctx.next_id());
    let cv = format!("_c_{}", ctx.next_id());
    let _ = writeln!(out, "{bi}local {kv}, {cv} = {keys_var}[_i], {cnts_var}[_i]");
    let key_vars = emit_cnt_key_decode(out, ctx, tbl, view, &kv, &needed_key_pos, &bi);
    let mut sub_row_vars = vec![None; proj_li.len()];
    for (pidx, sv_arr) in &sub_map {
      sub_row_vars[*pidx] = Some(format!("{sv_arr}[_on]"));
    }
    let row_lit = format_grouped_row_literal(
      ctx,
      &GroupedRowFmtSpec {
        tbl,
        view,
        key_vars: &key_vars,
        eq_override: None,
        cnt_var: &cv,
        sub_vars: &sub_row_vars,
        proj_li,
      },
    );
    let _ = writeln!(out, "{bi}{out_v}[_on] = {row_lit}");
    let _ = writeln!(out, "{sub_ind}end");
    let _ = writeln!(out, "{sub_ind}return {out_v}");
    return Ok(());
  }

  // Ordered GROUP BY: batch-fetch any subviews, build sortable list using top_put/sort_vals.
  let mut sub_map: HashMap<usize, String> = HashMap::new();
  for (pidx, sv_def, sv_arr) in &sub_views {
    emit_batch_hmget_into(
      out,
      &format!("'c:{}'", sv_def.name),
      &keys_var,
      &n_var,
      sv_arr,
      &sub_ind,
    );
    sub_map.insert(*pidx, sv_arr.clone());
  }

  let off_s = off_expr.as_deref().unwrap_or("0");
  let use_heap = lim_expr.is_some();
  let hlim_v = use_heap.then(|| format!("hl_{}", ctx.next_id()));
  if let (Some(hv), Some(lv)) = (&hlim_v, &lim_expr) {
    let _ = writeln!(out, "{sub_ind}local {hv} = ({off_s}) + ({lv})");
    let _ = writeln!(out, "{sub_ind}if {hv} <= 0 then return {empty_ret} end");
  }
  let sort_v = format!("gsort_{}", ctx.next_id());
  let _ = writeln!(out, "{sub_ind}local {sort_v} = {{}}");
  let _ = writeln!(out, "{sub_ind}for _i = 1, {n_var} do");
  let bi = format!("{sub_ind}  ");
  let kv = format!("_k_{}", ctx.next_id());
  let cv = format!("_c_{}", ctx.next_id());
  let _ = writeln!(out, "{bi}local {kv}, {cv} = {keys_var}[_i], {cnts_var}[_i]");
  let key_vars = emit_cnt_key_decode(out, ctx, tbl, view, &kv, &needed_key_pos, &bi);
  let mut sub_row_vars = vec![None; proj_li.len()];
  for (pidx, sv_arr) in &sub_map {
    sub_row_vars[*pidx] = Some(format!("{sv_arr}[_i]"));
  }
  let sk = emit_group_sort_key(
    out,
    ctx,
    &GroupOrderSpec {
      tbl,
      view,
      key_vars: &key_vars,
      cnt_var: &cv,
      sub_vars: &sub_row_vars,
      order_li,
    },
    &bi,
  );
  let sk_v = format!("sk_{}", ctx.next_id());
  let _ = writeln!(out, "{bi}local {sk_v} = {sk}");
  let row_lit = format_grouped_row_literal(
    ctx,
    &GroupedRowFmtSpec {
      tbl,
      view,
      key_vars: &key_vars,
      eq_override: None,
      cnt_var: &cv,
      sub_vars: &sub_row_vars,
      proj_li,
    },
  );
  if let Some(hv) = &hlim_v {
    let _ = writeln!(
      out,
      "{bi}if #{sort_v} < {hv} or {sk_v} < {sort_v}[1].k then top_put({sort_v}, {hv}, {sk_v}, {row_lit}) end"
    );
  } else {
    let _ = writeln!(
      out,
      "{bi}{sort_v}[#{sort_v} + 1] = {{ k = {sk_v}, v = {row_lit} }}"
    );
  }
  let _ = writeln!(out, "{sub_ind}end");
  let _ = writeln!(out, "{sub_ind}return sort_vals({sort_v}, {off_s})");
  Ok(())
}

/// Emit Lua boolean expression evaluating `EXISTS(SELECT ... FROM ... GROUP BY ...)`.
pub(super) fn emit_count_exists(
  out: &mut String,
  ctx: &mut EmitCtx<'_>,
  sel: &BoundSelect,
  indent: &str,
) -> Result<String> {
  let Some(CountQueryPlan::Grouped {
    view_idx,
    eq_bind_li,
    ..
  }) = sel.count_plan.as_deref()
  else {
    return Ok("false".to_owned());
  };
  let view = &ctx.catalog.count_view_li[*view_idx];
  let tbl = ctx.catalog.table(&view.table).expect("validated table");
  if eq_bind_li.is_empty() {
    return Ok(format!("(HLEN('c:{}') > 0)", view.name));
  }
  if eq_bind_li.len() == view.key_col_li.len() {
    let (ke, kg) = emit_eq_param_key(out, ctx, tbl, view, eq_bind_li, true, indent)?;
    let kv = format!("ek_{}", ctx.next_id());
    let _ = writeln!(out, "{indent}local {kv} = {ke}");
    let hit = format!("(HGET('c:{}', {kv}) ~= nil)", view.name);
    return Ok(match kg {
      Some(g) => format!("({g} and {hit})"),
      None => hit,
    });
  }
  let (pfx_e, kg) = emit_eq_param_key(out, ctx, tbl, view, eq_bind_li, false, indent)?;
  let pv = format!("epfx_{}", ctx.next_id());
  let _ = writeln!(out, "{indent}local {pv} = {pfx_e}");
  let hit = format!("(zscan('cg:{}', {pv}, nil, nil, 1)[1] ~= nil)", view.name);
  Ok(match kg {
    Some(g) => format!("({g} and {hit})"),
    None => hit,
  })
}
