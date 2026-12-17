use std::fmt::Write;

use ihash::HashSet;
use itoa::Buffer as ItoaBuf;

use super::{
  EmitCtx,
  expr::{emit_expr, emit_expr_for_type, emit_int_typed, infer_expr_type},
  proj::is_guaranteed_non_null,
  table::{emit_key_arg, encode_key_part_lua, guard_key},
};
use crate::{
  Error, Result,
  kv::{
    plan::{BoundExpr, BoundStmt, IndexRange, ScanOrder, TableAccess, TableStep},
    schema::{IndexDef, IndexKey, MemberSlice, TableDef},
  },
  sql::ast::{Expr, SqlType},
};

fn emit_slice_decode(m_var: &str, part: MemberSlice) -> String {
  let start = part.offset;
  let stop = part.offset + part.width - 1;
  match (part.desc, part.signed, part.width) {
    (false, false, _) => format!("ssub({m_var}, {start}, {stop})"),
    (true, false, 1) => format!("inv1_at({m_var}, {start})"),
    (true, false, 4) => format!("inv4_at({m_var}, {start}, {stop})"),
    (true, false, 8) => format!("inv8_at({m_var}, {start}, {stop})"),
    (true, false, 16) => format!("inv16_at({m_var}, {start}, {stop})"),
    (false, true, 8) => format!("sord8_at({m_var}, {start}, {stop})"),
    (false, true, 16) => format!("sord16_at({m_var}, {start}, {stop})"),
    (false, true, _) => format!("signed_ord(ssub({m_var}, {start}, {stop}))"),
    (true, true, 8) => format!("sinv8_at({m_var}, {start}, {stop})"),
    (true, true, 16) => format!("sinv16_at({m_var}, {start}, {stop})"),
    _ => unreachable!(
      "unsupported slice layout: desc={} signed={} width={}",
      part.desc, part.signed, part.width
    ),
  }
}

/// Extract a fixed-width column directly from a ZSet member byte slice without fetching `t:<table>`.
pub(super) fn try_zmember_col_expr(
  tbl: &TableDef,
  idx: &IndexDef,
  m_var: &str,
  col_name: &str,
) -> Option<String> {
  let part = idx.member(tbl, col_name)?;
  Some(emit_slice_decode(m_var, part))
}

/// Extract a fixed-width column directly from a unique Hash `u:<idx>` value without fetching `t:<table>`.
pub(super) fn try_umember_col_expr(
  tbl: &TableDef,
  idx: &IndexDef,
  u_var: &str,
  col_name: &str,
) -> Option<String> {
  let part = idx.u_member(tbl, col_name)?;
  if idx.u_include_li.is_empty() && col_name == tbl.pk_col {
    return Some(u_var.to_owned());
  }
  Some(emit_slice_decode(u_var, part))
}

pub(super) fn cover_expr_li(
  tbl: &TableDef,
  idx: &IndexDef,
  member: &str,
  col_set: &HashSet<String>,
) -> Option<Vec<(String, String)>> {
  if !col_set.iter().all(|name| idx.member(tbl, name).is_some()) {
    return None;
  }
  tbl
    .col_li
    .iter()
    .filter(|c| col_set.contains(&c.name))
    .map(|c| {
      Some((
        c.name.clone(),
        try_zmember_col_expr(tbl, idx, member, &c.name)?,
      ))
    })
    .collect()
}

pub(super) fn u_cover_expr_li(
  tbl: &TableDef,
  idx: &IndexDef,
  u_var: &str,
  col_set: &HashSet<String>,
) -> Option<Vec<(String, String)>> {
  if !col_set.iter().all(|name| idx.u_member(tbl, name).is_some()) {
    return None;
  }
  tbl
    .col_li
    .iter()
    .filter(|c| col_set.contains(&c.name))
    .map(|c| {
      Some((
        c.name.clone(),
        try_umember_col_expr(tbl, idx, u_var, &c.name)?,
      ))
    })
    .collect()
}

pub(super) fn try_emit_zfirst_col(
  out: &mut String,
  ctx: &mut EmitCtx<'_>,
  step: &TableStep,
  proj_expr: &BoundExpr<BoundStmt>,
  extreme: Option<bool>,
  indent: &str,
) -> Result<Option<String>> {
  let TableAccess::IndexScan {
    index_idx,
    eq_expr_li,
    range,
    order,
  } = &step.access
  else {
    return Ok(None);
  };
  let Some(name) = single_step_col_name(step, proj_expr) else {
    return Ok(None);
  };
  let tbl = ctx.catalog.table(&step.table).expect("validated table");
  let Some(col) = tbl.col(name) else {
    return Ok(None);
  };
  let idx_def = &tbl.index_li[*index_idx];
  let mut non_null = None;
  let reverse = if let Some(is_max) = extreme {
    let Some(k) = idx_def.key_li.get(eq_expr_li.len()) else {
      return Ok(None);
    };
    if k.name != name {
      return Ok(None);
    }
    if range.is_none() && !col.not_null {
      non_null = Some(if k.nulls_first { "'\\001'" } else { "'\\000'" });
    }
    k.asc == is_max
  } else {
    *order == ScanOrder::Reverse
  };
  let spec = ZScanSpec {
    tbl,
    idx_def,
    eq_expr_li,
    range: range.as_ref(),
    reverse,
    z_limit: Some("1"),
    indent,
  };
  let call = if let Some(tag) = non_null {
    let prefix = emit_idx_eq_prefix(out, ctx, tbl, idx_def, eq_expr_li, indent)?;
    let var = format!("pfx_{}", ctx.next_id());
    let _ = writeln!(out, "{indent}local {var} = {prefix}");
    spec.scan(
      &format!("({var} and {var} .. {tag})"),
      "nil",
      "nil",
      Some("1"),
    )
  } else {
    emit_zscan_expr(out, ctx, spec)?
  };
  let member = format!("zm_{}", ctx.next_id());
  let _ = writeln!(out, "{indent}local {member} = {call}[1]");
  let val = if let Some(slice) = try_zmember_col_expr(tbl, idx_def, &member, name) {
    slice
  } else {
    let pk = extract_pk_from_zmember(tbl, idx_def, &member);
    let row = format!("row_{}", ctx.next_id());
    let _ = writeln!(
      out,
      "{indent}local {row} = {member} and row_get(T_{}, {pk})",
      tbl.name
    );
    return Ok(Some(format!("({row} and {row}.{name})")));
  };
  Ok(Some(format!("({member} and {val})")))
}

pub(super) struct ZScanSpec<'a> {
  pub tbl: &'a TableDef,
  pub idx_def: &'a IndexDef,
  pub eq_expr_li: &'a [BoundExpr<BoundStmt>],
  pub range: Option<&'a IndexRange>,
  pub reverse: bool,
  pub z_limit: Option<&'a str>,
  pub indent: &'a str,
}

impl ZScanSpec<'_> {
  pub fn scan(&self, pfx: &str, min: &str, max: &str, limit: Option<&str>) -> String {
    self.scan_off(pfx, min, max, limit, None)
  }

  pub fn scan_off(
    &self,
    pfx: &str,
    min: &str,
    max: &str,
    limit: Option<&str>,
    offset: Option<&str>,
  ) -> String {
    let key = &self.idx_def.name;
    if self.reverse {
      if let Some(off) = offset {
        format!(
          "zscan('i:{key}', {pfx}, {min}, {max}, {}, true, {off})",
          limit.unwrap_or("nil")
        )
      } else {
        format!(
          "zscan('i:{key}', {pfx}, {min}, {max}, {}, true)",
          limit.unwrap_or("nil")
        )
      }
    } else if let Some(off) = offset {
      format!(
        "zscan('i:{key}', {pfx}, {min}, {max}, {}, false, {off})",
        limit.unwrap_or("nil")
      )
    } else if let Some(lim) = limit {
      format!("zscan('i:{key}', {pfx}, {min}, {max}, {lim})")
    } else if min == "nil" && max == "nil" {
      format!("zscan('i:{key}', {pfx})")
    } else {
      format!("zscan('i:{key}', {pfx}, {min}, {max})")
    }
  }
}

/// Both normal scans and paged joins use the same physical BYLEX interval.
pub(super) struct ZWindow {
  pub min: String,
  pub max: String,
  pub guard_li: Vec<String>,
}

pub(super) fn emit_zscan_expr(
  out: &mut String,
  ctx: &mut EmitCtx<'_>,
  spec: ZScanSpec<'_>,
) -> Result<String> {
  emit_window_call(out, ctx, spec, WindowOp::Scan)
}

pub(super) enum WindowOp<'a> {
  Scan,
  ScanWithOff(Option<&'a str>),
  Count,
}

pub(super) fn emit_window_call(
  out: &mut String,
  ctx: &mut EmitCtx<'_>,
  spec: ZScanSpec<'_>,
  op: WindowOp<'_>,
) -> Result<String> {
  let ZScanSpec {
    tbl,
    idx_def,
    eq_expr_li,
    range,
    z_limit,
    indent,
    ..
  } = spec;
  let call = |pfx: &str, min: &str, max: &str| match op {
    WindowOp::Count => format!("zcount('i:{}', {pfx}, {min}, {max})", idx_def.name),
    WindowOp::Scan => spec.scan(pfx, min, max, z_limit),
    WindowOp::ScanWithOff(off) => spec.scan_off(pfx, min, max, z_limit, off),
  };
  let mut pfx = emit_idx_eq_prefix(out, ctx, tbl, idx_def, eq_expr_li, indent)?;
  if range.is_none() {
    return Ok(call(&pfx, "nil", "nil"));
  }
  if !eq_expr_li.is_empty() {
    let var = format!("pfx_{}", ctx.next_id());
    let _ = writeln!(out, "{indent}local {var} = {pfx}");
    pfx = var;
  }
  let ZWindow {
    min,
    max,
    mut guard_li,
  } = emit_zwindow(out, ctx, &spec, &pfx)?;
  let call = call(&pfx, &min, &max);
  if !eq_expr_li.is_empty() {
    guard_li.push(pfx);
  }
  Ok(if guard_li.is_empty() {
    call
  } else {
    let empty = match op {
      WindowOp::Count => "0",
      WindowOp::Scan | WindowOp::ScanWithOff(_) => "{}",
    };
    format!("({} and {call} or {empty})", guard_li.join(" and "))
  })
}

pub(super) fn emit_idx_eq_prefix(
  out: &mut String,
  ctx: &mut EmitCtx<'_>,
  tbl: &TableDef,
  idx_def: &IndexDef,
  eq_expr_li: &[BoundExpr<BoundStmt>],
  indent: &str,
) -> Result<String> {
  if eq_expr_li.is_empty() {
    return Ok("''".to_owned());
  }
  // A raw single-part key can pass nil straight through to zscan.
  if let [ex] = eq_expr_li
    && let Some(k) = idx_def.key_li.first()
    && k.asc
    && let Some(col) = tbl.col(&k.name)
    && col.not_null
    && col.ty.fixed_size().is_some()
    && !col.ty.signed()
  {
    return emit_expr_for_type(out, ctx, ex, Some(col.ty), indent);
  }
  let mut guard_li = Vec::new();
  let key = emit_key_part_li(
    out,
    ctx,
    tbl,
    &idx_def.key_li,
    eq_expr_li,
    indent,
    &mut guard_li,
  )?;
  Ok(guard_key(key, guard_li))
}

fn emit_key_part_li(
  out: &mut String,
  ctx: &mut EmitCtx<'_>,
  tbl: &TableDef,
  key_li: &[IndexKey],
  expr_li: &[BoundExpr<BoundStmt>],
  indent: &str,
  guard_li: &mut Vec<String>,
) -> Result<String> {
  let mut key = String::new();
  for (k, ex) in key_li.iter().zip(expr_li) {
    let col = tbl.col(&k.name).expect("validated col");
    let arg = emit_key_arg(out, ctx, col, ex, indent, guard_li)?;
    if !key.is_empty() {
      key.push_str(" .. ");
    }
    let val_dir = encode_key_part_lua(&arg, col.ty, true, k.asc, k.nulls_first);
    if col.not_null {
      key.push_str(&val_dir);
    } else {
      let nn_tag = if k.nulls_first { "'\\001'" } else { "'\\000'" };
      let _ = write!(key, "{nn_tag} .. {val_dir}");
    }
  }
  Ok(key)
}

pub(super) fn emit_zwindow(
  out: &mut String,
  ctx: &mut EmitCtx<'_>,
  spec: &ZScanSpec<'_>,
  pfx: &str,
) -> Result<ZWindow> {
  let ZScanSpec {
    tbl,
    idx_def,
    eq_expr_li,
    indent,
    ..
  } = *spec;
  let Some(range) = spec.range else {
    return Ok(ZWindow {
      min: "nil".to_owned(),
      max: "nil".to_owned(),
      guard_li: Vec::new(),
    });
  };
  let rem = &idx_def.key_li[eq_expr_li.len()..];
  let lead = &rem[0];
  let asc = lead.asc;
  let mut guard_li = Vec::new();
  let mut min = "nil".to_owned();
  let mut max = "nil".to_owned();
  let prefix = |body: &str| {
    if eq_expr_li.is_empty() {
      body.to_owned()
    } else {
      format!("{pfx} .. {body}")
    }
  };

  // Cap open nullable range side so SQL NULLs never leak into range scans.
  if !tbl.col(&lead.name).expect("validated col").not_null {
    if lead.nulls_first {
      if (asc && range.lower.is_none()) || (!asc && range.upper.is_none()) {
        min = format!("'[' .. {}", prefix("'\\001'"));
      }
    } else if (asc && range.upper.is_none()) || (!asc && range.lower.is_none()) {
      max = format!("'(' .. {}", prefix("'\\001'"));
    }
  }
  for (upper, bound) in [(false, &range.lower), (true, &range.upper)] {
    let Some(bound) = bound else { continue };
    let body = emit_key_part_li(out, ctx, tbl, rem, &bound.expr_li, indent, &mut guard_li)?;
    let key = prefix(&body);
    let is_max = upper == asc;
    let exact =
      idx_def.include_li.is_empty() && rem.len() == bound.expr_li.len() && !idx_def.append_pk;
    // A non-exact endpoint denotes every member sharing this key, including the PK suffix.
    let endpoint = match (is_max, bound.inclusive, exact) {
      (true, true, false) => format!("lex_le({key})"),
      (false, false, false) => format!("lex_gt({key})"),
      (_, true, _) => format!("'[' .. {key}"),
      (_, false, _) => format!("'(' .. {key}"),
    };
    if is_max {
      max = endpoint;
    } else {
      min = endpoint;
    }
  }
  Ok(ZWindow { min, max, guard_li })
}

pub(super) fn extract_pk_from_zmember(tbl: &TableDef, idx: &IndexDef, m_var: &str) -> String {
  try_zmember_col_expr(tbl, idx, m_var, &tbl.pk_col).expect("member contains primary key")
}

/// Consume the ZRANGE reply in place. Paged callers must save the last member first.
pub(super) fn emit_zset_pk_extract(
  out: &mut String,
  tbl: &TableDef,
  idx_def: &IndexDef,
  z_var: &str,
  indent: &str,
) {
  let _ = writeln!(out, "{indent}for i = 1, #{z_var} do");
  let pk_extract = extract_pk_from_zmember(tbl, idx_def, &format!("{z_var}[i]"));
  let _ = writeln!(out, "{indent}  {z_var}[i] = {pk_extract}");
  let _ = writeln!(out, "{indent}end");
}

pub(super) fn decode_offset(
  out: &mut String,
  ctx: &mut EmitCtx<'_>,
  offset: Option<&BoundExpr<BoundStmt>>,
  indent: &str,
) -> Result<(Option<u64>, Option<String>)> {
  decode_nonneg_bound(out, ctx, offset, "OFFSET", "be8_offset_dec", None, indent)
}

pub(super) fn decode_limit(
  out: &mut String,
  ctx: &mut EmitCtx<'_>,
  limit: Option<&BoundExpr<BoundStmt>>,
  indent: &str,
) -> Result<(Option<u64>, Option<String>)> {
  decode_nonneg_bound(
    out,
    ctx,
    limit,
    "LIMIT",
    "be8_i64_dec",
    Some(ctx.max_limit),
    indent,
  )
}

fn decode_nonneg_bound(
  out: &mut String,
  ctx: &mut EmitCtx<'_>,
  expr: Option<&BoundExpr<BoundStmt>>,
  label: &str,
  dec_fn: &str,
  max_opt: Option<u32>,
  indent: &str,
) -> Result<(Option<u64>, Option<String>)> {
  let Some(ex) = expr else {
    return Ok((None, None));
  };
  let err_msg = "LIMIT exceeds max_limit";
  if let Some(v) = bound_const_u64(ex) {
    if i64::try_from(v).is_err() {
      return Err(Error::plan(
        ctx.file,
        ctx.span,
        format!("{label} exceeds bigint"),
      ));
    }
    let lua_val = match max_opt {
      Some(max_v) => {
        if v > u64::from(max_v) {
          return Err(Error::plan(ctx.file, ctx.span, err_msg));
        }
        v
      }
      None => v.min(1_000_000_000_000),
    };
    if let Expr::Cast { ty, .. } = ex {
      emit_int_typed(ctx, u128::from(v), *ty)?;
    }
    return Ok((Some(v), Some(ItoaBuf::new().format(lua_val).to_owned())));
  }
  let raw = emit_expr(out, ctx, ex, indent)?;
  let nil_default = match max_opt {
    None => "0".to_owned(),
    Some(max_v) => ItoaBuf::new().format(max_v).to_owned(),
  };
  let lv = format!("{}_{}", label.to_ascii_lowercase(), ctx.next_id());
  match infer_expr_type(ctx, ex) {
    Some(SqlType::U32) => {
      if is_guaranteed_non_null(ctx, ex) {
        let _ = writeln!(out, "{indent}local {lv} = be4_dec({raw})");
      } else {
        let _ = writeln!(
          out,
          "{indent}local {lv} = {raw}\n{indent}{lv} = ({lv} ~= nil) and be4_dec({lv}) or {nil_default}"
        );
      }
      if let Some(max_v) = max_opt
        && u64::from(max_v) < u64::from(u32::MAX)
      {
        let _ = writeln!(out, "{indent}if {lv} > {max_v} then error('{err_msg}') end");
      }
    }
    Some(SqlType::U8 | SqlType::Bool) => {
      if is_guaranteed_non_null(ctx, ex) {
        let _ = writeln!(out, "{indent}local {lv} = sbyte({raw}, 1)");
      } else {
        let _ = writeln!(
          out,
          "{indent}local {lv} = {raw}\n{indent}{lv} = ({lv} ~= nil) and sbyte({lv}, 1) or {nil_default}"
        );
      }
      if let Some(max_v) = max_opt
        && max_v < u32::from(u8::MAX)
      {
        let _ = writeln!(out, "{indent}if {lv} > {max_v} then error('{err_msg}') end");
      }
    }
    Some(ty @ (SqlType::U128 | SqlType::I128 | SqlType::U64)) => {
      if let Some(max_v) = max_opt {
        let _ = writeln!(
          out,
          "{indent}local {lv} = {dec_fn}(int_cast({raw}, 8, {}, true), {max_v})",
          ty.signed()
        );
      } else {
        let _ = writeln!(
          out,
          "{indent}local {lv} = {dec_fn}(int_cast({raw}, 8, {}, true))",
          ty.signed()
        );
      }
    }
    _ => {
      if let Some(max_v) = max_opt {
        let _ = writeln!(out, "{indent}local {lv} = {dec_fn}({raw}, {max_v})");
      } else {
        let _ = writeln!(out, "{indent}local {lv} = {dec_fn}({raw})");
      }
    }
  }
  Ok((None, Some(lv)))
}

fn bound_const_u64(expr: &BoundExpr<BoundStmt>) -> Option<u64> {
  match expr {
    Expr::Int(v) => u64::try_from(*v).ok(),
    Expr::Cast { expr, .. } => match expr.as_ref() {
      Expr::Int(v) => u64::try_from(*v).ok(),
      _ => None,
    },
    _ => None,
  }
}

pub(super) fn single_step_col_name<'a>(
  step: &TableStep,
  expr: &'a BoundExpr<BoundStmt>,
) -> Option<&'a str> {
  let Expr::Col { qualifier, name } = expr else {
    return None;
  };
  let matches_alias = qualifier.as_deref().is_none_or(|q| q == step.alias);
  matches_alias.then_some(name.as_str())
}
