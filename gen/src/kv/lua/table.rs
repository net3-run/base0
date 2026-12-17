use std::fmt::Write;

use ihash::{HashMap, HashMapExt, HashSet};

use super::{
  EmitCtx,
  count::{emit_cnt_del_batch, emit_cnt_mut_body},
  expr::{emit_expr_for_type, inv_for_ty, zero_const_for_type},
  proj::is_guaranteed_non_null,
  usage::TableUsage,
};
use crate::{
  Result,
  kv::{
    plan::{
      BoundExpr, BoundStmt,
      fold::{ConstInt, as_const_int},
    },
    schema::{Catalog, ColDef, IndexDef, MemberSlice, PartialPred, StorageSlot, TableDef},
  },
  sql::ast::{BinOp, Expr, SqlType},
};

#[derive(Clone, Copy)]
pub(super) enum HashSlice {
  Full,
  Range(usize, usize),
  Tail(usize),
}

impl HashSlice {
  pub fn emit(self, raw_var: &str) -> String {
    match self {
      Self::Full => raw_var.to_owned(),
      Self::Range(a, b) => format!("ssub({raw_var}, {a}, {b})"),
      Self::Tail(a) => format!("ssub({raw_var}, {a})"),
    }
  }
}

#[inline]
pub(super) fn col_non_null_cond(expr: &str, ty: SqlType) -> String {
  if ty == SqlType::Inet {
    format!("{expr} ~= nil and {expr} ~= ''")
  } else {
    format!("{expr} ~= nil")
  }
}

#[inline]
fn partial_col_non_null(partial: Option<&PartialPred>, col: &str) -> bool {
  matches!(
    partial,
    Some(PartialPred::NotNull(c) | PartialPred::GtZero(c) | PartialPred::EqZero(c)) if c == col
  )
}

fn encode_zkey_part_lua(
  expr: &str,
  ty: SqlType,
  col_not_null: bool,
  partial_non_null: bool,
  asc: bool,
  nulls_first: bool,
) -> String {
  let fixed = ty.fixed_size().is_some();
  let val_enc = if fixed {
    if ty.signed() {
      format!("signed_ord({expr})")
    } else {
      expr.to_owned()
    }
  } else {
    format!("lex_esc({expr})")
  };
  let val_dir = if asc {
    val_enc
  } else {
    inv_for_ty(&val_enc, ty, fixed)
  };
  if col_not_null {
    val_dir
  } else {
    let (nn_tag, null_tag) = if nulls_first {
      ("'\\001'", "'\\000'")
    } else {
      ("'\\000'", "'\\001'")
    };
    if partial_non_null {
      format!("{nn_tag} .. {val_dir}")
    } else {
      let cond = col_non_null_cond(expr, ty);
      format!("(({cond}) and ({nn_tag} .. {val_dir}) or {null_tag})")
    }
  }
}

/// Encode a single index key part with strict order preservation (`signed_ord` for signed ints,
/// explicit `NULLS FIRST` / `NULLS LAST`, and bit-inversion for `DESC`).
pub(super) fn encode_key_part_lua(
  expr: &str,
  ty: SqlType,
  not_null: bool,
  asc: bool,
  nulls_first: bool,
) -> String {
  encode_zkey_part_lua(expr, ty, not_null, false, asc, nulls_first)
}

/// Hash unique index lookup needs escaping only for non-trailing variable-length columns.
pub(super) fn encode_ukey_part_lua(
  expr: &str,
  ty: SqlType,
  not_null: bool,
  is_last: bool,
) -> String {
  if (ty.fixed_size().is_some() && not_null) || is_last {
    expr.to_owned()
  } else {
    format!("lex_esc({expr})")
  }
}

/// SQL comparisons with a NULL operand never match an index entry.
pub(super) fn emit_key_arg(
  out: &mut String,
  ctx: &mut EmitCtx<'_>,
  col: &ColDef,
  ex: &BoundExpr<BoundStmt>,
  indent: &str,
  guard_li: &mut Vec<String>,
) -> Result<String> {
  let value = emit_expr_for_type(out, ctx, ex, Some(col.ty), indent)?;
  if (col.not_null && is_guaranteed_non_null(ctx, ex))
    || matches!(
      ex,
      Expr::Int(_) | Expr::Neg(_) | Expr::Bool(_) | Expr::NowEpoch
    )
  {
    return Ok(value);
  }
  let var = format!("key_{}", ctx.next_id());
  let _ = writeln!(out, "{indent}local {var} = {value}");
  guard_li.push(col_non_null_cond(&var, col.ty));
  Ok(var)
}

pub(super) fn emit_ukey_expr(
  out: &mut String,
  ctx: &mut EmitCtx<'_>,
  tbl: &TableDef,
  idx_def: &IndexDef,
  key_expr_li: &[BoundExpr<BoundStmt>],
  indent: &str,
) -> Result<String> {
  // Single-column hash keys pass nil directly to the lookup helper.
  if let [ex] = key_expr_li
    && let Some(k) = idx_def.key_li.first()
    && let Some(col) = tbl.col(&k.name)
    && col.ty != SqlType::Inet
  {
    return emit_expr_for_type(out, ctx, ex, Some(col.ty), indent);
  }
  let n = idx_def.key_li.len();
  let mut part_li = Vec::with_capacity(key_expr_li.len());
  let mut guard_li = Vec::new();
  for (pos, (k, ex)) in idx_def.key_li.iter().zip(key_expr_li).enumerate() {
    let col = tbl.col(&k.name).expect("validated col");
    let arg = emit_key_arg(out, ctx, col, ex, indent, &mut guard_li)?;
    part_li.push(encode_ukey_part_lua(
      &arg,
      col.ty,
      col.not_null,
      pos + 1 == n,
    ));
  }
  Ok(guard_key(part_li.join(" .. "), guard_li))
}

pub(super) fn guard_key(key: String, guard_li: Vec<String>) -> String {
  if guard_li.is_empty() {
    key
  } else {
    format!("(({}) and ({key}) or nil)", guard_li.join(" and "))
  }
}

/// Extract a payload column directly from a serialized `t:<table>` value without full `unpack`.
pub(super) fn col_hash_slice(tbl: &TableDef, col_name: &str) -> Option<HashSlice> {
  let col = tbl.col(col_name)?;
  match col.slot {
    StorageSlot::Fixed { off, len } => Some(HashSlice::Range(off, off + len - 1)),
    StorageSlot::Var {
      idx: 0,
      nullable: false,
    } if col.ty != SqlType::Inet => {
      let var_cnt = tbl
        .col_li
        .iter()
        .filter(|c| matches!(c.slot, StorageSlot::Var { .. }))
        .count();
      if var_cnt == 1 {
        if tbl.fixed_len == 0 {
          Some(HashSlice::Full)
        } else {
          Some(HashSlice::Tail(tbl.fixed_len + 1))
        }
      } else {
        None
      }
    }
    _ => None,
  }
}

/// Map all needed columns on `tbl` directly from `(pk_expr, raw_var)` when no `var_dec`/`inet_dec`
/// cursor is needed, returning `None` if any needed column requires sequential decoding.
pub(super) fn raw_hash_col_expr_li(
  tbl: &TableDef,
  pk_expr: &str,
  raw_var: &str,
  col_set: &HashSet<String>,
) -> Option<Vec<(String, String)>> {
  let mut out = Vec::with_capacity(col_set.len());
  for col in col_set {
    if col == &tbl.pk_col {
      out.push((col.clone(), pk_expr.to_owned()));
    } else {
      let slice = col_hash_slice(tbl, col)?;
      out.push((col.clone(), slice.emit(raw_var)));
    }
  }
  Some(out)
}

#[derive(Default)]
pub(super) struct CseScope {
  pub part_map: HashMap<String, String>,
  pub part_col_map: HashMap<String, String>,
  pub pair_map: HashMap<String, (String, usize)>,
}

fn zkey_part_li(tbl: &TableDef, idx: &IndexDef, row_var: &str, cse: &CseScope) -> Vec<String> {
  let mut part_li =
    Vec::with_capacity(idx.key_li.len() + usize::from(idx.append_pk) + idx.include_li.len());
  for k in &idx.key_li {
    let col = tbl.col(&k.name).expect("validated col");
    let raw_expr = encode_zkey_part_lua(
      &format!("{row_var}.{}", k.name),
      col.ty,
      col.not_null,
      partial_col_non_null(idx.partial.as_ref(), &k.name),
      k.asc,
      k.nulls_first,
    );
    part_li.push(cse.part_map.get(&raw_expr).cloned().unwrap_or(raw_expr));
  }
  if idx.append_pk {
    part_li.push(format!("{row_var}.{}", tbl.pk_col));
  }
  for name in &idx.include_li {
    part_li.push(format!("{row_var}.{name}"));
  }
  part_li
}

fn pick_pair_pos_li(part_li: &[String], cand_rank: &HashMap<String, usize>) -> Vec<Option<String>> {
  let mut selected = Vec::new();
  let mut i = 0;
  while i < part_li.len() {
    if i + 1 < part_li.len() && !part_li[i].contains(' ') && !part_li[i + 1].contains(' ') {
      let cur_pair = format!("{} .. {}", part_li[i], part_li[i + 1]);
      if let Some(&cur_cnt) = cand_rank.get(&cur_pair) {
        let next_better = if i + 2 < part_li.len() && !part_li[i + 2].contains(' ') {
          let next_pair = format!("{} .. {}", part_li[i + 1], part_li[i + 2]);
          cand_rank.get(&next_pair).is_some_and(|&c| c > cur_cnt)
        } else {
          false
        };
        if !next_better {
          selected.push(Some(cur_pair));
          i += 2;
          continue;
        }
      }
    }
    selected.push(None);
    i += 1;
  }
  selected
}

/// Emit Lua code for a ZSet member key of `idx` on `row_var`, substituting hoisted CSE locals if available.
pub(super) fn zkey_expr_with_cse(
  tbl: &TableDef,
  idx: &IndexDef,
  row_var: &str,
  cse: &CseScope,
) -> String {
  let part_li = zkey_part_li(tbl, idx, row_var, cse);
  if cse.pair_map.is_empty() {
    return part_li.join(" .. ");
  }
  let mut collapsed = Vec::with_capacity(part_li.len());
  let mut i = 0;
  while i < part_li.len() {
    if i + 1 < part_li.len() && !part_li[i].contains(' ') && !part_li[i + 1].contains(' ') {
      let key = format!("{} .. {}", part_li[i], part_li[i + 1]);
      if let Some((var, cur_cnt)) = cse.pair_map.get(&key) {
        let next_better = if i + 2 < part_li.len() && !part_li[i + 2].contains(' ') {
          let next_key = format!("{} .. {}", part_li[i + 1], part_li[i + 2]);
          cse
            .pair_map
            .get(&next_key)
            .is_some_and(|&(_, c)| c > *cur_cnt)
        } else {
          false
        };
        if !next_better {
          collapsed.push(var.clone());
          i += 2;
          continue;
        }
      }
    }
    collapsed.push(part_li[i].clone());
    i += 1;
  }
  collapsed.join(" .. ")
}

/// Emit Lua code for a unique hash field key of `idx` on `row_var`.
pub(super) fn ukey_expr_inline(
  tbl: &TableDef,
  idx: &IndexDef,
  row_var: &str,
  cse: &CseScope,
) -> String {
  let n = idx.key_li.len();
  let mut part_li = Vec::with_capacity(n);
  for (pos, k) in idx.key_li.iter().enumerate() {
    let col = tbl.col(&k.name).expect("validated col");
    let raw_expr = encode_ukey_part_lua(
      &format!("{row_var}.{}", k.name),
      col.ty,
      col.not_null,
      pos + 1 == n,
    );
    part_li.push(cse.part_map.get(&raw_expr).cloned().unwrap_or(raw_expr));
  }
  part_li.join(" .. ")
}

pub(super) fn emit_table_fn(
  out: &mut String,
  tbl: &TableDef,
  catalog: &Catalog,
  usage: &TableUsage,
) {
  if !usage.any() {
    return;
  }

  let t = &tbl.name;
  let all_mask = usage.all_idx_mask;
  let has_mut = all_mask != 0 || usage.has_mat_cnt();
  let need_pack = usage.insert || usage.update;
  let need_unpack = usage.read || (usage.delete && has_mut);

  let fixed_li: Vec<_> = tbl
    .col_li
    .iter()
    .filter(|c| matches!(c.slot, StorageSlot::Fixed { .. }))
    .collect();
  let var_li: Vec<_> = tbl
    .col_li
    .iter()
    .filter(|c| matches!(c.slot, StorageSlot::Var { .. }))
    .collect();

  let mut field_li = vec![format!("t = 't:{t}'"), format!("pk = '{}'", tbl.pk_col)];
  if usage.insert {
    field_li.push(format!("s = 's:{t}'"));
  }
  if usage.pk_scan {
    field_li.push(format!("pkz = 'pk:{t}'"));
  }
  let _ = writeln!(out, "local T_{t} = {{ {} }}\n", field_li.join(", "));

  if need_pack {
    emit_tbl_pack(out, tbl, &fixed_li, &var_li);
  }
  if need_unpack {
    emit_tbl_unpack(out, tbl, &fixed_li, &var_li);
  }

  for (idx_pos, idx) in tbl.index_li.iter().enumerate() {
    if usage.needs_uk_fn(idx_pos, idx.unique) {
      emit_idx_key_fn(out, tbl, idx);
    }
  }

  if has_mut && usage.insert {
    emit_idx_mut_fn(out, tbl, catalog, true, all_mask, usage);
  }
  if has_mut && usage.delete {
    emit_idx_mut_fn(out, tbl, catalog, false, all_mask, usage);
  }
  if has_mut && usage.batch_del {
    emit_idx_del_batch_fn(out, tbl, catalog, all_mask, usage);
  }
}

fn emit_tbl_pack(out: &mut String, tbl: &TableDef, fixed_li: &[&ColDef], var_li: &[&ColDef]) {
  let _ = writeln!(out, "function T_{}.pack(r)", tbl.name);
  let mut part_li = Vec::with_capacity(fixed_li.len() + var_li.len());
  for c in fixed_li {
    part_li.push(format!("r.{}", c.name));
  }
  for (pos_i, c) in var_li.iter().enumerate() {
    if let StorageSlot::Var { nullable, .. } = c.slot {
      let is_last = pos_i + 1 == var_li.len();
      if c.ty == SqlType::Inet {
        part_li.push(format!("inet_enc(r.{})", c.name));
      } else if nullable && (is_last || c.ty.fixed_size().is_some()) {
        part_li.push(format!("opt_raw_enc(r.{})", c.name));
      } else if nullable {
        part_li.push(format!("opt_enc(r.{})", c.name));
      } else if is_last {
        part_li.push(format!("r.{}", c.name));
      } else {
        part_li.push(format!("var_enc(r.{})", c.name));
      }
    }
  }
  if part_li.is_empty() {
    out.push_str("  return ''\nend\n\n");
  } else if part_li.len() <= 8 {
    let _ = writeln!(out, "  return {}\nend\n", part_li.join(" .. "));
  } else {
    out.push_str("  return tconcat({\n");
    for p in &part_li {
      let _ = writeln!(out, "    {p},");
    }
    out.push_str("  })\nend\n\n");
  }
}

fn var_col_decode_expr(c: &ColDef, is_last: bool, raw_var: &str, pos_var: &str) -> String {
  let nullable = matches!(c.slot, StorageSlot::Var { nullable: true, .. });
  if c.ty == SqlType::Inet {
    format!("inet_dec({raw_var}, {pos_var})")
  } else if nullable && let Some(w) = c.ty.fixed_size() {
    format!("opt_fix_dec({raw_var}, {pos_var}, {w})")
  } else if nullable && is_last {
    format!("opt_tail_dec({raw_var}, {pos_var})")
  } else if nullable {
    format!("opt_dec({raw_var}, {pos_var})")
  } else if is_last {
    format!("ssub({raw_var}, {pos_var})")
  } else {
    format!("var_dec({raw_var}, {pos_var})")
  }
}

/// Format the unique hash value (`pk` optionally followed by fixed-width `u_include_li` columns).
pub(super) fn unique_val_expr(tbl: &TableDef, idx: &IndexDef, row_var: &str) -> String {
  if idx.u_include_li.is_empty() {
    format!("{row_var}.{}", tbl.pk_col)
  } else {
    let mut part_li = Vec::with_capacity(1 + idx.u_include_li.len());
    part_li.push(format!("{row_var}.{}", tbl.pk_col));
    for c in &idx.u_include_li {
      part_li.push(format!("{row_var}.{c}"));
    }
    part_li.join(" .. ")
  }
}

pub(super) struct RawColSpec<'a> {
  pub tbl: &'a TableDef,
  pub raw_var: &'a str,
  pub pk_expr: Option<&'a str>,
  pub needed_col_set: &'a HashSet<String>,
  pub skip_col: Option<&'a str>,
  pub indent: &'a str,
}

/// Decode only `needed_col_set` from a raw `t:<table>` byte buffer without constructing a row table,
/// stopping variable-column scanning immediately after the last referenced variable column.
pub(super) fn emit_raw_col_li(
  out: &mut String,
  spec: RawColSpec<'_>,
  next_id: &mut impl FnMut() -> usize,
) -> Vec<(String, String)> {
  let RawColSpec {
    tbl,
    raw_var,
    pk_expr,
    needed_col_set,
    skip_col,
    indent,
  } = spec;
  if let Some(pk) = pk_expr
    && let Some(mut expr_li) = raw_hash_col_expr_li(tbl, pk, raw_var, needed_col_set)
  {
    if let Some(sc) = skip_col {
      expr_li.retain(|(name, _)| name != sc);
    }
    return expr_li;
  }

  let is_needed = |name: &str| skip_col != Some(name) && needed_col_set.contains(name);
  let mut out_li = Vec::with_capacity(needed_col_set.len());
  if let Some(pk) = pk_expr
    && is_needed(&tbl.pk_col)
  {
    out_li.push((tbl.pk_col.clone(), pk.to_owned()));
  }
  let mut var_li = Vec::new();
  for c in &tbl.col_li {
    match c.slot {
      StorageSlot::Fixed { off, len } if is_needed(&c.name) => {
        out_li.push((
          c.name.clone(),
          HashSlice::Range(off, off + len - 1).emit(raw_var),
        ));
      }
      StorageSlot::Var { .. } => var_li.push(c),
      _ => {}
    }
  }
  let Some(last_needed) = var_li.iter().rposition(|c| is_needed(&c.name)) else {
    return out_li;
  };
  let pos_v = format!("pos_{}", next_id());
  let _ = writeln!(out, "{indent}local {pos_v} = {}", tbl.fixed_len + 1);
  for (pos_i, c) in var_li[..=last_needed].iter().enumerate() {
    let is_last = pos_i + 1 == var_li.len();
    let assign = var_col_decode_expr(c, is_last, raw_var, &pos_v);
    let need_next = pos_i < last_needed;
    if is_needed(&c.name) {
      let cv = format!("c_{}_{}", c.name, next_id());
      if need_next {
        let _ = writeln!(out, "{indent}local {cv}, {pos_v} = {assign}");
      } else {
        let _ = writeln!(out, "{indent}local {cv} = {assign}");
      }
      out_li.push((c.name.clone(), cv));
    } else if need_next {
      let _ = writeln!(out, "{indent}local _, {pos_v} = {assign}");
    }
  }
  out_li
}

pub(super) fn emit_tbl_unpack(
  out: &mut String,
  tbl: &TableDef,
  fixed_li: &[&ColDef],
  var_li: &[&ColDef],
) {
  let _ = writeln!(out, "function T_{}.unpack(id_be8, raw)", tbl.name);

  let tail_raw_var = var_li.len() == 1
    && matches!(
      var_li[0].slot,
      StorageSlot::Var {
        nullable: false,
        ..
      }
    )
    && var_li[0].ty != SqlType::Inet;

  if tail_raw_var || var_li.is_empty() {
    let mut kv_li = Vec::with_capacity(1 + fixed_li.len() + usize::from(tail_raw_var));
    kv_li.push(format!("{} = id_be8", tbl.pk_col));
    for c in fixed_li {
      if let StorageSlot::Fixed { off, len } = c.slot {
        kv_li.push(format!("{} = ssub(raw, {off}, {})", c.name, off + len - 1));
      }
    }
    if tail_raw_var {
      let c = var_li[0];
      if fixed_li.is_empty() {
        kv_li.push(format!("{} = raw", c.name));
      } else {
        kv_li.push(format!("{} = ssub(raw, {})", c.name, tbl.fixed_len + 1));
      }
    }
    let _ = writeln!(out, "  return {{ {} }}\nend\n", kv_li.join(", "));
    return;
  }

  let mut kv_li = Vec::with_capacity(1 + fixed_li.len());
  kv_li.push(format!("{} = id_be8", tbl.pk_col));
  for c in fixed_li {
    if let StorageSlot::Fixed { off, len } = c.slot {
      kv_li.push(format!("{} = ssub(raw, {off}, {})", c.name, off + len - 1));
    }
  }
  let _ = writeln!(out, "  local r = {{ {} }}", kv_li.join(", "));
  let _ = writeln!(out, "  local pos = {}", tbl.fixed_len + 1);

  for (pos_i, c) in var_li.iter().enumerate() {
    if matches!(c.slot, StorageSlot::Var { .. }) {
      let is_last = pos_i + 1 == var_li.len();
      let assign = var_col_decode_expr(c, is_last, "raw", "pos");
      let no_adv = is_last
        && matches!(
          c.slot,
          StorageSlot::Var {
            nullable: false,
            ..
          }
        )
        && c.ty != SqlType::Inet;
      if is_last || no_adv {
        let _ = writeln!(out, "  r.{} = {assign}", c.name);
      } else {
        let _ = writeln!(out, "  r.{}, pos = {assign}", c.name);
      }
    }
  }
  out.push_str("  return r\nend\n\n");
}

#[inline]
pub(super) fn idx_has_nullable_col(tbl: &TableDef, idx: &IndexDef) -> bool {
  idx
    .key_li
    .iter()
    .any(|k| tbl.col(&k.name).is_some_and(|c| !c.not_null))
}

pub(super) fn emit_idx_key_fn(out: &mut String, tbl: &TableDef, idx: &IndexDef) {
  let n = idx.key_li.len();
  let _ = writeln!(out, "function T_{}.uk_{}(r)", tbl.name, idx.name);
  let mut null_guard_li = Vec::new();
  let mut part_li = Vec::with_capacity(n);
  for (pos, k) in idx.key_li.iter().enumerate() {
    let col = tbl.col(&k.name).expect("validated col");
    let rec_col = format!("r.{}", k.name);
    if !col.not_null {
      if col.ty == SqlType::Inet {
        null_guard_li.push(format!("{rec_col} == nil or {rec_col} == ''"));
      } else {
        null_guard_li.push(format!("{rec_col} == nil"));
      }
    }
    part_li.push(encode_ukey_part_lua(
      &rec_col,
      col.ty,
      col.not_null,
      pos + 1 == n,
    ));
  }
  if !null_guard_li.is_empty() {
    let _ = writeln!(
      out,
      "  if {} then return nil end",
      null_guard_li.join(" or ")
    );
  }
  let _ = writeln!(out, "  return {}", part_li.join(" .. "));
  out.push_str("end\n\n");
}

pub(super) struct IdxOp<'a> {
  pub pos: usize,
  pub guard: Option<String>,
  pub idx: &'a IndexDef,
  pub need_u: bool,
  pub need_z: bool,
}

pub(super) fn collect_idx_op_li<'a>(
  tbl: &'a TableDef,
  mask: u64,
  u: &TableUsage,
) -> Vec<IdxOp<'a>> {
  let mut item_li = Vec::new();
  for (pos, idx) in tbl.index_li.iter().enumerate() {
    if pos >= 64 || (mask & (1u64 << pos)) == 0 {
      continue;
    }
    let need_u = idx.unique;
    let need_z = u.needs_zset(pos);
    if need_u || need_z {
      item_li.push(IdxOp {
        pos,
        guard: partial_guard_expr(tbl, idx.partial.as_ref(), "r"),
        idx,
        need_u,
        need_z,
      });
    }
  }
  item_li
}

/// Hoist repeated encoded index key parts and repeated adjacent pairs into locals.
pub(super) fn emit_cse(
  out: &mut String,
  tbl: &TableDef,
  idx_li: &[(&IndexDef, bool, bool)],
  row_var: &str,
  seed_map: Option<&HashMap<String, String>>,
  (prefix, indent): (&str, &str),
) -> CseScope {
  let mut slot_map: HashMap<String, usize> = HashMap::new();
  let mut entry_li: Vec<(String, String, usize)> = Vec::new();
  let mut scope = CseScope::default();
  let mut bump = |expr: String, col_name: &str| {
    if !expr.contains('(') {
      return;
    }
    if let Some(var) = seed_map.and_then(|m| m.get(&expr)) {
      scope.part_map.insert(expr.clone(), var.clone());
      scope.part_col_map.insert(expr, col_name.to_owned());
      return;
    }
    if let Some(&pos) = slot_map.get(&expr) {
      entry_li[pos].2 += 1;
    } else {
      let pos = entry_li.len();
      slot_map.insert(expr.clone(), pos);
      entry_li.push((expr, col_name.to_owned(), 1));
    }
  };
  for &(idx, need_u, need_z) in idx_li {
    if need_z {
      for k in &idx.key_li {
        let col = tbl.col(&k.name).expect("validated col");
        bump(
          encode_zkey_part_lua(
            &format!("{row_var}.{}", k.name),
            col.ty,
            col.not_null,
            partial_col_non_null(idx.partial.as_ref(), &k.name),
            k.asc,
            k.nulls_first,
          ),
          &k.name,
        );
      }
    }
    if need_u && !idx_has_nullable_col(tbl, idx) {
      let n = idx.key_li.len();
      for (pos, k) in idx.key_li.iter().enumerate() {
        let col = tbl.col(&k.name).expect("validated col");
        bump(
          encode_ukey_part_lua(
            &format!("{row_var}.{}", k.name),
            col.ty,
            col.not_null,
            pos + 1 == n,
          ),
          &k.name,
        );
      }
    }
  }

  let mut idx_n = 0usize;
  for (expr, col_name, count) in entry_li {
    if count >= 2 {
      idx_n += 1;
      let var = format!("{prefix}{idx_n}");
      let _ = writeln!(out, "{indent}local {var} = {expr}");
      scope.part_col_map.insert(expr.clone(), col_name);
      scope.part_map.insert(expr, var);
    }
  }

  // Sliding-window scan across ZSet keys to catch shared suffixes like `_k1 .. _k2`.
  let zpart_li_set: Vec<Vec<String>> = idx_li
    .iter()
    .filter(|&&(_, _, need_z)| need_z)
    .map(|&(idx, ..)| zkey_part_li(tbl, idx, row_var, &scope))
    .collect();
  let mut raw_pair_cnt: HashMap<String, usize> = HashMap::new();
  for part_li in &zpart_li_set {
    for i in 0..part_li.len().saturating_sub(1) {
      if !part_li[i].contains(' ') && !part_li[i + 1].contains(' ') {
        let pair = format!("{} .. {}", part_li[i], part_li[i + 1]);
        *raw_pair_cnt.entry(pair).or_insert(0) += 1;
      }
    }
  }
  raw_pair_cnt.retain(|_, cnt| *cnt >= 2);
  if !raw_pair_cnt.is_empty() {
    let mut use_slot: HashMap<String, usize> = HashMap::new();
    let mut use_li: Vec<(String, usize)> = Vec::new();
    for part_li in &zpart_li_set {
      for pair in pick_pair_pos_li(part_li, &raw_pair_cnt)
        .into_iter()
        .flatten()
      {
        if let Some(&pos) = use_slot.get(&pair) {
          use_li[pos].1 += 1;
        } else {
          let pos = use_li.len();
          use_slot.insert(pair.clone(), pos);
          use_li.push((pair, 1));
        }
      }
    }
    for (pair, count) in use_li {
      if count >= 2 {
        idx_n += 1;
        let var = format!("{prefix}{idx_n}");
        let _ = writeln!(out, "{indent}local {var} = {pair}");
        scope.pair_map.insert(pair, (var, count));
      }
    }
  }
  scope
}

fn emit_idx_mut_fn(
  out: &mut String,
  tbl: &TableDef,
  catalog: &Catalog,
  is_add: bool,
  mask: u64,
  u: &TableUsage,
) {
  let fn_pfx = if is_add { "idx_add" } else { "idx_del" };
  let _ = writeln!(out, "function T_{}.{fn_pfx}(r)", tbl.name);
  emit_idx_mut_body(out, tbl, is_add, mask, u, "  ");
  emit_cnt_mut_body(out, tbl, catalog, &u.cnt_view_li, is_add, "  ");
  out.push_str("end\n\n");
}

fn emit_idx_del_batch_fn(
  out: &mut String,
  tbl: &TableDef,
  catalog: &Catalog,
  mask: u64,
  u: &TableUsage,
) {
  let _ = writeln!(out, "function T_{}.idx_del_batch(row_li, skip_z)", tbl.name);
  out.push_str("  if #row_li == 0 then return end\n");

  if mask != 0 {
    let item_li = collect_idx_op_li(tbl, mask, u);
    for item in &item_li {
      if item.need_u {
        let _ = writeln!(out, "  local u_{}, un_{} = {{}}, 0", item.pos, item.pos);
      }
      if item.need_z {
        let _ = writeln!(
          out,
          "  local z_{}, zn_{}, s_{} = {{}}, 0, (skip_z ~= 'i:{}')",
          item.pos, item.pos, item.pos, item.idx.name
        );
      }
    }
    out.push_str("  for i = 1, #row_li do\n    local r = row_li[i]\n");
    let cse_spec: Vec<(&IndexDef, bool, bool)> = item_li
      .iter()
      .map(|it| (it.idx, it.need_u, it.need_z))
      .collect();
    let cse = emit_cse(out, tbl, &cse_spec, "r", None, ("_k", "    "));
    let mut i = 0usize;
    while i < item_li.len() {
      let cur_guard = item_li[i].guard.as_deref();
      let mut end = i + 1;
      while end < item_li.len() && item_li[end].guard.as_deref() == cur_guard {
        end += 1;
      }
      let ind = if let Some(g) = cur_guard {
        let _ = writeln!(out, "    if {g} then");
        "      "
      } else {
        "    "
      };
      for item in &item_li[i..end] {
        if item.need_u {
          let n = item.pos;
          if idx_has_nullable_col(tbl, item.idx) {
            let _ = writeln!(
              out,
              "{ind}local uk_{n} = T_{}.uk_{}(r)",
              tbl.name, item.idx.name
            );
            let _ = writeln!(
              out,
              "{ind}if uk_{n} ~= nil then un_{n} = un_{n} + 1; u_{n}[un_{n}] = uk_{n} end"
            );
          } else {
            let uk_expr = ukey_expr_inline(tbl, item.idx, "r", &cse);
            let _ = writeln!(out, "{ind}un_{n} = un_{n} + 1; u_{n}[un_{n}] = {uk_expr}");
          }
        }
        if item.need_z {
          let n = item.pos;
          let zk_expr = zkey_expr_with_cse(tbl, item.idx, "r", &cse);
          let _ = writeln!(
            out,
            "{ind}if s_{n} then zn_{n} = zn_{n} + 1; z_{n}[zn_{n}] = {zk_expr} end"
          );
        }
      }
      if cur_guard.is_some() {
        out.push_str("    end\n");
      }
      i = end;
    }
    out.push_str("  end\n");
    for item in &item_li {
      if item.need_u {
        let n = item.pos;
        let _ = writeln!(
          out,
          "  if un_{n} > 0 then HDEL_M('u:{}', u_{n}) end",
          item.idx.name
        );
      }
      if item.need_z {
        let n = item.pos;
        let _ = writeln!(
          out,
          "  if zn_{n} > 0 then ZREM_M('i:{}', z_{n}) end",
          item.idx.name
        );
      }
    }
  }
  emit_cnt_del_batch(out, tbl, catalog, &u.cnt_view_li);
  out.push_str("end\n\n");
}

fn emit_idx_mut_body(
  out: &mut String,
  tbl: &TableDef,
  is_add: bool,
  mask: u64,
  u: &TableUsage,
  base_indent: &str,
) {
  let item_li = collect_idx_op_li(tbl, mask, u);
  let cse_spec: Vec<(&IndexDef, bool, bool)> = item_li
    .iter()
    .map(|it| (it.idx, it.need_u, it.need_z))
    .collect();
  let cse = emit_cse(out, tbl, &cse_spec, "r", None, ("_k", base_indent));
  let mut i = 0usize;
  while i < item_li.len() {
    let cur_guard = item_li[i].guard.as_deref();
    let mut end = i + 1;
    while end < item_li.len() && item_li[end].guard.as_deref() == cur_guard {
      end += 1;
    }

    let indent = if let Some(g) = cur_guard {
      let _ = writeln!(out, "{base_indent}if {g} then");
      format!("{base_indent}  ")
    } else {
      base_indent.to_owned()
    };

    for item in &item_li[i..end] {
      if item.need_u {
        let nullable = idx_has_nullable_col(tbl, item.idx);
        let uval = unique_val_expr(tbl, item.idx, "r");
        if nullable {
          let uk_v = format!("uk_{}", item.pos);
          let _ = writeln!(
            out,
            "{indent}local {uk_v} = T_{}.uk_{}(r)",
            tbl.name, item.idx.name
          );
          if is_add {
            let _ = writeln!(
              out,
              "{indent}if {uk_v} ~= nil then HSET('u:{}', {uk_v}, {uval}) end",
              item.idx.name
            );
          } else {
            let _ = writeln!(
              out,
              "{indent}if {uk_v} ~= nil then HDEL('u:{}', {uk_v}) end",
              item.idx.name
            );
          }
        } else {
          let uk_expr = ukey_expr_inline(tbl, item.idx, "r", &cse);
          if is_add {
            let _ = writeln!(
              out,
              "{indent}HSET('u:{}', {uk_expr}, {uval})",
              item.idx.name
            );
          } else {
            let _ = writeln!(out, "{indent}HDEL('u:{}', {uk_expr})", item.idx.name);
          }
        }
      }
      if item.need_z {
        let cmd = if is_add { "ZADD" } else { "ZREM" };
        let zk_expr = zkey_expr_with_cse(tbl, item.idx, "r", &cse);
        let _ = writeln!(out, "{indent}{cmd}('i:{}', {zk_expr})", item.idx.name);
      }
    }

    if cur_guard.is_some() {
      let _ = writeln!(out, "{base_indent}end");
    }
    i = end;
  }
}

pub(super) fn partial_guard_expr(
  tbl: &TableDef,
  partial: Option<&PartialPred>,
  rec: &str,
) -> Option<String> {
  partial_guard_with(tbl, partial, |col| format!("{rec}.{col}"))
}

pub(super) fn partial_guard_with(
  tbl: &TableDef,
  partial: Option<&PartialPred>,
  mut col_expr: impl FnMut(&str) -> String,
) -> Option<String> {
  match partial {
    None => None,
    Some(PartialPred::GtZero(col)) => {
      let col_def = tbl.col(col).expect("validated partial col");
      let val = col_expr(col);
      let zero = zero_const_for_type(col_def.ty);
      let cmp = if col_def.ty.signed() {
        format!("sbyte({val}, 1) < 128 and {val} ~= {zero}")
      } else {
        format!("{val} > {zero}")
      };
      if col_def.not_null {
        Some(cmp)
      } else {
        Some(format!("{val} ~= nil and {cmp}"))
      }
    }
    Some(PartialPred::EqZero(col)) => {
      let col_def = tbl.col(col).expect("validated partial col");
      let val = col_expr(col);
      let zero = zero_const_for_type(col_def.ty);
      if col_def.not_null {
        Some(format!("{val} == {zero}"))
      } else {
        Some(format!("{val} ~= nil and {val} == {zero}"))
      }
    }
    Some(PartialPred::NotNull(col)) => {
      let col_def = tbl.col(col).expect("validated partial col");
      Some(col_non_null_cond(&col_expr(col), col_def.ty))
    }
  }
}

pub(super) fn table_has_other_index(
  tbl: &TableDef,
  usage: &TableUsage,
  scanned_idx_pos: usize,
) -> bool {
  usage.pk_scan
    || usage.has_mat_cnt()
    || tbl
      .index_li
      .iter()
      .enumerate()
      .any(|(pos, idx)| pos != scanned_idx_pos && (idx.unique || usage.needs_zset(pos)))
}

#[derive(Clone, Copy, PartialEq, Eq)]
pub(super) enum TriBool {
  True,
  False,
  Unknown,
}

fn is_col_ref(expr: &Expr<BoundStmt>, col: &str, alias: Option<&str>) -> bool {
  matches!(
    expr,
    Expr::Col { qualifier, name }
      if name == col && qualifier.as_deref().is_none_or(|q| alias.is_none_or(|a| q == a))
  )
}

fn eval_filter_against_partial(
  tbl: &TableDef,
  pred: &PartialPred,
  expr: &BoundExpr<BoundStmt>,
  alias: Option<&str>,
) -> TriBool {
  match expr {
    Expr::Binary {
      op: BinOp::And,
      lhs,
      rhs,
    } => match eval_filter_against_partial(tbl, pred, lhs, alias) {
      TriBool::Unknown => eval_filter_against_partial(tbl, pred, rhs, alias),
      decided => decided,
    },
    Expr::IsNull {
      expr: inner,
      negated,
    } => match pred {
      PartialPred::NotNull(col) if is_col_ref(inner, col, alias) => {
        if *negated {
          TriBool::True
        } else {
          TriBool::False
        }
      }
      PartialPred::GtZero(col) | PartialPred::EqZero(col)
        if !*negated && is_col_ref(inner, col, alias) =>
      {
        TriBool::False
      }
      _ => TriBool::Unknown,
    },
    Expr::Binary { op, lhs, rhs }
      if matches!(
        op,
        BinOp::Eq | BinOp::Ne | BinOp::Lt | BinOp::Le | BinOp::Gt | BinOp::Ge
      ) =>
    {
      if let PartialPred::NotNull(col) = pred {
        if is_col_ref(lhs, col, alias) || is_col_ref(rhs, col, alias) {
          return TriBool::True;
        }
        return TriBool::Unknown;
      }
      let target_col = match pred {
        PartialPred::GtZero(c) | PartialPred::EqZero(c) => c.as_str(),
        PartialPred::NotNull(_) => unreachable!(),
      };
      let (norm_op, val_expr) = if is_col_ref(lhs, target_col, alias) {
        (*op, rhs.as_ref())
      } else if is_col_ref(rhs, target_col, alias) {
        let flipped = match op {
          BinOp::Lt => BinOp::Gt,
          BinOp::Le => BinOp::Ge,
          BinOp::Gt => BinOp::Lt,
          BinOp::Ge => BinOp::Le,
          BinOp::Eq => BinOp::Eq,
          BinOp::Ne => BinOp::Ne,
          _ => unreachable!(),
        };
        (flipped, lhs.as_ref())
      } else {
        return TriBool::Unknown;
      };
      let Some((v, _)) = as_const_int(val_expr) else {
        return TriBool::Unknown;
      };
      let unsigned = tbl.col(target_col).is_some_and(|c| !c.ty.signed());
      match pred {
        PartialPred::GtZero(_) => match norm_op {
          BinOp::Gt if v >= ConstInt::ZERO => TriBool::True,
          BinOp::Ge if v >= ConstInt::ONE => TriBool::True,
          BinOp::Eq if v >= ConstInt::ONE => TriBool::True,
          BinOp::Ne if unsigned && v == ConstInt::ZERO => TriBool::True,
          BinOp::Le if v <= ConstInt::ZERO => TriBool::False,
          BinOp::Lt if v <= ConstInt::ONE => TriBool::False,
          BinOp::Eq if v <= ConstInt::ZERO => TriBool::False,
          _ => TriBool::Unknown,
        },
        PartialPred::EqZero(_) => match norm_op {
          BinOp::Eq if v == ConstInt::ZERO => TriBool::True,
          BinOp::Gt if v >= ConstInt::ZERO => TriBool::False,
          BinOp::Ge if v >= ConstInt::ONE => TriBool::False,
          BinOp::Lt if v <= ConstInt::ZERO => TriBool::False,
          BinOp::Le if v < ConstInt::ZERO => TriBool::False,
          BinOp::Ne if v == ConstInt::ZERO => TriBool::False,
          BinOp::Eq if v != ConstInt::ZERO => TriBool::False,
          _ => TriBool::Unknown,
        },
        PartialPred::NotNull(_) => unreachable!(),
      }
    }
    _ => TriBool::Unknown,
  }
}

pub(super) fn eval_old_partial_static(
  tbl: &TableDef,
  partial: Option<&PartialPred>,
  scan_idx: Option<&IndexDef>,
  old_filter_li: &[BoundExpr<BoundStmt>],
  alias: Option<&str>,
) -> TriBool {
  let Some(pred) = partial else {
    return TriBool::True;
  };
  if let Some(scan_pred) = scan_idx.and_then(|s| s.partial.as_ref()) {
    if pred == scan_pred {
      return TriBool::True;
    }
    if matches!(
      (pred, scan_pred),
      (PartialPred::GtZero(a), PartialPred::EqZero(b))
        | (PartialPred::EqZero(a), PartialPred::GtZero(b))
        if a == b
    ) {
      return TriBool::False;
    }
  }
  for f in old_filter_li {
    let tri = eval_filter_against_partial(tbl, pred, f, alias);
    if tri != TriBool::Unknown {
      return tri;
    }
  }
  TriBool::Unknown
}

struct SliceSpan {
  offset: isize,
  width: isize,
  local_var: Option<String>,
}

enum KeyFrag {
  ZSlice(SliceSpan),
  Expr(String),
}

fn slice_span(part: MemberSlice, col_var_map: &HashMap<&str, String>, col_name: &str) -> SliceSpan {
  let local_var = (!part.desc && !part.signed)
    .then(|| col_var_map.get(col_name))
    .flatten()
    .filter(|v| v.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'_'))
    .cloned();
  SliceSpan {
    offset: part.offset,
    width: part.width,
    local_var,
  }
}

fn coalesce_frag_li(frag_li: Vec<KeyFrag>, zm_var: &str) -> String {
  let mut merged: Vec<KeyFrag> = Vec::with_capacity(frag_li.len());
  for f in frag_li {
    match (merged.last_mut(), f) {
      (Some(KeyFrag::ZSlice(prev)), KeyFrag::ZSlice(cur))
        if prev.offset + prev.width == cur.offset =>
      {
        prev.width += cur.width;
        prev.local_var = None;
      }
      (_, other) => merged.push(other),
    }
  }
  merged
    .into_iter()
    .map(|f| match f {
      KeyFrag::ZSlice(s) => s
        .local_var
        .unwrap_or_else(|| format!("ssub({zm_var}, {}, {})", s.offset, s.offset + s.width - 1)),
      KeyFrag::Expr(e) => e,
    })
    .collect::<Vec<_>>()
    .join(" .. ")
}

/// Build a ZSet member key for `target_idx`, reusing verbatim or adjacent slices from `scan_idx` (`zm_var`).
pub(super) fn zkey_from_covered(
  tbl: &TableDef,
  target_idx: &IndexDef,
  scan_idx: &IndexDef,
  zm_var: &str,
  col_var_map: &HashMap<&str, String>,
  updated_map: Option<&HashMap<&str, &str>>,
) -> String {
  let mut frag_li = Vec::with_capacity(
    target_idx.key_li.len() + usize::from(target_idx.append_pk) + target_idx.include_li.len(),
  );
  for k in &target_idx.key_li {
    let col = tbl.col(&k.name).expect("validated col");
    let updated_val = updated_map.and_then(|m| m.get(k.name.as_str()).copied());
    if updated_val.is_none()
      && col.not_null
      && let Some(part) = scan_idx.member(tbl, &k.name)
      && part.desc == !k.asc
      && part.signed == col.ty.signed()
    {
      frag_li.push(KeyFrag::ZSlice(slice_span(part, col_var_map, &k.name)));
      continue;
    }
    let val = updated_val
      .map(str::to_owned)
      .unwrap_or_else(|| col_var_map[k.name.as_str()].clone());
    frag_li.push(KeyFrag::Expr(encode_key_part_lua(
      &val,
      col.ty,
      col.not_null,
      k.asc,
      k.nulls_first,
    )));
  }
  if target_idx.append_pk {
    if let Some(part) = scan_idx.member(tbl, &tbl.pk_col)
      && !part.desc
      && !part.signed
    {
      frag_li.push(KeyFrag::ZSlice(slice_span(part, col_var_map, &tbl.pk_col)));
    } else {
      frag_li.push(KeyFrag::Expr(col_var_map[tbl.pk_col.as_str()].clone()));
    }
  }
  for inc in &target_idx.include_li {
    let updated_val = updated_map.and_then(|m| m.get(inc.as_str()).copied());
    if updated_val.is_none()
      && let Some(part) = scan_idx.member(tbl, inc)
      && !part.desc
      && !part.signed
    {
      frag_li.push(KeyFrag::ZSlice(slice_span(part, col_var_map, inc)));
    } else {
      let val = updated_val
        .map(str::to_owned)
        .unwrap_or_else(|| col_var_map[inc.as_str()].clone());
      frag_li.push(KeyFrag::Expr(val));
    }
  }
  coalesce_frag_li(frag_li, zm_var)
}

pub(super) fn ukey_from_lookup(
  tbl: &TableDef,
  idx: &IndexDef,
  col_var_map: &HashMap<&str, String>,
  updated_map: Option<&HashMap<&str, &str>>,
) -> String {
  let n = idx.key_li.len();
  let mut part_li = Vec::with_capacity(n);
  let mut guard_li = Vec::new();
  for (pos, k) in idx.key_li.iter().enumerate() {
    let col = tbl.col(&k.name).expect("col");
    let v = updated_map
      .and_then(|m| m.get(k.name.as_str()).copied())
      .unwrap_or_else(|| col_var_map[k.name.as_str()].as_str());
    if !col.not_null {
      guard_li.push(col_non_null_cond(v, col.ty));
    }
    part_li.push(encode_ukey_part_lua(v, col.ty, col.not_null, pos + 1 == n));
  }
  guard_key(part_li.join(" .. "), guard_li)
}
