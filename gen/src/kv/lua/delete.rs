use std::fmt::Write;

use ihash::{HashMap, HashMapExt, HashSet, HashSetExt};

use super::{
  EmitCtx,
  dml::{emit_dml_ret, emit_dml_void_ret, emit_zero_dml_ret},
  expr::emit_cond_expr,
  query::{emit_post_filter, emit_step_loop_default, emit_step_loop_until, partition_post_filter},
  table::{
    TriBool, emit_ukey_expr, eval_old_partial_static, partial_guard_with, table_has_other_index,
    ukey_from_lookup, zkey_from_covered,
  },
  usage::{TableUsage, can_fast_single_step_delete},
  zscan::{
    ZScanSpec, decode_limit, emit_zscan_expr, extract_pk_from_zmember, try_zmember_col_expr,
  },
};
use crate::{
  Result,
  kv::{
    plan::{
      BoundDelete, BoundExpr, BoundStmt, ScanOrder, TableAccess, scope::pred_mentions_any_col,
    },
    schema::{IndexDef, PartialPred, TableDef},
  },
  sql::ast::{Expr, FnRet},
};

struct FastDeleteSpec<'a> {
  tbl: &'a TableDef,
  del: &'a BoundDelete,
  z_limit: Option<&'a str>,
  need_cnt: bool,
  indent: &'a str,
}

fn partial_disjoint(a: Option<&PartialPred>, b: Option<&PartialPred>) -> bool {
  matches!(
    (a, b),
    (Some(PartialPred::GtZero(x)), Some(PartialPred::EqZero(y)))
      | (Some(PartialPred::EqZero(x)), Some(PartialPred::GtZero(y)))
      if x == y
  )
}

fn idx_covered_by_scan(
  tbl: &TableDef,
  usage: &TableUsage,
  branch: &IndexDef,
  peer_pos: usize,
  peer: &IndexDef,
) -> bool {
  if !(peer.unique || usage.needs_zset(peer_pos)) {
    return true;
  }
  if partial_disjoint(peer.partial.as_ref(), branch.partial.as_ref()) {
    return true;
  }
  if peer
    .key_li
    .iter()
    .any(|k| branch.member(tbl, &k.name).is_none())
  {
    return false;
  }
  if let Some(PartialPred::GtZero(c) | PartialPred::EqZero(c) | PartialPred::NotNull(c)) =
    &peer.partial
    && branch.member(tbl, c).is_none()
  {
    return false;
  }
  !(usage.needs_zset(peer_pos)
    && peer
      .include_li
      .iter()
      .any(|c| branch.member(tbl, c).is_none()))
}

fn all_peer_covered(tbl: &TableDef, usage: &TableUsage, branch_idx_li: &[usize]) -> bool {
  if usage.pk_scan || usage.has_mat_cnt() {
    return false;
  }
  branch_idx_li.iter().all(|&bpos| {
    let branch = &tbl.index_li[bpos];
    tbl
      .index_li
      .iter()
      .enumerate()
      .all(|(pos, peer)| pos == bpos || idx_covered_by_scan(tbl, usage, branch, pos, peer))
  })
}

pub(super) fn emit_delete(
  out: &mut String,
  ctx: &mut EmitCtx<'_>,
  del: &BoundDelete,
  indent: &str,
  is_return: bool,
  cte_out: Option<&str>,
) -> Result<()> {
  let guarded_cte_li: Vec<&str> = del
    .cte_ref_li
    .iter()
    .filter(|c| ctx.nil_guarded_cte_set.contains(c.as_str()))
    .map(String::as_str)
    .collect();

  if !guarded_cte_li.is_empty() && cte_out.is_none() && is_return {
    let cond = guarded_cte_li
      .iter()
      .map(|c| format!("not cte_{c}"))
      .collect::<Vec<_>>()
      .join(" or ");
    let _ = writeln!(out, "{indent}if {cond} then");
    emit_zero_dml_ret(out, ctx.ret, &format!("{indent}  "));
    let _ = writeln!(out, "{indent}end");
  }

  let tbl = ctx.catalog.table(&del.table).expect("validated table");
  let (lim_const, lim_expr) = decode_limit(out, ctx, del.limit.as_ref(), indent)?;

  if lim_const == Some(0) {
    if let Some(cv) = cte_out {
      let _ = writeln!(out, "{indent}local {cv} = 0");
    } else if is_return {
      emit_zero_dml_ret(out, ctx.ret, indent);
    }
    return Ok(());
  }

  let dyn_if_lim = (cte_out.is_some() || !is_return)
    .then(|| lim_expr.as_ref().filter(|_| lim_const.is_none()))
    .flatten();
  let need_if_guard =
    (!guarded_cte_li.is_empty() && (cte_out.is_some() || !is_return)) || dyn_if_lim.is_some();
  if need_if_guard && let Some(cv) = cte_out {
    let _ = writeln!(out, "{indent}local {cv} = 0");
  }
  let body_ind = if need_if_guard {
    let mut cond_li: Vec<String> = guarded_cte_li.iter().map(|c| format!("cte_{c}")).collect();
    if let Some(lv) = dyn_if_lim {
      cond_li.push(format!("{lv} > 0"));
    }
    let _ = writeln!(out, "{indent}if {} then", cond_li.join(" and "));
    format!("{indent}  ")
  } else {
    indent.to_owned()
  };

  if let Some(lv) = &lim_expr
    && lim_const.is_none()
    && cte_out.is_none()
    && is_return
  {
    let _ = writeln!(out, "{body_ind}if {lv} <= 0 then");
    emit_zero_dml_ret(out, ctx.ret, &format!("{body_ind}  "));
    let _ = writeln!(out, "{body_ind}end");
  }

  let can_push_zlim = del.step_li.len() == 1
    && del.step_li[0]
      .post_filter_li
      .iter()
      .all(|pf| !pred_mentions_any_col(pf))
    && matches!(
      del.step_li[0].access,
      TableAccess::IndexScan { .. } | TableAccess::PkScan { .. }
    );
  let z_lim = can_push_zlim.then_some(lim_expr.as_deref()).flatten();
  let need_cnt = cte_out.is_some() || (is_return && !matches!(ctx.ret, FnRet::Void));

  if let Some(del_val) = try_fast_delete(
    out,
    ctx,
    FastDeleteSpec {
      tbl,
      del,
      z_limit: z_lim,
      need_cnt,
      indent: &body_ind,
    },
  )? {
    if let Some(cv) = cte_out {
      let assign = if need_if_guard { "" } else { "local " };
      let _ = writeln!(out, "{body_ind}{assign}{cv} = {del_val}");
    } else if is_return {
      if matches!(ctx.ret, FnRet::Void) {
        if !del_val.is_empty() {
          let _ = writeln!(out, "{body_ind}{del_val}");
        }
        emit_dml_void_ret(out, ctx.ret, &body_ind);
      } else {
        let cnt_var = format!("cnt_{}", ctx.next_id());
        let _ = writeln!(out, "{body_ind}local {cnt_var} = {del_val}");
        emit_dml_ret(out, ctx.ret, &cnt_var, &body_ind);
      }
    } else if !del_val.is_empty() {
      let _ = writeln!(out, "{body_ind}{del_val}");
    }
    if need_if_guard {
      let _ = writeln!(out, "{indent}end");
    }
    return Ok(());
  }

  // Evaluate residual expressions on the statement snapshot before deleting any row.
  let del_call = if let [step] = del.step_li.as_slice()
    && let TableAccess::IndexScan {
      index_idx,
      eq_expr_li,
      range,
      order,
    } = &step.access
  {
    emit_filtered_index_delete(
      out,
      ctx,
      FilteredDeleteSpec {
        tbl,
        del,
        index_idx: *index_idx,
        eq_expr_li,
        range: range.as_ref(),
        order: *order,
        lim_expr: lim_expr.as_deref().filter(|_| lim_const != Some(0)),
        need_cnt,
        indent: &body_ind,
      },
    )?
  } else {
    emit_general_delete(
      out,
      ctx,
      GeneralDeleteSpec {
        tbl,
        del,
        z_lim,
        lim_expr: lim_expr.as_deref(),
        can_push_zlim,
        indent: &body_ind,
      },
    )?
  };

  if let Some(cv) = cte_out {
    let assign = if need_if_guard { "" } else { "local " };
    let _ = writeln!(out, "{body_ind}{assign}{cv} = {del_call}");
  } else if need_cnt {
    emit_dml_ret(out, ctx.ret, &del_call, &body_ind);
  } else {
    if !del_call.is_empty() {
      let _ = writeln!(out, "{body_ind}{del_call}");
    }
    if is_return {
      emit_dml_void_ret(out, ctx.ret, &body_ind);
    }
  }
  if need_if_guard {
    let _ = writeln!(out, "{indent}end");
  }
  Ok(())
}

/// Bind covered columns referenced by `expr_li` into locals to avoid duplicate slice decoding.
fn bind_covered_col_li(
  out: &mut String,
  ctx: &mut EmitCtx<'_>,
  tbl: &TableDef,
  idx_def: &IndexDef,
  zm_var: &str,
  expr_li: &[BoundExpr<BoundStmt>],
  indent: &str,
) -> Vec<(String, String)> {
  let mut used = HashSet::new();
  for ex in expr_li {
    collect_expr_col(ex, &mut used);
  }
  let mut override_li = Vec::new();
  for col in &tbl.col_li {
    if used.contains(&col.name)
      && let Some(dec) = try_zmember_col_expr(tbl, idx_def, zm_var, &col.name)
    {
      let cv = format!("ic_{}_{}", col.name, ctx.next_id());
      let _ = writeln!(out, "{indent}local {cv} = {dec}");
      override_li.push((col.name.clone(), cv));
    }
  }
  override_li
}

fn collect_expr_col(expr: &BoundExpr<BoundStmt>, out: &mut HashSet<String>) {
  match expr {
    Expr::Col { name, .. } => {
      out.insert(name.clone());
    }
    Expr::Neg(e)
    | Expr::Not(e)
    | Expr::Cast { expr: e, .. }
    | Expr::IsNull { expr: e, .. }
    | Expr::CountDistinct(e) => {
      collect_expr_col(e, out);
    }
    Expr::In { expr, list, .. } => {
      collect_expr_col(expr, out);
      for item in list {
        collect_expr_col(item, out);
      }
    }
    Expr::Call { arg_li, .. } | Expr::Tuple(arg_li) => {
      for a in arg_li {
        collect_expr_col(a, out);
      }
    }
    Expr::Binary { lhs, rhs, .. } => {
      collect_expr_col(lhs, out);
      collect_expr_col(rhs, out);
    }
    _ => {}
  }
}

struct FilteredDeleteSpec<'a> {
  tbl: &'a TableDef,
  del: &'a BoundDelete,
  index_idx: usize,
  eq_expr_li: &'a [BoundExpr<BoundStmt>],
  range: Option<&'a super::super::plan::IndexRange>,
  order: ScanOrder,
  lim_expr: Option<&'a str>,
  need_cnt: bool,
  indent: &'a str,
}

struct GeneralDeleteSpec<'a> {
  tbl: &'a TableDef,
  del: &'a BoundDelete,
  z_lim: Option<&'a str>,
  lim_expr: Option<&'a str>,
  can_push_zlim: bool,
  indent: &'a str,
}

fn emit_filtered_index_delete(
  out: &mut String,
  ctx: &mut EmitCtx<'_>,
  spec: FilteredDeleteSpec<'_>,
) -> Result<String> {
  let FilteredDeleteSpec {
    tbl,
    del,
    index_idx,
    eq_expr_li,
    range,
    order,
    lim_expr,
    need_cnt,
    indent,
  } = spec;
  let idx_def = &tbl.index_li[index_idx];
  let step = &del.step_li[0];
  let (idx_filter_li, row_filter_li) = partition_post_filter(tbl, idx_def, &step.post_filter_li);
  let del_var = need_cnt.then(|| format!("del_{}", ctx.next_id()));
  if let Some(dv) = &del_var {
    let _ = writeln!(out, "{indent}local {dv} = 0");
  }
  let scan = emit_zscan_expr(
    out,
    ctx,
    ZScanSpec {
      tbl,
      idx_def,
      eq_expr_li,
      range,
      reverse: order == ScanOrder::Reverse,
      z_limit: None,
      indent,
    },
  )?;
  let z = format!("z_{}", ctx.next_id());
  let _ = writeln!(out, "{indent}local {z} = {scan}");
  let _ = writeln!(out, "{indent}if #{z} > 0 then");
  let inner = format!("{indent}  ");
  let pk_li = format!("pk_{}", ctx.next_id());
  let z_keep = format!("zk_{}", ctx.next_id());
  let _ = writeln!(out, "{inner}local {pk_li}, {z_keep}, nk = {{}}, {{}}, 0");
  let zm = format!("zm_{}", ctx.next_id());
  let _ = writeln!(out, "{inner}for i = 1, #{z} do");
  let loop_i = format!("{inner}  ");
  let _ = writeln!(out, "{loop_i}local {zm} = {z}[i]");
  let pk_expr = extract_pk_from_zmember(tbl, idx_def, &zm);
  let override_li = bind_covered_col_li(out, ctx, tbl, idx_def, &zm, &idx_filter_li, &loop_i);
  ctx.push_cover(step, zm.clone(), override_li);
  emit_post_filter(out, ctx, &idx_filter_li, &loop_i, |f_out, _, f_ind| {
    let _ = writeln!(
      f_out,
      "{f_ind}nk = nk + 1; {pk_li}[nk] = {pk_expr}; {z_keep}[nk] = {zm}"
    );
    if row_filter_li.is_empty()
      && let Some(lv) = lim_expr
    {
      let _ = writeln!(f_out, "{f_ind}if nk >= {lv} then break end");
    }
    Ok(())
  })?;
  ctx.pop_alias();
  let _ = writeln!(out, "{inner}end");
  let _ = writeln!(out, "{inner}if nk > 0 then");
  let del_ind = format!("{inner}  ");
  let rows_v = format!("rows_{}", ctx.next_id());
  let _ = writeln!(
    out,
    "{del_ind}local {rows_v} = hmget_rows(T_{}, {pk_li})",
    tbl.name
  );
  if row_filter_li.is_empty() {
    let _ = writeln!(out, "{del_ind}ZREM_M('i:{}', {z_keep})", idx_def.name);
    let call = format!(
      "zdel_batch(T_{}, {pk_li}, {rows_v}, 'i:{}')",
      tbl.name, idx_def.name
    );
    if let Some(dv) = &del_var {
      let _ = writeln!(out, "{del_ind}{dv} = {call}");
    } else {
      let _ = writeln!(out, "{del_ind}{call}");
    }
  } else {
    let keys_v = format!("keys_{}", ctx.next_id());
    let frows_v = format!("frows_{}", ctx.next_id());
    let fzm_v = format!("fzm_{}", ctx.next_id());
    let kv = format!("ki_{}", ctx.next_id());
    let r_v = format!("r_{}", ctx.next_id());
    let _ = writeln!(
      out,
      "{del_ind}local {keys_v}, {frows_v}, {fzm_v}, nf, {kv} = {{}}, {{}}, {{}}, 0, 1"
    );
    let _ = writeln!(out, "{del_ind}for i = 1, #{rows_v} do");
    let r_ind = format!("{del_ind}  ");
    let _ = writeln!(out, "{r_ind}local {r_v} = {rows_v}[i]");
    let _ = writeln!(
      out,
      "{r_ind}while {pk_li}[{kv}] ~= {r_v}.{} do {kv} = {kv} + 1 end",
      tbl.pk_col
    );
    let _ = writeln!(out, "{r_ind}local {zm} = {z_keep}[{kv}]; {kv} = {kv} + 1");
    ctx.push_alias(del.alias.clone(), Some(tbl.name.clone()), r_v.clone());
    emit_post_filter(out, ctx, &row_filter_li, &r_ind, |f_out, _, f_ind| {
      let _ = writeln!(
        f_out,
        "{f_ind}nf = nf + 1; {keys_v}[nf] = {r_v}.{}; {frows_v}[nf] = {r_v}; {fzm_v}[nf] = {zm}",
        tbl.pk_col
      );
      if let Some(lv) = lim_expr {
        let _ = writeln!(f_out, "{f_ind}if nf >= {lv} then break end");
      }
      Ok(())
    })?;
    ctx.pop_alias();
    let _ = writeln!(out, "{del_ind}end");
    let _ = writeln!(out, "{del_ind}if nf > 0 then");
    let _ = writeln!(out, "{del_ind}  ZREM_M('i:{}', {fzm_v})", idx_def.name);
    let call = format!(
      "zdel_batch(T_{}, {keys_v}, {frows_v}, 'i:{}')",
      tbl.name, idx_def.name
    );
    if let Some(dv) = &del_var {
      let _ = writeln!(out, "{del_ind}  {dv} = {call}");
    } else {
      let _ = writeln!(out, "{del_ind}  {call}");
    }
    let _ = writeln!(out, "{del_ind}end");
  }
  let _ = writeln!(out, "{inner}end");
  let _ = writeln!(out, "{indent}end");
  Ok(del_var.unwrap_or_default())
}

fn emit_general_delete(
  out: &mut String,
  ctx: &mut EmitCtx<'_>,
  spec: GeneralDeleteSpec<'_>,
) -> Result<String> {
  let GeneralDeleteSpec {
    tbl,
    del,
    z_lim,
    lim_expr,
    can_push_zlim,
    indent,
  } = spec;
  let id = ctx.next_id();
  let key_li = format!("keys_{id}");
  let row_li = format!("rows_{id}");
  let nk = format!("nk_{id}");
  let _ = writeln!(
    out,
    "{indent}local {key_li}, {row_li}, {nk} = {{}}, {{}}, 0"
  );
  let dedup = del.step_li.len() > 1;
  if dedup {
    let _ = writeln!(out, "{indent}local seen_{id} = {{}}");
  }

  let stop_var = (!can_push_zlim && lim_expr.is_some()).then(|| format!("stop_{id}"));
  if let Some(st) = &stop_var {
    let _ = writeln!(out, "{indent}local {st} = false");
  }
  let mut leaf = |o: &mut String, c: &mut EmitCtx<'_>, ind: &str| {
    let row = &c
      .resolve_alias_bind(Some(&del.alias))
      .expect("target alias")
      .lua_var;
    let pk = format!("{row}.{}", tbl.pk_col);
    let nested;
    let body = if dedup {
      let _ = writeln!(
        o,
        "{ind}if not seen_{id}[{pk}] then\n{ind}  seen_{id}[{pk}] = true"
      );
      nested = format!("{ind}  ");
      &nested
    } else {
      ind
    };
    let _ = writeln!(
      o,
      "{body}{nk} = {nk} + 1; {key_li}[{nk}] = {pk}; {row_li}[{nk}] = {row}"
    );
    if let Some(st) = stop_var.as_deref()
      && let Some(lv) = lim_expr
    {
      let _ = writeln!(o, "{body}if {nk} >= {lv} then {st} = true end");
    }
    if dedup {
      let _ = writeln!(o, "{ind}end");
    }
    Ok(())
  };
  if let Some(st) = stop_var.as_deref() {
    emit_step_loop_until(out, ctx, &del.step_li, 0, st, indent, &mut leaf)?;
  } else {
    emit_step_loop_default(out, ctx, &del.step_li, 0, z_lim, indent, &mut leaf)?;
  }
  Ok(format!("zdel_batch(T_{}, {key_li}, {row_li})", tbl.name))
}

fn emit_covered_fast_delete(
  out: &mut String,
  ctx: &mut EmitCtx<'_>,
  tbl: &TableDef,
  usage: &TableUsage,
  branch_li: &[(usize, String)],
  need_cnt: bool,
  indent: &str,
) -> String {
  let gid = ctx.next_id();
  let pk_li = format!("pk_{gid}");
  let np_v = format!("np_{gid}");
  let del_var = need_cnt.then(|| format!("del_{gid}"));
  if let Some(dv) = &del_var {
    let _ = writeln!(out, "{indent}local {dv} = 0");
  }
  let _ = writeln!(out, "{indent}local {pk_li}, {np_v} = {{}}, 0");

  let branch_set: HashSet<usize> = branch_li.iter().map(|(pos, _)| *pos).collect();
  struct PeerDelSlot {
    pos: usize,
    unique: bool,
    name: String,
    arr_var: String,
    cnt_var: String,
  }
  let mut peer_li = Vec::new();
  for (pos, idx) in tbl.index_li.iter().enumerate() {
    let all_disjoint = branch_li.iter().all(|(bpos, _)| {
      partial_disjoint(idx.partial.as_ref(), tbl.index_li[*bpos].partial.as_ref())
    });
    if all_disjoint {
      continue;
    }
    if idx.unique {
      peer_li.push(PeerDelSlot {
        pos,
        unique: true,
        name: idx.name.clone(),
        arr_var: format!("ud_{pos}_{gid}"),
        cnt_var: format!("nud_{pos}_{gid}"),
      });
    }
    if !branch_set.contains(&pos) && usage.needs_zset(pos) {
      peer_li.push(PeerDelSlot {
        pos,
        unique: false,
        name: idx.name.clone(),
        arr_var: format!("zr_{pos}_{gid}"),
        cnt_var: format!("nzr_{pos}_{gid}"),
      });
    }
  }
  for ps in &peer_li {
    let _ = writeln!(
      out,
      "{indent}local {}, {} = {{}}, 0",
      ps.arr_var, ps.cnt_var
    );
  }

  for (bpos, z_expr) in branch_li {
    let branch = &tbl.index_li[*bpos];
    let z_v = format!("z_{bpos}_{gid}");
    let _ = writeln!(out, "{indent}local {z_v} = {z_expr}");
    let _ = writeln!(out, "{indent}if #{z_v} > 0 then");
    let bi = format!("{indent}  ");
    let _ = writeln!(out, "{bi}ZREM_M('i:{}', {z_v})", branch.name);

    let mut needed = HashSet::new();
    needed.insert(tbl.pk_col.clone());
    for ps in &peer_li {
      let peer = &tbl.index_li[ps.pos];
      let tri = eval_old_partial_static(tbl, peer.partial.as_ref(), Some(branch), &[], None);
      if tri == TriBool::False {
        continue;
      }
      if tri == TriBool::Unknown
        && let Some(PartialPred::GtZero(c) | PartialPred::EqZero(c) | PartialPred::NotNull(c)) =
          &peer.partial
      {
        needed.insert(c.clone());
      }
      for k in &peer.key_li {
        let c = tbl.col(&k.name).expect("col");
        let p = branch.member(tbl, &k.name).expect("covered");
        if ps.unique || !(c.not_null && p.desc == !k.asc && p.signed == c.ty.signed()) {
          needed.insert(k.name.clone());
        }
      }
      if !ps.unique {
        for inc in &peer.include_li {
          let p = branch.member(tbl, inc).expect("covered");
          if p.desc || p.signed {
            needed.insert(inc.clone());
          }
        }
      }
    }

    let zm_v = format!("zm_{bpos}_{gid}");
    let _ = writeln!(out, "{bi}for i = 1, #{z_v} do");
    let li = format!("{bi}  ");
    let _ = writeln!(out, "{li}local {zm_v} = {z_v}[i]");
    let mut col_var_map: HashMap<&str, String> = HashMap::new();
    for c in &tbl.col_li {
      if needed.contains(&c.name) {
        let dec = try_zmember_col_expr(tbl, branch, &zm_v, &c.name).expect("covered");
        let lv = format!("c_{}_{bpos}_{gid}", c.name);
        let _ = writeln!(out, "{li}local {lv} = {dec}");
        col_var_map.insert(c.name.as_str(), lv);
      }
    }
    let pk_var = &col_var_map[tbl.pk_col.as_str()];
    let _ = writeln!(out, "{li}{np_v} = {np_v} + 1; {pk_li}[{np_v}] = {pk_var}");

    for ps in &peer_li {
      let peer = &tbl.index_li[ps.pos];
      let tri = eval_old_partial_static(tbl, peer.partial.as_ref(), Some(branch), &[], None);
      if tri == TriBool::False {
        continue;
      }
      let raw_key = if ps.unique {
        ukey_from_lookup(tbl, peer, &col_var_map, None)
      } else {
        zkey_from_covered(tbl, peer, branch, &zm_v, &col_var_map, None)
      };
      let guard = (tri == TriBool::Unknown)
        .then(|| partial_guard_with(tbl, peer.partial.as_ref(), |c| col_var_map[c].clone()))
        .flatten();
      let nullable = ps.unique && super::table::idx_has_nullable_col(tbl, peer);
      let av = &ps.arr_var;
      let cv = &ps.cnt_var;
      match (guard, nullable) {
        (Some(g), true) => {
          let kv = format!("dk_{}_{bpos}_{gid}", ps.pos);
          let _ = writeln!(
            out,
            "{li}if {g} then local {kv} = {raw_key}; if {kv} ~= nil then {cv} = {cv} + 1; {av}[{cv}] = {kv} end end"
          );
        }
        (Some(g), false) => {
          let _ = writeln!(
            out,
            "{li}if {g} then {cv} = {cv} + 1; {av}[{cv}] = {raw_key} end"
          );
        }
        (None, true) => {
          let kv = format!("dk_{}_{bpos}_{gid}", ps.pos);
          let _ = writeln!(
            out,
            "{li}local {kv} = {raw_key}; if {kv} ~= nil then {cv} = {cv} + 1; {av}[{cv}] = {kv} end"
          );
        }
        (None, false) => {
          let _ = writeln!(out, "{li}{cv} = {cv} + 1; {av}[{cv}] = {raw_key}");
        }
      }
    }
    let _ = writeln!(out, "{bi}end");
    let _ = writeln!(out, "{indent}end");
  }

  for ps in &peer_li {
    if ps.unique {
      let _ = writeln!(
        out,
        "{indent}if {} > 0 then HDEL_M('u:{}', {}) end",
        ps.cnt_var, ps.name, ps.arr_var
      );
    } else {
      let _ = writeln!(
        out,
        "{indent}if {} > 0 then ZREM_M('i:{}', {}) end",
        ps.cnt_var, ps.name, ps.arr_var
      );
    }
  }
  if let Some(dv) = &del_var {
    let _ = writeln!(
      out,
      "{indent}if {np_v} > 0 then {dv} = HDEL_M('t:{}', {pk_li}) end",
      tbl.name
    );
    dv.clone()
  } else {
    let _ = writeln!(
      out,
      "{indent}if {np_v} > 0 then HDEL_M('t:{}', {pk_li}) end",
      tbl.name
    );
    String::new()
  }
}

fn try_fast_delete(
  out: &mut String,
  ctx: &mut EmitCtx<'_>,
  spec: FastDeleteSpec<'_>,
) -> Result<Option<String>> {
  let FastDeleteSpec {
    tbl,
    del,
    z_limit,
    need_cnt,
    indent,
  } = spec;
  if !can_fast_single_step_delete(del) {
    return Ok(None);
  }
  let guard_li = &del.step_li[0].post_filter_li;
  let mut cond_li = Vec::with_capacity(guard_li.len());
  for pf in guard_li {
    cond_li.push(emit_cond_expr(out, ctx, pf, indent)?);
  }
  let has_guard = !cond_li.is_empty();
  let mut prep = String::new();
  let usage = ctx.usage.table_usage(&tbl.name);
  let mut emitted_into_prep = false;
  let call_expr = {
    let (target_out, body_ind): (&mut String, String) = if has_guard {
      (&mut prep, format!("{indent}  "))
    } else {
      (out, indent.to_owned())
    };

    match &del.step_li[0].access {
      TableAccess::PkGet { key_expr } => {
        let k_lua = super::expr::emit_expr(target_out, ctx, key_expr, &body_ind)?;
        format!("row_del(T_{}, {k_lua})", tbl.name)
      }
      TableAccess::UniqueGet {
        index_idx,
        key_expr_li,
      } => {
        let idx_def = &tbl.index_li[*index_idx];
        let ukey_expr = emit_ukey_expr(target_out, ctx, tbl, idx_def, key_expr_li, &body_ind)?;
        let inc_arg = if idx_def.u_include_li.is_empty() {
          ""
        } else {
          ", true"
        };
        format!(
          "uidx_del(T_{}, 'u:{}', {ukey_expr}{inc_arg})",
          tbl.name, idx_def.name
        )
      }
      TableAccess::IndexScan {
        index_idx,
        eq_expr_li,
        range,
        order,
      } => {
        let idx_def = &tbl.index_li[*index_idx];
        let z_expr = emit_zscan_expr(
          target_out,
          ctx,
          ZScanSpec {
            tbl,
            idx_def,
            eq_expr_li,
            range: range.as_ref(),
            reverse: *order == ScanOrder::Reverse,
            z_limit,
            indent: &body_ind,
          },
        )?;
        if all_peer_covered(tbl, usage, &[*index_idx])
          && (idx_def.unique || table_has_other_index(tbl, usage, *index_idx))
        {
          emitted_into_prep = has_guard;
          emit_covered_fast_delete(
            target_out,
            ctx,
            tbl,
            usage,
            &[(*index_idx, z_expr)],
            need_cnt,
            &body_ind,
          )
        } else {
          let gid = ctx.next_id();
          let z_v = format!("z_{gid}");
          let pk_v = format!("pk_{gid}");
          let _ = writeln!(target_out, "{body_ind}local {z_v} = {z_expr}");
          emitted_into_prep = has_guard;
          let del_v = need_cnt.then(|| format!("del_{gid}"));
          if let Some(dv) = &del_v {
            let _ = writeln!(target_out, "{body_ind}local {dv} = 0");
          }
          let _ = writeln!(target_out, "{body_ind}if #{z_v} > 0 then");
          let bi = format!("{body_ind}  ");
          let _ = writeln!(target_out, "{bi}local {pk_v} = {{}}");
          let pk_ex = extract_pk_from_zmember(tbl, idx_def, &format!("{z_v}[i]"));
          let _ = writeln!(
            target_out,
            "{bi}for i = 1, #{z_v} do {pk_v}[i] = {pk_ex} end"
          );
          let _ = writeln!(target_out, "{bi}ZREM_M('i:{}', {z_v})", idx_def.name);
          let call = if !idx_def.unique && !table_has_other_index(tbl, usage, *index_idx) {
            format!("HDEL_M('t:{}', {pk_v})", tbl.name)
          } else {
            format!(
              "zdel_batch(T_{}, {pk_v}, nil, 'i:{}')",
              tbl.name, idx_def.name
            )
          };
          if let Some(dv) = &del_v {
            let _ = writeln!(target_out, "{bi}{dv} = {call}");
          } else {
            let _ = writeln!(target_out, "{bi}{call}");
          }
          let _ = writeln!(target_out, "{body_ind}end");
          del_v.unwrap_or_default()
        }
      }
      TableAccess::PartitionUnion {
        index_idx_li,
        eq_expr_li,
      } => {
        let mut branch_expr_li = Vec::with_capacity(index_idx_li.len());
        for &idx_pos in index_idx_li {
          let idx_def = &tbl.index_li[idx_pos];
          let z_expr = emit_zscan_expr(
            target_out,
            ctx,
            ZScanSpec {
              tbl,
              idx_def,
              eq_expr_li,
              range: None,
              reverse: false,
              z_limit: None,
              indent: &body_ind,
            },
          )?;
          branch_expr_li.push((idx_pos, z_expr));
        }
        if all_peer_covered(tbl, usage, index_idx_li) {
          emitted_into_prep = has_guard;
          emit_covered_fast_delete(
            target_out,
            ctx,
            tbl,
            usage,
            &branch_expr_li,
            need_cnt,
            &body_ind,
          )
        } else {
          let pk_v = format!("pk_{}", ctx.next_id());
          let _ = writeln!(target_out, "{body_ind}local {pk_v}, np = {{}}, 0");
          for (idx_pos, z_expr) in branch_expr_li {
            let idx_def = &tbl.index_li[idx_pos];
            let zv = format!("z_{idx_pos}_{}", ctx.next_id());
            let _ = writeln!(target_out, "{body_ind}local {zv} = {z_expr}");
            let pk_ex = extract_pk_from_zmember(tbl, idx_def, &format!("{zv}[i]"));
            let _ = writeln!(
              target_out,
              "{body_ind}for i = 1, #{zv} do np = np + 1; {pk_v}[np] = {pk_ex} end"
            );
          }
          format!("zdel_batch(T_{}, {pk_v})", tbl.name)
        }
      }
      _ => return Ok(None),
    }
  };

  if !has_guard {
    return Ok(Some(call_expr));
  }
  let cond_expr = cond_li.join(" and ");
  if !need_cnt {
    let _ = writeln!(out, "{indent}if {cond_expr} then");
    out.push_str(&prep);
    if !emitted_into_prep && !call_expr.is_empty() {
      let _ = writeln!(out, "{indent}  {call_expr}");
    }
    let _ = writeln!(out, "{indent}end");
    return Ok(Some(String::new()));
  }
  let del_var = format!("del_{}", ctx.next_id());
  let _ = writeln!(out, "{indent}local {del_var} = 0");
  let _ = writeln!(out, "{indent}if {cond_expr} then");
  out.push_str(&prep);
  let _ = writeln!(out, "{indent}  {del_var} = {call_expr}");
  let _ = writeln!(out, "{indent}end");
  Ok(Some(del_var))
}
