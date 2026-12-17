use std::fmt::Write;

use ihash::{HashMap, HashSet, HashSetExt};

use super::{
  EmitCtx,
  expr::{emit_expr, emit_sort_tuple},
  proj::{emit_proj_row, is_guaranteed_non_null},
  table::{RawColSpec, col_hash_slice, emit_raw_col_li, raw_hash_col_expr_li},
  zscan::{
    WindowOp, ZScanSpec, cover_expr_li, emit_idx_eq_prefix, emit_window_call, emit_zset_pk_extract,
    emit_zwindow,
  },
};
use crate::{
  Result,
  kv::{
    plan::{BoundExpr, BoundSelect, BoundStmt, ScanOrder, TableAccess, TableStep},
    schema::{IndexDef, TableDef},
  },
  sql::ast::Expr,
};

struct BatchCtx<'a> {
  sel: &'a BoundSelect,
  first: &'a TableStep,
  first_tbl: &'a TableDef,
  cover: Option<&'a [(String, String)]>,
  member: &'a str,
  alias_col_map: &'a HashMap<String, HashSet<String>>,
  sort_after: bool,
  bounded_cap: Option<u32>,
  single_step_probe: bool,
  indent: &'a str,
}

pub(super) struct BatchSelectSpec<'a> {
  pub sel: &'a BoundSelect,
  pub lim_expr: Option<&'a str>,
  pub off_expr: Option<&'a str>,
  pub bounded_cap: Option<u32>,
  pub alias_col_map: &'a HashMap<String, HashSet<String>>,
  pub sort_after: bool,
  pub indent: &'a str,
}

/// Batch multi-row execution (`ZRANGE` + `hmget_rows` + deduplicated `hmget_map`/`hmget_raw_map`),
/// pushing `LIMIT` safely across N:1 `PkGet` join lookups via a directional cursor.
pub(super) fn try_emit_batch_select(
  out: &mut String,
  ctx: &mut EmitCtx<'_>,
  spec: BatchSelectSpec<'_>,
) -> Result<bool> {
  let BatchSelectSpec {
    sel,
    lim_expr,
    off_expr,
    bounded_cap,
    alias_col_map,
    sort_after,
    indent,
  } = spec;
  if sel.distinct {
    return Ok(false);
  }
  let Some(first) = sel.step_li.first() else {
    return Ok(false);
  };
  if !first.post_filter_li.is_empty() {
    return Ok(false);
  }
  let tail_step_li = &sel.step_li[1..];
  if off_expr.is_some() && !tail_step_li.is_empty() {
    return Ok(false);
  }
  if !tail_step_li.iter().all(|s| {
    s.post_filter_li.is_empty()
      && matches!(
        &s.access,
        TableAccess::PkGet { key_expr }
          if matches!(key_expr, Expr::Col { .. } | Expr::Param(_) | Expr::Int(_))
      )
  }) {
    return Ok(false);
  }

  let single_step_probe =
    lim_expr.is_none() && tail_step_li.is_empty() && !sort_after && bounded_cap.is_some();
  let probe_lim = single_step_probe
    .then(|| bounded_cap.map(|c| (c + 1).to_string()))
    .flatten();
  let scan_lim = lim_expr.or(probe_lim.as_deref());

  let first_tbl = ctx.catalog.table(&first.table).expect("validated table");
  let zm_var = format!("zm_{}", ctx.next_id());
  let mut cover = if let TableAccess::IndexScan { index_idx, .. } = &first.access
    && let Some(col_set) = alias_col_map.get(&first.alias)
  {
    cover_expr_li(first_tbl, &first_tbl.index_li[*index_idx], &zm_var, col_set)
  } else {
    None
  };
  if !sort_after
    && tail_step_li.is_empty()
    && let TableAccess::IndexScan {
      index_idx,
      eq_expr_li,
      range,
      order,
    } = &first.access
    && let Some(col_expr_li) = cover.take()
  {
    let idx_def = &first_tbl.index_li[*index_idx];
    let z_expr = emit_window_call(
      out,
      ctx,
      ZScanSpec {
        tbl: first_tbl,
        idx_def,
        eq_expr_li,
        range: range.as_ref(),
        reverse: *order == ScanOrder::Reverse,
        z_limit: scan_lim,
        indent,
      },
      WindowOp::ScanWithOff(off_expr),
    )?;
    let zli_var = format!("z_{}", ctx.next_id());
    let _ = writeln!(out, "{indent}local {zli_var} = {z_expr}");
    if single_step_probe && let Some(cap) = bounded_cap {
      let _ = writeln!(
        out,
        "{indent}if #{zli_var} > {cap} then error('result exceeds max_limit') end"
      );
    }
    let _ = writeln!(out, "{indent}for i = 1, #{zli_var} do");
    let sub = format!("{indent}  ");
    let _ = writeln!(out, "{sub}local {zm_var} = {zli_var}[i]");
    ctx.push_cover(first, zm_var, col_expr_li);
    let proj_lua = emit_proj_row(out, ctx, &sel.proj_li, &sub)?;
    ctx.pop_alias();
    let _ = writeln!(out, "{sub}{zli_var}[i] = {proj_lua}");
    let _ = writeln!(out, "{indent}end");
    let _ = writeln!(out, "{indent}return {zli_var}");
    return Ok(true);
  }

  let bctx = BatchCtx {
    sel,
    first,
    first_tbl,
    cover: cover.as_deref(),
    member: &zm_var,
    alias_col_map,
    sort_after,
    bounded_cap,
    single_step_probe,
    indent,
  };

  match &first.access {
    TableAccess::PkScan { .. } if lim_expr.is_some() && !tail_step_li.is_empty() => Ok(false),
    TableAccess::PkScan { asc } => {
      let asc_str = if *asc { "true" } else { "false" };
      let scan_call = match (scan_lim, off_expr) {
        (lim, Some(off)) => format!(
          "pk_scan('pk:{}', {asc_str}, {}, {off})",
          first_tbl.name,
          lim.unwrap_or("nil")
        ),
        (Some(lim), None) => format!("pk_scan('pk:{}', {asc_str}, {lim})", first_tbl.name),
        (None, None) => format!("pk_scan('pk:{}', {asc_str})", first_tbl.name),
      };
      emit_batch_pk_slice(out, ctx, &bctx, &scan_call)?;
      Ok(true)
    }
    TableAccess::IndexScan {
      index_idx,
      eq_expr_li,
      range,
      order,
    } => {
      let idx_def = &first_tbl.index_li[*index_idx];
      let spec = ZScanSpec {
        tbl: first_tbl,
        idx_def,
        eq_expr_li,
        range: range.as_ref(),
        reverse: *order == ScanOrder::Reverse,
        z_limit: scan_lim,
        indent,
      };
      if let Some(lv) = lim_expr
        && !tail_step_li.is_empty()
      {
        emit_chunked_batch_join(out, ctx, &bctx, spec, lv)?;
        return Ok(true);
      }
      let z_expr = emit_window_call(out, ctx, spec, WindowOp::ScanWithOff(off_expr))?;
      emit_batch_z_slice(out, ctx, &bctx, idx_def, &z_expr)?;
      Ok(true)
    }
    _ => Ok(false),
  }
}

fn emit_batch_pk_slice(
  out: &mut String,
  ctx: &mut EmitCtx<'_>,
  bctx: &BatchCtx<'_>,
  pk_call_expr: &str,
) -> Result<()> {
  let pks_var = format!("pks_{}", ctx.next_id());
  let _ = writeln!(out, "{}local {pks_var} = {pk_call_expr}", bctx.indent);
  let _ = writeln!(
    out,
    "{}if #{pks_var} == 0 then return {{}} end",
    bctx.indent
  );
  if bctx.single_step_probe
    && let Some(cap) = bctx.bounded_cap
  {
    let _ = writeln!(
      out,
      "{}if #{pks_var} > {cap} then error('result exceeds max_limit') end",
      bctx.indent
    );
  }
  emit_batch_assemble(out, ctx, bctx, &pks_var, None)
}

fn emit_batch_z_slice(
  out: &mut String,
  ctx: &mut EmitCtx<'_>,
  bctx: &BatchCtx<'_>,
  idx_def: &IndexDef,
  z_expr: &str,
) -> Result<()> {
  let z_var = format!("z_{}", ctx.next_id());
  let _ = writeln!(out, "{}local {z_var} = {z_expr}", bctx.indent);
  let _ = writeln!(out, "{}if #{z_var} == 0 then return {{}} end", bctx.indent);
  if bctx.single_step_probe
    && let Some(cap) = bctx.bounded_cap
  {
    let _ = writeln!(
      out,
      "{}if #{z_var} > {cap} then error('result exceeds max_limit') end",
      bctx.indent
    );
  }
  if bctx.cover.is_none() {
    emit_zset_pk_extract(out, bctx.first_tbl, idx_def, &z_var, bctx.indent);
  }
  emit_batch_assemble(out, ctx, bctx, &z_var, None)
}

fn emit_chunked_batch_join(
  out: &mut String,
  ctx: &mut EmitCtx<'_>,
  bctx: &BatchCtx<'_>,
  spec: ZScanSpec<'_>,
  lim_var: &str,
) -> Result<()> {
  let ZScanSpec {
    tbl: first_tbl,
    idx_def,
    eq_expr_li,
    indent,
    ..
  } = spec;
  let pfx_expr = emit_idx_eq_prefix(out, ctx, first_tbl, idx_def, eq_expr_li, indent)?;
  let pfx_var = if eq_expr_li.is_empty() {
    "''".to_owned()
  } else {
    let pv = format!("pfx_{}", ctx.next_id());
    let _ = writeln!(out, "{indent}local {pv} = {pfx_expr}");
    let _ = writeln!(out, "{indent}if {pv} == nil then return {{}} end");
    pv
  };

  let window = emit_zwindow(out, ctx, &spec, &pfx_var)?;
  if !window.guard_li.is_empty() {
    let _ = writeln!(
      out,
      "{indent}if not ({}) then return {{}} end",
      window.guard_li.join(" and ")
    );
  }
  let (start, stop) = if spec.reverse {
    (window.max, window.min)
  } else {
    (window.min, window.max)
  };
  let stop = if stop == "nil" {
    stop
  } else {
    let var = format!("stop_{}", ctx.next_id());
    let _ = writeln!(out, "{indent}local {var} = {stop}");
    var
  };
  let res_var = format!("res_{}", ctx.next_id());
  let cur_var = format!("cur_{}", ctx.next_id());
  let _ = writeln!(out, "{indent}local {res_var} = {{}}");
  let _ = writeln!(out, "{indent}local {cur_var} = {start}");
  let _ = writeln!(out, "{indent}while #{res_var} < {lim_var} do");
  let sub = format!("{indent}  ");
  let need_var = format!("need_{}", ctx.next_id());
  let z_var = format!("z_{}", ctx.next_id());
  let _ = writeln!(out, "{sub}local {need_var} = {lim_var} - #{res_var}");
  let _ = writeln!(
    out,
    "{sub}if {need_var} > CHUNK then {need_var} = CHUNK end"
  );
  let call = if spec.reverse {
    spec.scan(&pfx_var, &stop, &cur_var, Some(&need_var))
  } else {
    spec.scan(&pfx_var, &cur_var, &stop, Some(&need_var))
  };
  let _ = writeln!(out, "{sub}local {z_var} = {call}");
  let _ = writeln!(out, "{sub}if #{z_var} == 0 then break end");
  let last_var = format!("last_{}", ctx.next_id());
  let _ = writeln!(out, "{sub}local {last_var} = {z_var}[#{z_var}]");
  if bctx.cover.is_none() {
    emit_zset_pk_extract(out, first_tbl, idx_def, &z_var, &sub);
  }

  let sub_bctx = BatchCtx {
    indent: &sub,
    ..*bctx
  };
  emit_batch_assemble(out, ctx, &sub_bctx, &z_var, Some((&res_var, lim_var)))?;

  let _ = writeln!(
    out,
    "{sub}if #{z_var} < {need_var} or #{res_var} >= {lim_var} then break end"
  );
  let _ = writeln!(out, "{sub}{cur_var} = '(' .. {last_var}");
  let _ = writeln!(out, "{indent}end");
  let _ = writeln!(out, "{indent}return {res_var}");
  Ok(())
}

enum JoinLookup {
  RowMap {
    map_var: String,
    fk_lua: String,
    ri_var: String,
  },
  RawSliceMap {
    map_var: String,
    fk_lua: String,
    val_var: String,
    col_expr_li: Vec<(String, String)>,
  },
}

impl JoinLookup {
  fn push_join_alias(
    &self,
    out: &mut String,
    ctx: &mut EmitCtx<'_>,
    step: &TableStep,
    ind: &mut String,
  ) {
    match self {
      Self::RowMap {
        map_var,
        fk_lua,
        ri_var,
      } => {
        let _ = writeln!(out, "{ind}local {ri_var} = {map_var}[{fk_lua}]");
        let _ = writeln!(out, "{ind}if {ri_var} then");
        ind.push_str("  ");
        ctx.push_alias(step.alias.clone(), Some(step.table.clone()), ri_var.clone());
      }
      Self::RawSliceMap {
        map_var,
        fk_lua,
        val_var,
        col_expr_li,
      } => {
        let _ = writeln!(out, "{ind}local {val_var} = {map_var}[{fk_lua}]");
        let _ = writeln!(out, "{ind}if {val_var} then");
        ind.push_str("  ");
        ctx.push_cover(step, val_var.clone(), col_expr_li.clone());
      }
    }
  }
}

fn collect_first_raw_join_col_set(
  first_tbl: &TableDef,
  first: &TableStep,
  expr: &BoundExpr<BoundStmt>,
  out: &mut HashSet<String>,
) -> bool {
  match expr {
    Expr::Col { qualifier, name } => {
      let matches_first = match qualifier.as_deref() {
        Some(q) => q == first.alias,
        None => first_tbl.col(name).is_some(),
      };
      if !matches_first {
        return true;
      }
      if name == &first_tbl.pk_col || col_hash_slice(first_tbl, name).is_some() {
        out.insert(name.clone());
        true
      } else {
        false
      }
    }
    Expr::Neg(e)
    | Expr::Not(e)
    | Expr::Cast { expr: e, .. }
    | Expr::IsNull { expr: e, .. }
    | Expr::CountDistinct(e) => collect_first_raw_join_col_set(first_tbl, first, e, out),
    Expr::Binary { lhs, rhs, .. } => {
      collect_first_raw_join_col_set(first_tbl, first, lhs, out)
        && collect_first_raw_join_col_set(first_tbl, first, rhs, out)
    }
    Expr::Call { arg_li, .. } | Expr::Tuple(arg_li) => arg_li
      .iter()
      .all(|a| collect_first_raw_join_col_set(first_tbl, first, a, out)),
    Expr::In { expr: e, list, .. } => {
      collect_first_raw_join_col_set(first_tbl, first, e, out)
        && list
          .iter()
          .all(|a| collect_first_raw_join_col_set(first_tbl, first, a, out))
    }
    Expr::Int(_) | Expr::Str(_) | Expr::Bool(_) | Expr::Null | Expr::Param(_) | Expr::NowEpoch => {
      true
    }
    Expr::Subquery(_) | Expr::Exists(_) => false,
  }
}

fn emit_batch_assemble(
  out: &mut String,
  ctx: &mut EmitCtx<'_>,
  bctx: &BatchCtx<'_>,
  pks_var: &str,
  append_res: Option<(&str, &str)>,
) -> Result<()> {
  let BatchCtx {
    sel,
    first,
    first_tbl,
    cover,
    member,
    alias_col_map,
    sort_after,
    indent,
    ..
  } = *bctx;

  let mut join_fk_col_set = HashSet::new();
  let use_raw_first = cover.is_none()
    && sel.step_li[1..].iter().all(|s| match &s.access {
      TableAccess::PkGet { key_expr } => {
        collect_first_raw_join_col_set(first_tbl, first, key_expr, &mut join_fk_col_set)
      }
      _ => false,
    });

  let (src_var, raw_pk_var) = if cover.is_some() {
    (pks_var.to_owned(), None)
  } else if use_raw_first {
    let raw_pk_li = format!("pks_{}", ctx.next_id());
    let raw_li_v = format!("raws_{}", ctx.next_id());
    let _ = writeln!(
      out,
      "{indent}local {raw_pk_li}, {raw_li_v} = hmget_raw('t:{}', {pks_var})",
      first_tbl.name
    );
    (raw_li_v, Some(raw_pk_li))
  } else {
    let row_li_v = format!("rows_{}", ctx.next_id());
    let _ = writeln!(
      out,
      "{indent}local {row_li_v} = hmget_rows(T_{}, {pks_var})",
      first_tbl.name
    );
    (row_li_v, None)
  };

  let r0_var = if cover.is_some() {
    member.to_owned()
  } else if use_raw_first {
    format!("raw_{}", ctx.next_id())
  } else {
    format!("r_{}_{}", first.alias, ctx.next_id())
  };

  let mut cover_li: Option<Vec<(String, String)>> = cover.map(|s| s.to_vec());
  let mut cached_raw_fk: Option<(String, String)> = None;
  let push_first = |c: &mut EmitCtx<'_>, cov: Option<&[(String, String)]>| {
    if let Some(col_li) = cov {
      c.push_cover(first, r0_var.clone(), col_li.to_vec());
    } else {
      c.push_alias(
        first.alias.clone(),
        Some(first_tbl.name.clone()),
        r0_var.clone(),
      );
    }
  };
  let join_raw_cover = raw_pk_var.as_ref().map(|pk_li_v| {
    raw_hash_col_expr_li(
      first_tbl,
      &format!("{pk_li_v}[i]"),
      &r0_var,
      &join_fk_col_set,
    )
    .expect("validated join fk raw slices")
  });

  // Emit deduplicated `hmget_map` / `hmget_raw_map` batches for each N:1 PkGet join step.
  let mut join_li: Vec<JoinLookup> = Vec::with_capacity(sel.step_li.len().saturating_sub(1));
  for (step_pos, step) in sel.step_li[1..].iter().enumerate() {
    let tbl = ctx.catalog.table(&step.table).expect("validated table");
    let TableAccess::PkGet { key_expr } = &step.access else {
      unreachable!();
    };
    let fk_li_var = format!("fks_{}", ctx.next_id());
    let fn_var = format!("fn_{}", ctx.next_id());
    let map_var = format!("map_{}", ctx.next_id());
    let _ = writeln!(out, "{indent}local {fk_li_var}, {fn_var} = {{}}, 0");
    let _ = writeln!(out, "{indent}for i = 1, #{src_var} do");
    let loop_ind = format!("{indent}  ");
    let _ = writeln!(out, "{loop_ind}local {r0_var} = {src_var}[i]");
    let active_cov = cover_li.as_deref().or(join_raw_cover.as_deref());
    push_first(ctx, active_cov);
    let mut active_depth = 1usize;
    let mut cur_ind = loop_ind.clone();
    for (p_idx, p_step) in sel.step_li[1..].iter().enumerate() {
      if p_idx >= join_li.len() {
        break;
      }
      join_li[p_idx].push_join_alias(out, ctx, p_step, &mut cur_ind);
      active_depth += 1;
    }
    let fk_lua = emit_expr(out, ctx, key_expr, &cur_ind)?;
    let non_null_fk = is_guaranteed_non_null(ctx, key_expr);
    if non_null_fk {
      let _ = writeln!(
        out,
        "{cur_ind}{fn_var} = {fn_var} + 1; {fk_li_var}[{fn_var}] = {fk_lua}"
      );
    } else {
      let fk_v = format!("fk_{}", ctx.next_id());
      let _ = writeln!(
        out,
        "{cur_ind}local {fk_v} = {fk_lua}\n{cur_ind}if {fk_v} ~= nil then {fn_var} = {fn_var} + 1; {fk_li_var}[{fn_var}] = {fk_v} end"
      );
    }
    for _ in 0..active_depth {
      ctx.pop_alias();
    }
    for _ in 1..active_depth {
      cur_ind.truncate(cur_ind.len() - 2);
      let _ = writeln!(out, "{cur_ind}end");
    }
    let _ = writeln!(out, "{indent}end");

    // Reuse `fk_li_var[i]` for the first non-null join key so ZSet slice decoding or hash slice
    // extraction happens once per row instead of in every downstream loop.
    let mut cached_fk = fk_lua;
    if step_pos == 0
      && let Expr::Col { qualifier, name } = key_expr
      && qualifier.as_deref().is_none_or(|q| q == first.alias)
      && first_tbl.col(name).is_some_and(|c| c.not_null)
    {
      if let Some(cov) = cover_li.as_mut()
        && let Some(entry) = cov.iter_mut().find(|(c, _)| c == name)
      {
        cached_fk = format!("{fk_li_var}[i]");
        entry.1 = cached_fk.clone();
      } else if use_raw_first {
        cached_fk = format!("{fk_li_var}[i]");
        cached_raw_fk = Some((name.clone(), cached_fk.clone()));
      }
    }

    let val_var = format!("v_{}_{}", step.alias, ctx.next_id());
    let empty_col_set = HashSet::new();
    let col_set = alias_col_map.get(&step.alias).unwrap_or(&empty_col_set);
    if let Some(col_expr_li) = raw_hash_col_expr_li(tbl, &cached_fk, &val_var, col_set) {
      let _ = writeln!(
        out,
        "{indent}local {map_var} = hmget_raw_map('t:{}', {fk_li_var})",
        tbl.name
      );
      join_li.push(JoinLookup::RawSliceMap {
        map_var,
        fk_lua: cached_fk,
        val_var,
        col_expr_li,
      });
    } else {
      let _ = writeln!(
        out,
        "{indent}local {map_var} = hmget_map(T_{}, {fk_li_var})",
        tbl.name
      );
      let ri_var = format!("r_{}_{}", step.alias, ctx.next_id());
      join_li.push(JoinLookup::RowMap {
        map_var,
        fk_lua: cached_fk,
        ri_var,
      });
    }
  }

  let (res_var, owned_res, lim_guard) = match append_res {
    Some((rv, lv)) => (rv.to_owned(), false, Some(lv)),
    None => {
      let rv = format!("res_{}", ctx.next_id());
      let _ = writeln!(out, "{indent}local {rv} = {{}}");
      (rv, true, None)
    }
  };
  let rn_var = format!("rn_{}", ctx.next_id());
  if owned_res {
    let _ = writeln!(out, "{indent}local {rn_var} = 0");
  } else {
    let _ = writeln!(out, "{indent}local {rn_var} = #{res_var}");
  }

  let _ = writeln!(out, "{indent}for i = 1, #{src_var} do");
  let mut ind = format!("{indent}  ");
  let _ = writeln!(out, "{ind}local {r0_var} = {src_var}[i]");
  if let (None, Some(raw_pk_li)) = (&cover_li, raw_pk_var.as_deref()) {
    for (p_idx, step) in sel.step_li[1..].iter().enumerate() {
      join_li[p_idx].push_join_alias(out, ctx, step, &mut ind);
    }
    let pk_i = format!("{raw_pk_li}[i]");
    let empty_set = HashSet::new();
    let needed = alias_col_map.get(&first.alias).unwrap_or(&empty_set);
    let mut col_expr_li = emit_raw_col_li(
      out,
      RawColSpec {
        tbl: first_tbl,
        raw_var: &r0_var,
        pk_expr: Some(&pk_i),
        needed_col_set: needed,
        skip_col: cached_raw_fk.as_ref().map(|(c, _)| c.as_str()),
        indent: &ind,
      },
      &mut || ctx.next_id(),
    );
    if let Some((cached_col, cached_expr)) = cached_raw_fk {
      col_expr_li.push((cached_col, cached_expr));
    }
    ctx.push_cover(first, r0_var.clone(), col_expr_li);
  } else {
    push_first(ctx, cover_li.as_deref());
    for (p_idx, step) in sel.step_li[1..].iter().enumerate() {
      join_li[p_idx].push_join_alias(out, ctx, step, &mut ind);
    }
  }
  if sort_after {
    let sort_key = emit_sort_tuple(out, ctx, &sel.order_li, &ind)?;
    let row_expr = emit_proj_row(out, ctx, &sel.proj_li, &ind)?;
    let _ = writeln!(
      out,
      "{ind}{rn_var} = {rn_var} + 1; {res_var}[{rn_var}] = {{ k = {sort_key}, v = {row_expr} }}"
    );
  } else {
    let row_expr = emit_proj_row(out, ctx, &sel.proj_li, &ind)?;
    let _ = writeln!(
      out,
      "{ind}{rn_var} = {rn_var} + 1; {res_var}[{rn_var}] = {row_expr}"
    );
  }
  if let Some(lv) = lim_guard {
    let _ = writeln!(out, "{ind}if {rn_var} >= {lv} then break end");
  } else if !bctx.single_step_probe
    && let Some(cap) = bctx.bounded_cap
  {
    let _ = writeln!(
      out,
      "{ind}if {rn_var} > {cap} then error('result exceeds max_limit') end"
    );
  }
  for _ in 0..sel.step_li.len() {
    ctx.pop_alias();
  }
  for _ in 0..join_li.len() {
    ind.truncate(ind.len() - 2);
    let _ = writeln!(out, "{ind}end");
  }
  let _ = writeln!(out, "{indent}end");
  if owned_res {
    if sort_after {
      let _ = writeln!(out, "{indent}return sort_vals({res_var})");
    } else {
      let _ = writeln!(out, "{indent}return {res_var}");
    }
  }
  Ok(())
}
