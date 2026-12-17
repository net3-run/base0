use std::fmt::Write;

use super::{
  EmitCtx,
  expr::{emit_cond_expr, emit_expr},
  proj::{emit_proj_row, format_cell, is_guaranteed_non_null},
  table::encode_key_part_lua,
  zscan::{
    ZScanSpec, ZWindow, cover_expr_li, emit_idx_eq_prefix, emit_zset_pk_extract, emit_zwindow,
    extract_pk_from_zmember, try_zmember_col_expr,
  },
};
use crate::{
  Result,
  kv::{
    plan::{
      BoundStmt, FnPlan, ScanOrder, StreamKeyCol, StreamPlan, TableAccess, TableStep,
      scope::collect_bound_select_used_col,
    },
    schema::{IndexDef, TableDef},
  },
  sql::ast::{Expr, SqlType},
};

/// Emit a `-- @stream` Redis Function implementing stateless keyset pagination with `SCAN_BUDGET`.
pub(super) fn emit_stream_fn(
  out: &mut String,
  ctx: &mut EmitCtx<'_>,
  func: &FnPlan,
  stream: &StreamPlan,
) -> Result<()> {
  let BoundStmt::Select(sel) = &func.body else {
    unreachable!("validated stream SELECT");
  };
  let indent = "  ";
  let n_biz = func.param_li.len();
  let has_cur_arg = format!("args[{}]", n_biz + 1);
  let lim_arg = format!("args[{}]", n_biz + 2);
  let cur_base = n_biz + 3;

  if func.strict && !func.param_li.is_empty() {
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
      "{indent}if {} then return {{ {{}}, NULL }} end",
      cond_li.join(" or ")
    );
  }

  let _ = writeln!(
    out,
    "{indent}local has_cur = sbyte({has_cur_arg}, 1) == 1\n\
     {indent}local lim = be4_dec({lim_arg})\n\
     {indent}if lim == 0 then return {{ {{}}, NULL }} end\n\
     {indent}if lim > {} then error('LIMIT exceeds max_limit') end",
    ctx.max_limit
  );

  if !sel.const_filter_li.is_empty() {
    let mut cond_li = Vec::with_capacity(sel.const_filter_li.len());
    for cf in &sel.const_filter_li {
      cond_li.push(emit_cond_expr(out, ctx, cf, indent)?);
    }
    let _ = writeln!(
      out,
      "{indent}if not ({}) then return {{ {{}}, NULL }} end",
      cond_li.join(" and ")
    );
  }
  if sel.always_empty {
    let _ = writeln!(out, "{indent}return {{ {{}}, NULL }}");
    return Ok(());
  }

  let step0 = &sel.step_li[0];
  let first_tbl = ctx.catalog.table(&step0.table).expect("validated table");
  let StreamWindow {
    zkey: zkey_lit,
    reverse,
    idx_def: idx_meta,
  } = emit_stream_window(out, ctx, first_tbl, step0, stream, cur_base, indent)?;

  let alias_col_map = collect_bound_select_used_col(ctx.catalog, sel);
  let zm_var = format!("zm_{}", ctx.next_id());
  let step0_cover = idx_meta.and_then(|idx_def| {
    alias_col_map
      .get(&step0.alias)
      .and_then(|cs| cover_expr_li(first_tbl, idx_def, &zm_var, cs))
  });

  let res_var = format!("res_{}", ctx.next_id());
  let rn_var = format!("rn_{}", ctx.next_id());
  let last_cur_var = format!("last_cur_{}", ctx.next_id());
  let scanned_var = format!("scanned_{}", ctx.next_id());
  let budget_var = format!("budget_{}", ctx.next_id());
  let batch_var = format!("batch_{}", ctx.next_id());

  let _ = writeln!(
    out,
    "{indent}local {res_var}, {rn_var}, {last_cur_var} = {{}}, 0, NULL\n\
     {indent}local {scanned_var} = 0\n\
     {indent}local {budget_var} = lim * 8\n\
     {indent}if {budget_var} < 4000 then {budget_var} = 4000 end\n\
     {indent}local {batch_var} = lim + 1"
  );
  let _ = writeln!(out, "{indent}while true do");
  let sub = format!("{indent}  ");
  let z_var = format!("z_{}", ctx.next_id());
  if reverse {
    let _ = writeln!(
      out,
      "{sub}local {z_var} = ZRANGE({zkey_lit}, hi, lo, 'BYLEX', 'REV', 'LIMIT', 0, {batch_var})"
    );
  } else {
    let _ = writeln!(
      out,
      "{sub}local {z_var} = ZRANGE({zkey_lit}, lo, hi, 'BYLEX', 'LIMIT', 0, {batch_var})"
    );
  }
  let _ = writeln!(
    out,
    "{sub}local zn = #{z_var}\n\
     {sub}if zn == 0 then break end\n\
     {sub}{scanned_var} = {scanned_var} + zn\n\
     {sub}local last_m = {z_var}[zn]"
  );

  let src_var = if step0_cover.is_some() {
    z_var.clone()
  } else {
    if let Some(idx_def) = idx_meta {
      emit_zset_pk_extract(out, first_tbl, idx_def, &z_var, &sub);
    }
    let rows_var = format!("rows_{}", ctx.next_id());
    let _ = writeln!(
      out,
      "{sub}local {rows_var} = hmget_rows(T_{}, {z_var})",
      first_tbl.name
    );
    rows_var
  };

  let row0_var = if step0_cover.is_some() {
    zm_var.clone()
  } else {
    format!("r0_{}", ctx.next_id())
  };

  let tail_steps = &sel.step_li[1..];
  let join_maps = emit_join_prefetch(
    out,
    ctx,
    JoinPrefetchSpec {
      first_tbl,
      step0,
      step0_cover: &step0_cover,
      tail_steps,
      src_var: &src_var,
      row0_var: &row0_var,
      indent: &sub,
    },
  )?;

  if step0_cover.is_none() {
    for item in &sel.proj_li {
      prefetch_scalar(
        out,
        ctx,
        &item.expr,
        &step0.alias,
        &src_var,
        &row0_var,
        &sub,
      );
    }
  }
  let _ = writeln!(out, "{sub}for i = 1, #{src_var} do");
  let row_ind = format!("{sub}  ");
  let _ = writeln!(out, "{row_ind}local {row0_var} = {src_var}[i]");
  if let Some(cov) = &step0_cover {
    ctx.push_cover(step0, row0_var.clone(), cov.clone());
  } else {
    ctx.push_alias(
      step0.alias.clone(),
      Some(first_tbl.name.clone()),
      row0_var.clone(),
    );
  }

  let ok_var = format!("ok_{}", ctx.next_id());
  let _ = writeln!(out, "{row_ind}local {ok_var} = true");
  for pf in &step0.post_filter_li {
    let cond = emit_cond_expr(out, ctx, pf, &row_ind)?;
    let _ = writeln!(
      out,
      "{row_ind}if {ok_var} and not ({cond}) then {ok_var} = false end"
    );
  }

  for (j_idx, j_step) in tail_steps.iter().enumerate() {
    let j_tbl = ctx.catalog.table(&j_step.table).expect("validated table");
    let j_row = format!("jr_{}_{}", j_idx, ctx.next_id());
    let _ = writeln!(out, "{row_ind}local {j_row}");
    let _ = writeln!(out, "{row_ind}if {ok_var} then");
    let j_ind = format!("{row_ind}  ");
    match &j_step.access {
      TableAccess::PkGet { key_expr } => {
        let fk_lua = emit_expr(out, ctx, key_expr, &j_ind)?;
        let map_v = &join_maps[j_idx].as_deref().expect("pk join map");
        let _ = writeln!(out, "{j_ind}{j_row} = {map_v}[{fk_lua}]");
      }
      TableAccess::UniqueGet {
        index_idx,
        key_expr_li,
      } => {
        let u_idx = &j_tbl.index_li[*index_idx];
        let uk_lua = super::table::emit_ukey_expr(out, ctx, j_tbl, u_idx, key_expr_li, &j_ind)?;
        let pk_v = format!("upk_{}", ctx.next_id());
        let _ = writeln!(
          out,
          "{j_ind}local {pk_v} = uidx_pk('u:{}', {uk_lua})",
          u_idx.name
        );
        if !u_idx.u_include_li.is_empty() {
          let _ = writeln!(out, "{j_ind}if {pk_v} then {pk_v} = ssub({pk_v}, 1, 8) end");
        }
        let _ = writeln!(out, "{j_ind}{j_row} = row_get(T_{}, {pk_v})", j_tbl.name);
      }
      _ => unreachable!("validated 1:1 join"),
    }
    let _ = writeln!(out, "{j_ind}if not {j_row} then {ok_var} = false end");
    ctx.push_alias(
      j_step.alias.clone(),
      Some(j_tbl.name.clone()),
      j_row.clone(),
    );
    for pf in &j_step.post_filter_li {
      let cond = emit_cond_expr(out, ctx, pf, &j_ind)?;
      let _ = writeln!(
        out,
        "{j_ind}if {ok_var} and not ({cond}) then {ok_var} = false end"
      );
    }
    let _ = writeln!(out, "{row_ind}end");
  }

  let _ = writeln!(out, "{row_ind}if {ok_var} then");
  let match_ind = format!("{row_ind}  ");
  let _ = writeln!(
    out,
    "{match_ind}if {rn_var} == lim then return {{ {res_var}, {last_cur_var} }} end"
  );
  let proj_lua = emit_proj_row(out, ctx, &sel.proj_li, &match_ind)?;
  let cur_lua = emit_active_cursor_expr(out, ctx, &stream.key_li, &match_ind)?;
  let _ = writeln!(
    out,
    "{match_ind}{rn_var} = {rn_var} + 1\n\
     {match_ind}{res_var}[{rn_var}] = {proj_lua}\n\
     {match_ind}{last_cur_var} = {cur_lua}"
  );
  let _ = writeln!(out, "{row_ind}end");

  for _ in 0..=tail_steps.len() {
    ctx.pop_alias();
  }
  let _ = writeln!(out, "{sub}end");

  let _ = writeln!(
    out,
    "{sub}if zn < {batch_var} then return {{ {res_var}, NULL }} end"
  );
  if reverse {
    let _ = writeln!(out, "{sub}hi = '(' .. last_m");
  } else {
    let _ = writeln!(out, "{sub}lo = '(' .. last_m");
  }
  let _ = writeln!(out, "{sub}if {scanned_var} >= {budget_var} then");
  let bud_ind = format!("{sub}  ");
  let budget_cur =
    emit_last_member_cursor(out, first_tbl, idx_meta, &stream.key_li, "last_m", &bud_ind);
  let _ = writeln!(out, "{bud_ind}return {{ {res_var}, {budget_cur} }}");
  let _ = writeln!(out, "{sub}end");
  let _ = writeln!(
    out,
    "{sub}{batch_var} = lim * 2\n\
     {sub}if {batch_var} < 64 then {batch_var} = 64 elseif {batch_var} > 512 then {batch_var} = 512 end"
  );
  let _ = writeln!(out, "{indent}end");
  let _ = writeln!(out, "{indent}return {{ {res_var}, NULL }}");
  Ok(())
}

struct StreamWindow<'a> {
  zkey: String,
  reverse: bool,
  idx_def: Option<&'a IndexDef>,
}

fn emit_stream_window<'a>(
  out: &mut String,
  ctx: &mut EmitCtx<'_>,
  tbl: &'a TableDef,
  step0: &TableStep,
  stream: &StreamPlan,
  cur_base: usize,
  indent: &str,
) -> Result<StreamWindow<'a>> {
  match &step0.access {
    TableAccess::PkScan { asc } => {
      let reverse = !asc;
      let zkey = format!("'pk:{}'", tbl.name);
      let _ = writeln!(out, "{indent}local lo, hi = '-', '+'");
      let cur_arg = format!("args[{cur_base}]");
      if reverse {
        let _ = writeln!(out, "{indent}if has_cur then hi = '(' .. {cur_arg} end");
      } else {
        let _ = writeln!(out, "{indent}if has_cur then lo = '(' .. {cur_arg} end");
      }
      Ok(StreamWindow {
        zkey,
        reverse,
        idx_def: None,
      })
    }
    TableAccess::IndexScan {
      index_idx,
      eq_expr_li,
      range,
      order,
    } => {
      let idx_def = &tbl.index_li[*index_idx];
      let reverse = *order == ScanOrder::Reverse;
      let zkey = format!("'i:{}'", idx_def.name);
      let pfx_expr = emit_idx_eq_prefix(out, ctx, tbl, idx_def, eq_expr_li, indent)?;
      let pfx_var = if eq_expr_li.is_empty() {
        "''".to_owned()
      } else {
        let pv = format!("pfx_{}", ctx.next_id());
        let _ = writeln!(out, "{indent}local {pv} = {pfx_expr}");
        let _ = writeln!(
          out,
          "{indent}if {pv} == nil then return {{ {{}}, NULL }} end"
        );
        pv
      };
      let ZWindow { min, max, guard_li } = emit_zwindow(
        out,
        ctx,
        &ZScanSpec {
          tbl,
          idx_def,
          eq_expr_li,
          range: range.as_ref(),
          reverse,
          z_limit: None,
          indent,
        },
        &pfx_var,
      )?;
      if !guard_li.is_empty() {
        let _ = writeln!(
          out,
          "{indent}if not ({}) then return {{ {{}}, NULL }} end",
          guard_li.join(" and ")
        );
      }
      let _ = writeln!(
        out,
        "{indent}local lo, hi = zbound({pfx_var}, {min}, {max})"
      );
      let _ = writeln!(
        out,
        "{indent}if lo == '+' or hi == '-' then return {{ {{}}, NULL }} end"
      );

      let rem_li = &idx_def.key_li[eq_expr_li.len()..];
      let has_trailing = !idx_def.include_li.is_empty()
        || stream.key_li.len() < rem_li.len() + usize::from(idx_def.append_pk);

      let mut part_li = Vec::with_capacity(stream.key_li.len());
      for (pos, k) in stream.key_li.iter().enumerate() {
        let raw_arg = format!("args[{}]", cur_base + pos);
        let (asc, nf) = if pos < rem_li.len() {
          (rem_li[pos].asc, rem_li[pos].nulls_first)
        } else {
          (true, false)
        };
        part_li.push(encode_key_part_lua(&raw_arg, k.ty, true, asc, nf));
      }
      let mut key_lua = part_li.join(" .. ");
      if !eq_expr_li.is_empty() {
        key_lua = format!("{pfx_var} .. {key_lua}");
      }

      let _ = writeln!(out, "{indent}if has_cur then");
      let sub = format!("{indent}  ");
      let _ = writeln!(out, "{sub}local ck = {key_lua}");
      if reverse {
        let _ = writeln!(out, "{sub}local cb = '(' .. ck");
        let _ = writeln!(
          out,
          "{sub}if hi == '+' then hi = cb else\n\
           {sub}  local hp, cp = ssub(hi, 2), ssub(cb, 2)\n\
           {sub}  if cp < hp or (cp == hp and ssub(cb, 1, 1) == '(') then hi = cb end\n\
           {sub}end"
        );
      } else {
        if has_trailing {
          let _ = writeln!(
            out,
            "{sub}local nxt = lex_next(ck)\n\
             {sub}if not nxt then return {{ {{}}, NULL }} end\n\
             {sub}local cb = '[' .. nxt"
          );
        } else {
          let _ = writeln!(out, "{sub}local cb = '(' .. ck");
        }
        let _ = writeln!(
          out,
          "{sub}if lo == '-' then lo = cb else\n\
           {sub}  local lp, cp = ssub(lo, 2), ssub(cb, 2)\n\
           {sub}  if cp > lp or (cp == lp and ssub(cb, 1, 1) == '(') then lo = cb end\n\
           {sub}end"
        );
      }
      let _ = writeln!(out, "{indent}end");

      Ok(StreamWindow {
        zkey,
        reverse,
        idx_def: Some(idx_def),
      })
    }
    _ => unreachable!("validated stream access"),
  }
}

// Fetch a correlated projection such as COALESCE((SELECT name FROM t WHERE id = d.fk), '').
// Only a direct reference to the outer row can be evaluated before the join loop.
fn prefetch_scalar(
  out: &mut String,
  ctx: &mut EmitCtx<'_>,
  expr: &Expr<BoundStmt>,
  alias: &str,
  rows: &str,
  row: &str,
  indent: &str,
) {
  if let Expr::Call { arg_li, .. } = expr {
    for arg in arg_li {
      prefetch_scalar(out, ctx, arg, alias, rows, row, indent);
    }
    return;
  }
  let Expr::Subquery(stmt) = expr else { return };
  let BoundStmt::Select(sel) = stmt.as_ref() else {
    return;
  };
  let [step] = sel.step_li.as_slice() else {
    return;
  };
  let TableAccess::PkGet {
    key_expr: Expr::Col {
      qualifier: Some(parent),
      name,
    },
  } = &step.access
  else {
    return;
  };
  if parent != alias
    || sel.always_empty
    || sel.count_plan.is_some()
    || !sel.const_filter_li.is_empty()
  {
    return;
  }
  let key = format!("{row}.{name}");
  if ctx
    .page_lookup
    .iter()
    .any(|(t, k, _)| *t == step.table && *k == key)
  {
    return;
  }
  let map = format!("lookup_{}", ctx.next_id());
  let _ = writeln!(
    out,
    "{indent}local {map} = hmget_map(T_{}, {rows}, '{name}')",
    step.table
  );
  ctx.page_lookup.push((step.table.clone(), key, map));
}

struct JoinPrefetchSpec<'a> {
  first_tbl: &'a TableDef,
  step0: &'a TableStep,
  step0_cover: &'a Option<Vec<(String, String)>>,
  tail_steps: &'a [TableStep],
  src_var: &'a str,
  row0_var: &'a str,
  indent: &'a str,
}

fn emit_join_prefetch(
  out: &mut String,
  ctx: &mut EmitCtx<'_>,
  spec: JoinPrefetchSpec<'_>,
) -> Result<Vec<Option<String>>> {
  let JoinPrefetchSpec {
    first_tbl,
    step0,
    step0_cover,
    tail_steps,
    src_var,
    row0_var,
    indent,
  } = spec;
  let mut maps = Vec::with_capacity(tail_steps.len());
  let mut active_join_maps: Vec<(usize, String)> = Vec::new();
  for (j_idx, j_step) in tail_steps.iter().enumerate() {
    let j_tbl = ctx.catalog.table(&j_step.table).expect("validated table");
    let TableAccess::PkGet { key_expr } = &j_step.access else {
      maps.push(None);
      continue;
    };
    let fk_li = format!("fks_{}", ctx.next_id());
    let fn_var = format!("fn_{}", ctx.next_id());
    let map_var = format!("jmap_{}", ctx.next_id());
    let _ = writeln!(out, "{indent}local {fk_li}, {fn_var} = {{}}, 0");
    let _ = writeln!(out, "{indent}for i = 1, #{src_var} do");
    let sub = format!("{indent}  ");
    let _ = writeln!(out, "{sub}local {row0_var} = {src_var}[i]");
    if let Some(cov) = step0_cover {
      ctx.push_cover(step0, row0_var.to_owned(), cov.clone());
    } else {
      ctx.push_alias(
        step0.alias.clone(),
        Some(first_tbl.name.clone()),
        row0_var.to_owned(),
      );
    }
    let mut active_depth = 1usize;
    let mut cur_ind = sub.clone();
    for (p_idx, p_map) in &active_join_maps {
      let p_step = &tail_steps[*p_idx];
      let p_tbl = ctx.catalog.table(&p_step.table).expect("validated table");
      let TableAccess::PkGet { key_expr: p_key } = &p_step.access else {
        unreachable!();
      };
      let fk_prev = emit_expr(out, ctx, p_key, &cur_ind)?;
      let jr = format!("pjr_{}", ctx.next_id());
      let _ = writeln!(out, "{cur_ind}local {jr} = {p_map}[{fk_prev}]");
      let _ = writeln!(out, "{cur_ind}if {jr} then");
      cur_ind.push_str("  ");
      ctx.push_alias(p_step.alias.clone(), Some(p_tbl.name.clone()), jr);
      active_depth += 1;
    }
    let fk_lua = emit_expr(out, ctx, key_expr, &cur_ind)?;
    if is_guaranteed_non_null(ctx, key_expr) {
      let _ = writeln!(
        out,
        "{cur_ind}{fn_var} = {fn_var} + 1; {fk_li}[{fn_var}] = {fk_lua}"
      );
    } else {
      let fkv = format!("fkv_{}", ctx.next_id());
      let _ = writeln!(
        out,
        "{cur_ind}local {fkv} = {fk_lua}\n\
         {cur_ind}if {fkv} ~= nil then {fn_var} = {fn_var} + 1; {fk_li}[{fn_var}] = {fkv} end"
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
    let _ = writeln!(
      out,
      "{indent}local {map_var} = hmget_map(T_{}, {fk_li})",
      j_tbl.name
    );
    active_join_maps.push((j_idx, map_var.clone()));
    maps.push(Some(map_var));
  }
  Ok(maps)
}

fn emit_active_cursor_expr(
  out: &mut String,
  ctx: &mut EmitCtx<'_>,
  key_li: &[StreamKeyCol],
  indent: &str,
) -> Result<String> {
  if key_li.len() == 1 {
    let raw = emit_expr(out, ctx, &key_li[0].expr, indent)?;
    return Ok(format_cell(ctx, &key_li[0].expr, raw));
  }
  let mut part_li = Vec::with_capacity(key_li.len());
  for k in key_li {
    let raw = emit_expr(out, ctx, &k.expr, indent)?;
    part_li.push(format_cell(ctx, &k.expr, raw));
  }
  Ok(format!("{{ {} }}", part_li.join(", ")))
}

fn emit_last_member_cursor(
  out: &mut String,
  tbl: &TableDef,
  idx_def: Option<&IndexDef>,
  key_li: &[StreamKeyCol],
  last_m_var: &str,
  indent: &str,
) -> String {
  let Some(idx) = idx_def else {
    return last_m_var.to_owned();
  };
  let mut slice_li = Vec::with_capacity(key_li.len());
  let all_slice = key_li.iter().all(|k| {
    if let Some(ex) = try_zmember_col_expr(tbl, idx, last_m_var, &k.col) {
      let cell = if k.ty == SqlType::Bool {
        format!("bool_out(sql_bool({ex}))")
      } else {
        ex
      };
      slice_li.push(cell);
      true
    } else {
      false
    }
  });
  if all_slice {
    if slice_li.len() == 1 {
      return slice_li.into_iter().next().expect("single");
    }
    return format!("{{ {} }}", slice_li.join(", "));
  }
  let pk = extract_pk_from_zmember(tbl, idx, last_m_var);
  let row_v = format!("br_{}", last_m_var);
  let _ = writeln!(out, "{indent}local {row_v} = row_get(T_{}, {pk})", tbl.name);
  let mut row_part_li = Vec::with_capacity(key_li.len());
  for k in key_li {
    let field = format!("{row_v}.{}", k.col);
    if k.ty == SqlType::Bool {
      row_part_li.push(format!("bool_out(sql_bool({field}))"));
    } else {
      row_part_li.push(field);
    }
  }
  if row_part_li.len() == 1 {
    row_part_li.into_iter().next().expect("single")
  } else {
    format!("{{ {} }}", row_part_li.join(", "))
  }
}
