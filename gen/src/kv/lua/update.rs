use std::{fmt::Write, iter::once};

use ihash::{HashMap, HashMapExt, HashSet, HashSetExt};

use super::{
  EmitCtx,
  count::{
    CntBatchSlot, CntNewApplySpec, build_cnt_batch_slots, emit_cnt_batch_flush,
    emit_cnt_batch_init, emit_cnt_new_apply, emit_cnt_old_snapshot,
  },
  dml::{emit_dml_ret, emit_dml_void_ret, emit_required, emit_zero_dml_ret, init_cnt_var},
  expr::emit_expr_for_type,
  proj::is_guaranteed_non_null,
  query::{emit_post_filter, emit_step_loop_default, emit_step_loop_until, partition_post_filter},
  table::{
    TriBool, emit_cse, eval_old_partial_static, idx_has_nullable_col, partial_guard_expr,
    partial_guard_with, ukey_from_lookup, unique_val_expr, zkey_expr_with_cse, zkey_from_covered,
  },
  usage::{TableUsage, index_touches_col_set},
  zscan::{ZScanSpec, emit_zscan_expr, try_zmember_col_expr},
};
use crate::{
  Result,
  kv::{
    plan::{BoundExpr, BoundStmt, BoundUpdate, ScanOrder, TableAccess, TableStep},
    schema::{Catalog, IndexDef, PartialPred, StorageSlot, TableDef},
  },
  sql::ast::{Expr, SqlType},
};

#[derive(Clone)]
struct ZBatchSlot {
  pos: usize,
  name: String,
  rem_var: Option<String>,
  nr_var: Option<String>,
  add_var: Option<String>,
  na_var: Option<String>,
  old_tri: TriBool,
  new_tri: TriBool,
}

#[derive(Clone)]
struct UBatchSlot {
  pos: usize,
  name: String,
  key_touched: bool,
  inc_touched: bool,
  ud_var: Option<String>,
  nud_var: Option<String>,
  uh_var: String,
  nuh_var: String,
  old_tri: TriBool,
  new_tri: TriBool,
}

pub(super) struct BatchUpdateSpec {
  put_var: String,
  nt_var: String,
  seen_var: Option<String>,
  z_li: Vec<ZBatchSlot>,
  u_li: Vec<UBatchSlot>,
  cnt_li: Vec<CntBatchSlot>,
}

struct SlotWriteSpec<'a> {
  tbl: &'a TableDef,
  row_var: &'a str,
  old_u_li: &'a [Option<String>],
  new_u_li: &'a [Option<String>],
  old_z_li: &'a [Option<String>],
  new_z_li: &'a [Option<String>],
  ind: &'a str,
}

struct IndexUpdateLoopSpec<'a> {
  upd: &'a BoundUpdate,
  tbl: &'a TableDef,
  index_idx: usize,
  scan_expr: &'a str,
  post_filter_li: &'a [BoundExpr<BoundStmt>],
  set_li: &'a [(&'a str, &'a BoundExpr<BoundStmt>)],
  touched: &'a HashSet<String>,
  batch: &'a BatchUpdateSpec,
  cnt_var: Option<&'a str>,
  ind: &'a str,
}

fn eval_new_partial_static(
  ctx: &EmitCtx<'_>,
  tbl: &TableDef,
  partial: Option<&PartialPred>,
  set_li: &[(&str, &BoundExpr<BoundStmt>)],
  old_tri: TriBool,
) -> TriBool {
  let Some(pred) = partial else {
    return TriBool::True;
  };
  let col = match pred {
    PartialPred::GtZero(c) | PartialPred::EqZero(c) | PartialPred::NotNull(c) => c.as_str(),
  };
  let Some((_, rhs)) = set_li.iter().find(|(c, _)| *c == col) else {
    return old_tri;
  };
  match pred {
    PartialPred::GtZero(_) => {
      if rhs.is_zero() {
        TriBool::False
      } else if is_const_positive(rhs) {
        TriBool::True
      } else {
        TriBool::Unknown
      }
    }
    PartialPred::EqZero(_) => {
      if rhs.is_zero() {
        TriBool::True
      } else if is_const_positive(rhs) {
        TriBool::False
      } else {
        TriBool::Unknown
      }
    }
    PartialPred::NotNull(col) => {
      let is_inet = tbl.col(col).is_some_and(|c| c.ty == SqlType::Inet);
      if matches!(rhs, Expr::Null) || (is_inet && matches!(rhs, Expr::Str(s) if s.is_empty())) {
        TriBool::False
      } else if is_inet {
        if matches!(rhs, Expr::Str(_)) {
          TriBool::True
        } else {
          TriBool::Unknown
        }
      } else if is_guaranteed_non_null(ctx, rhs) {
        TriBool::True
      } else {
        TriBool::Unknown
      }
    }
  }
}

fn is_const_positive(expr: &BoundExpr<BoundStmt>) -> bool {
  match expr {
    Expr::Int(v) => *v > 0,
    Expr::NowEpoch => true,
    Expr::Cast { expr, .. } => is_const_positive(expr),
    _ => false,
  }
}

fn emit_uk_local(
  out: &mut String,
  ctx: &mut EmitCtx<'_>,
  tbl: &TableDef,
  idx: &IndexDef,
  (pos, is_new, tri): (usize, bool, TriBool),
  row_var: &str,
  ind: &str,
) -> String {
  let prefix = if is_new { "nu" } else { "ou" };
  let var = format!("{prefix}_{pos}_{}", ctx.next_id());
  let guard = (tri != TriBool::True)
    .then(|| partial_guard_expr(tbl, idx.partial.as_ref(), row_var))
    .flatten();
  if let Some(g) = guard {
    let _ = writeln!(
      out,
      "{ind}local {var} = ({g}) and T_{}.uk_{}({row_var}) or nil",
      tbl.name, idx.name
    );
  } else {
    let _ = writeln!(
      out,
      "{ind}local {var} = T_{}.uk_{}({row_var})",
      tbl.name, idx.name
    );
  }
  var
}

fn build_batch_spec(
  ctx: &mut EmitCtx<'_>,
  tbl: &TableDef,
  u: &TableUsage,
  touched: &HashSet<String>,
  set_li: &[(&str, &BoundExpr<BoundStmt>)],
  scan_idx: Option<&IndexDef>,
  old_filter: (&[BoundExpr<BoundStmt>], Option<&str>),
) -> BatchUpdateSpec {
  let mask = u.touched_idx_mask(tbl, touched);
  let mut z_li = Vec::new();
  let mut u_li = Vec::new();
  let mut need_seen = false;

  if mask != 0 {
    for (pos, idx) in tbl.index_li.iter().enumerate() {
      if pos >= 64 || (mask & (1u64 << pos)) == 0 {
        continue;
      }
      let key_touched = index_touches_col_set(idx, touched);
      let u_inc_touched = idx.unique && idx.u_include_li.iter().any(|c| touched.contains(c));
      let old_tri = eval_old_partial_static(
        tbl,
        idx.partial.as_ref(),
        scan_idx,
        old_filter.0,
        old_filter.1,
      );
      let new_tri = eval_new_partial_static(ctx, tbl, idx.partial.as_ref(), set_li, old_tri);

      if idx.unique
        && (key_touched || u_inc_touched)
        && !(old_tri == TriBool::False && new_tri == TriBool::False)
      {
        let bid = ctx.next_id();
        if key_touched {
          need_seen = true;
        }
        let (ud_var, nud_var) = if key_touched && old_tri != TriBool::False {
          (
            Some(format!("ud_{pos}_{bid}")),
            Some(format!("nud_{pos}_{bid}")),
          )
        } else {
          (None, None)
        };
        u_li.push(UBatchSlot {
          pos,
          name: idx.name.clone(),
          key_touched,
          inc_touched: u_inc_touched,
          ud_var,
          nud_var,
          uh_var: format!("uh_{pos}_{bid}"),
          nuh_var: format!("nuh_{pos}_{bid}"),
          old_tri,
          new_tri,
        });
      }

      if u.needs_zset(pos)
        && (key_touched || idx.include_li.iter().any(|c| touched.contains(c)))
        && !(old_tri == TriBool::False && new_tri == TriBool::False)
      {
        let bid = ctx.next_id();
        let (rem_var, nr_var) = if old_tri != TriBool::False {
          (
            Some(format!("rem_{pos}_{bid}")),
            Some(format!("nr_{pos}_{bid}")),
          )
        } else {
          (None, None)
        };
        let (add_var, na_var) = if new_tri != TriBool::False {
          (
            Some(format!("add_{pos}_{bid}")),
            Some(format!("na_{pos}_{bid}")),
          )
        } else {
          (None, None)
        };
        z_li.push(ZBatchSlot {
          pos,
          name: idx.name.clone(),
          rem_var,
          nr_var,
          add_var,
          na_var,
          old_tri,
          new_tri,
        });
      }
    }
  }

  let cnt_li = build_cnt_batch_slots(ctx.catalog, &u.cnt_view_li, touched, &mut ctx.uid_gen);
  let gid = ctx.next_id();
  BatchUpdateSpec {
    put_var: format!("put_t_{gid}"),
    nt_var: format!("nt_{gid}"),
    seen_var: need_seen.then(|| format!("seen_{gid}")),
    z_li,
    u_li,
    cnt_li,
  }
}

fn emit_batch_init(out: &mut String, catalog: &Catalog, batch: &BatchUpdateSpec, indent: &str) {
  let _ = writeln!(
    out,
    "{indent}local {}, {} = {{}}, 0",
    batch.put_var, batch.nt_var
  );
  if let Some(sv) = &batch.seen_var {
    let _ = writeln!(out, "{indent}local {sv} = {{}}");
  }
  for z in &batch.z_li {
    if let (Some(rv), Some(nr)) = (&z.rem_var, &z.nr_var) {
      let _ = writeln!(out, "{indent}local {rv}, {nr} = {{}}, 0");
    }
    if let (Some(av), Some(na)) = (&z.add_var, &z.na_var) {
      let _ = writeln!(out, "{indent}local {av}, {na} = {{}}, 0");
    }
  }
  for u in &batch.u_li {
    if let (Some(dv), Some(nd)) = (&u.ud_var, &u.nud_var) {
      let _ = writeln!(out, "{indent}local {dv}, {nd} = {{}}, 0");
    }
    if u.new_tri != TriBool::False {
      let _ = writeln!(out, "{indent}local {}, {} = {{}}, 0", u.uh_var, u.nuh_var);
    }
  }
  emit_cnt_batch_init(out, catalog, &batch.cnt_li, indent);
}

fn emit_batch_flush(
  out: &mut String,
  catalog: &Catalog,
  tbl: &TableDef,
  batch: &BatchUpdateSpec,
  indent: &str,
) {
  for z in &batch.z_li {
    if let (Some(rv), Some(nr)) = (&z.rem_var, &z.nr_var) {
      let _ = writeln!(
        out,
        "{indent}if {nr} > 0 then ZREM_M('i:{}', {rv}) end",
        z.name
      );
    }
    if let (Some(av), Some(na)) = (&z.add_var, &z.na_var) {
      let _ = writeln!(
        out,
        "{indent}if {na} > 0 then ZADD_M('i:{}', {av}) end",
        z.name
      );
    }
  }
  for u in &batch.u_li {
    if let (Some(dv), Some(nd)) = (&u.ud_var, &u.nud_var) {
      let _ = writeln!(
        out,
        "{indent}if {nd} > 0 then HDEL_M('u:{}', {dv}) end",
        u.name
      );
    }
    if u.new_tri != TriBool::False {
      let _ = writeln!(
        out,
        "{indent}if {} > 0 then HSET_M('u:{}', {}) end",
        u.nuh_var, u.name, u.uh_var
      );
    }
  }
  let _ = writeln!(
    out,
    "{indent}if {} > 0 then HSET_M('t:{}', {}) end",
    batch.nt_var, tbl.name, batch.put_var
  );
  emit_cnt_batch_flush(out, catalog, &batch.cnt_li, indent);
}

pub(super) struct RowUpdateSpec<'a> {
  pub tbl: &'a TableDef,
  pub row_var: &'a str,
  pub set_li: &'a [(&'a str, &'a BoundExpr<BoundStmt>)],
  pub touched: &'a HashSet<String>,
  pub batch: Option<&'a BatchUpdateSpec>,
  pub scan: Option<(usize, &'a IndexDef, &'a str)>,
  pub old_filter: (&'a [BoundExpr<BoundStmt>], Option<&'a str>),
  pub ind: &'a str,
}

pub(super) fn emit_row_update_core(
  out: &mut String,
  ctx: &mut EmitCtx<'_>,
  spec: RowUpdateSpec<'_>,
) -> Result<()> {
  let RowUpdateSpec {
    tbl,
    row_var,
    set_li,
    touched,
    batch,
    scan,
    old_filter,
    ind,
  } = spec;
  // 1. Evaluate all SET RHS expressions against the pre-update row first (SQL semantics).
  let mut upd_val_li = Vec::with_capacity(set_li.len());
  for &(col, val_expr) in set_li {
    let col_def = tbl.col(col);
    let ty = col_def.map(|c| c.ty);
    let non_null = is_guaranteed_non_null(ctx, val_expr);
    let v_lua = emit_expr_for_type(out, ctx, val_expr, ty, ind)?;
    let tmp = format!("upd_{}", ctx.next_id());
    if let Some(c) = col_def.filter(|c| c.not_null)
      && !non_null
    {
      let req = emit_required(c.ty, &v_lua);
      let _ = writeln!(out, "{ind}local {tmp} = {req}");
    } else {
      let _ = writeln!(out, "{ind}local {tmp} = {v_lua}");
    }
    upd_val_li.push((col, tmp));
  }

  let u = ctx.usage.table_usage(&tbl.name);
  let fallback = batch.is_none().then(|| {
    build_batch_spec(
      ctx,
      tbl,
      u,
      touched,
      set_li,
      scan.map(|(_, s, _)| s),
      old_filter,
    )
  });
  let active = batch.unwrap_or_else(|| fallback.as_ref().expect("fallback"));

  // 2. Snapshot old index keys before mutating `row_var`.
  let mut old_u_li = Vec::with_capacity(active.u_li.len());
  for us in &active.u_li {
    if us.key_touched && us.old_tri != TriBool::False {
      let idx = &tbl.index_li[us.pos];
      let old_u = emit_uk_local(
        out,
        ctx,
        tbl,
        idx,
        (us.pos, false, us.old_tri),
        row_var,
        ind,
      );
      old_u_li.push(Some(old_u));
    } else {
      old_u_li.push(None);
    }
  }
  let old_z_spec: Vec<(&IndexDef, bool, bool)> = active
    .z_li
    .iter()
    .filter(|zs| zs.old_tri != TriBool::False && scan.is_none_or(|(sp, ..)| zs.pos != sp))
    .map(|zs| (&tbl.index_li[zs.pos], false, true))
    .collect();
  let old_cse =
    (!old_z_spec.is_empty()).then(|| emit_cse(out, tbl, &old_z_spec, row_var, None, ("_ok", ind)));
  let mut old_z_li = Vec::with_capacity(active.z_li.len());
  for zs in &active.z_li {
    if zs.old_tri == TriBool::False {
      old_z_li.push(None);
    } else if let Some((scan_pos, _, zm_var)) = scan
      && zs.pos == scan_pos
    {
      old_z_li.push(Some(zm_var.to_owned()));
    } else {
      let idx = &tbl.index_li[zs.pos];
      let raw_z = zkey_expr_with_cse(tbl, idx, row_var, old_cse.as_ref().expect("old_cse"));
      let var = format!("oz_{}_{}", zs.pos, ctx.next_id());
      if zs.old_tri == TriBool::Unknown
        && let Some(g) = partial_guard_expr(tbl, idx.partial.as_ref(), row_var)
      {
        let _ = writeln!(out, "{ind}local {var} = ({g}) and ({raw_z}) or nil");
      } else {
        let _ = writeln!(out, "{ind}local {var} = {raw_z}");
      }
      old_z_li.push(Some(var));
    }
  }
  let old_cnt_li = emit_cnt_old_snapshot(
    out,
    tbl,
    ctx.catalog,
    &active.cnt_li,
    row_var,
    &mut ctx.uid_gen,
    ind,
  );

  // 3. Apply row mutations in Lua memory first, without persisting to Redis yet.
  for (col, tmp) in &upd_val_li {
    let _ = writeln!(out, "{ind}{row_var}.{col} = {tmp}");
  }

  // 4. Validate all touched UNIQUE key/partial changes before mutating any Redis key.
  let mut new_u_li = Vec::with_capacity(active.u_li.len());
  for (pos_i, us) in active.u_li.iter().enumerate() {
    let idx = &tbl.index_li[us.pos];
    if !us.key_touched {
      let uk = if !idx_has_nullable_col(tbl, idx) && us.new_tri == TriBool::True {
        format!("T_{}.uk_{}({row_var})", tbl.name, idx.name)
      } else {
        emit_uk_local(out, ctx, tbl, idx, (us.pos, true, us.new_tri), row_var, ind)
      };
      new_u_li.push(Some(uk));
      continue;
    }
    if us.new_tri == TriBool::False {
      // Release the departing unique key so a later row in the same batch may claim it.
      if let Some(sv) = batch.and_then(|b| b.seen_var.as_deref())
        && let Some(ou) = old_u_li[pos_i].as_deref()
      {
        let _ = writeln!(out, "{ind}claim_unique({sv}, 'u:{}', {ou}, nil)", idx.name);
      }
      new_u_li.push(None);
      continue;
    }
    let new_u = emit_uk_local(out, ctx, tbl, idx, (us.pos, true, us.new_tri), row_var, ind);
    let old_u = old_u_li[pos_i].as_deref().unwrap_or("nil");
    let conflict = match batch.and_then(|b| b.seen_var.as_deref()) {
      Some(sv) => format!("not claim_unique({sv}, 'u:{}', {old_u}, {new_u})", idx.name),
      None => format!("{new_u} ~= nil and HEXISTS('u:{}', {new_u}) == 1", idx.name),
    };
    if us.old_tri == TriBool::False {
      let _ = writeln!(
        out,
        "{ind}if {conflict} then return redis.error_reply('ERR unique violation: {}') end",
        idx.name
      );
    } else {
      let _ = writeln!(
        out,
        "{ind}if {old_u} ~= {new_u} and {conflict} then return redis.error_reply('ERR unique violation: {}') end",
        idx.name
      );
    }
    new_u_li.push(Some(new_u));
  }

  // 5. Compute every new ZSet member before the first mutation, reusing scanned `zm` slices when available.
  let mut updated_map: HashMap<&str, &str> = HashMap::new();
  let mut row_col_var_map: HashMap<&str, String> = HashMap::new();
  if scan.is_some() {
    for &(col, ref tmp) in &upd_val_li {
      updated_map.insert(col, tmp.as_str());
    }
    for c in &tbl.col_li {
      row_col_var_map.insert(c.name.as_str(), format!("{row_var}.{}", c.name));
    }
  }
  let new_z_spec: Vec<(&IndexDef, bool, bool)> = active
    .z_li
    .iter()
    .filter(|zs| {
      zs.new_tri != TriBool::False
        && !scan.is_some_and(|(sp, ..)| zs.pos == sp && zs.new_tri == TriBool::True)
    })
    .map(|zs| (&tbl.index_li[zs.pos], false, true))
    .collect();
  let mut untouched_seed: HashMap<String, String> = HashMap::new();
  if let Some(oc) = &old_cse {
    for (expr, var) in &oc.part_map {
      if let Some(col_name) = oc.part_col_map.get(expr)
        && !touched.contains(col_name)
      {
        untouched_seed.insert(expr.clone(), var.clone());
      }
    }
  }
  let new_cse = (!new_z_spec.is_empty()).then(|| {
    emit_cse(
      out,
      tbl,
      &new_z_spec,
      row_var,
      (!untouched_seed.is_empty()).then_some(&untouched_seed),
      ("_nk", ind),
    )
  });
  let mut new_z_li = Vec::with_capacity(active.z_li.len());
  for zs in &active.z_li {
    if zs.new_tri == TriBool::False {
      new_z_li.push(None);
    } else if let Some((scan_pos, scan_idx, zm_var)) = scan
      && zs.pos == scan_pos
      && zs.new_tri == TriBool::True
    {
      let nz = zkey_from_covered(
        tbl,
        scan_idx,
        scan_idx,
        zm_var,
        &row_col_var_map,
        Some(&updated_map),
      );
      let nzv = format!("nz_{}_{}", zs.pos, ctx.next_id());
      let _ = writeln!(out, "{ind}local {nzv} = {nz}");
      new_z_li.push(Some(nzv));
    } else {
      let idx = &tbl.index_li[zs.pos];
      let raw_z = zkey_expr_with_cse(tbl, idx, row_var, new_cse.as_ref().expect("new_cse"));
      let var = format!("nz_{}_{}", zs.pos, ctx.next_id());
      if zs.new_tri == TriBool::Unknown
        && let Some(g) = partial_guard_expr(tbl, idx.partial.as_ref(), row_var)
      {
        let _ = writeln!(out, "{ind}local {var} = ({g}) and ({raw_z}) or nil");
      } else {
        let _ = writeln!(out, "{ind}local {var} = {raw_z}");
      }
      new_z_li.push(Some(var));
    }
  }

  let pk = format!("{row_var}.{}", tbl.pk_col);
  let slot_arg = SlotWriteSpec {
    tbl,
    row_var,
    old_u_li: &old_u_li,
    new_u_li: &new_u_li,
    old_z_li: &old_z_li,
    new_z_li: &new_z_li,
    ind,
  };
  if let Some(b) = batch {
    let _ = writeln!(
      out,
      "{ind}{rv}[{nt} + 1], {rv}[{nt} + 2], {nt} = {pk}, T_{t}.pack({row_var}), {nt} + 2",
      rv = b.put_var,
      nt = b.nt_var,
      t = tbl.name
    );
    emit_batch_slot_append(out, b, &slot_arg);
    emit_cnt_new_apply(
      out,
      &CntNewApplySpec {
        tbl,
        catalog: ctx.catalog,
        slot_li: &b.cnt_li,
        old_li: &old_cnt_li,
        row_var,
        is_batch: true,
        indent: ind,
      },
      &mut ctx.uid_gen,
    );
  } else {
    let _ = writeln!(out, "{ind}row_save(T_{}, {row_var})", tbl.name);
    emit_direct_slot_write(out, active, &slot_arg);
    emit_cnt_new_apply(
      out,
      &CntNewApplySpec {
        tbl,
        catalog: ctx.catalog,
        slot_li: &active.cnt_li,
        old_li: &old_cnt_li,
        row_var,
        is_batch: false,
        indent: ind,
      },
      &mut ctx.uid_gen,
    );
  }
  Ok(())
}

fn emit_batch_slot_append(out: &mut String, b: &BatchUpdateSpec, slot_arg: &SlotWriteSpec<'_>) {
  let SlotWriteSpec {
    tbl,
    row_var,
    old_u_li,
    new_u_li,
    old_z_li,
    new_z_li,
    ind,
  } = *slot_arg;
  for (i, us) in b.u_li.iter().enumerate() {
    let idx = &tbl.index_li[us.pos];
    let uval = unique_val_expr(tbl, idx, row_var);
    if !us.key_touched {
      let uk = new_u_li[i].as_deref().expect("uk");
      let uh = &us.uh_var;
      let nuh = &us.nuh_var;
      if idx_has_nullable_col(tbl, idx) || us.new_tri != TriBool::True {
        let _ = writeln!(
          out,
          "{ind}if {uk} ~= nil then {uh}[{nuh} + 1], {uh}[{nuh} + 2], {nuh} = {uk}, {uval}, {nuh} + 2 end"
        );
      } else {
        let _ = writeln!(
          out,
          "{ind}{uh}[{nuh} + 1], {uh}[{nuh} + 2], {nuh} = {uk}, {uval}, {nuh} + 2"
        );
      }
      continue;
    }
    let uh = &us.uh_var;
    let nuh = &us.nuh_var;
    match (old_u_li[i].as_deref(), new_u_li[i].as_deref()) {
      (Some(o), Some(n)) => {
        let dv = us.ud_var.as_deref().expect("ud");
        let nd = us.nud_var.as_deref().expect("nud");
        let _ = writeln!(out, "{ind}if {o} ~= {n} then");
        let _ = writeln!(
          out,
          "{ind}  if {o} ~= nil then {nd} = {nd} + 1; {dv}[{nd}] = {o} end"
        );
        let _ = writeln!(
          out,
          "{ind}  if {n} ~= nil then {uh}[{nuh} + 1], {uh}[{nuh} + 2], {nuh} = {n}, {uval}, {nuh} + 2 end"
        );
        if us.inc_touched {
          let _ = writeln!(out, "{ind}elseif {n} ~= nil then");
          let _ = writeln!(
            out,
            "{ind}  {uh}[{nuh} + 1], {uh}[{nuh} + 2], {nuh} = {n}, {uval}, {nuh} + 2"
          );
        }
        let _ = writeln!(out, "{ind}end");
      }
      (Some(o), None) => {
        let dv = us.ud_var.as_deref().expect("ud");
        let nd = us.nud_var.as_deref().expect("nud");
        let _ = writeln!(
          out,
          "{ind}if {o} ~= nil then {nd} = {nd} + 1; {dv}[{nd}] = {o} end"
        );
      }
      (None, Some(n)) => {
        let _ = writeln!(
          out,
          "{ind}if {n} ~= nil then {uh}[{nuh} + 1], {uh}[{nuh} + 2], {nuh} = {n}, {uval}, {nuh} + 2 end"
        );
      }
      (None, None) => {}
    }
  }

  for (i, zs) in b.z_li.iter().enumerate() {
    match (old_z_li[i].as_deref(), new_z_li[i].as_deref()) {
      (Some(o), Some(n)) => {
        let rv = zs.rem_var.as_deref().expect("rem");
        let nr = zs.nr_var.as_deref().expect("nr");
        let av = zs.add_var.as_deref().expect("add");
        let na = zs.na_var.as_deref().expect("na");
        let _ = writeln!(out, "{ind}if {o} ~= {n} then");
        let _ = writeln!(
          out,
          "{ind}  if {o} ~= nil then {nr} = {nr} + 1; {rv}[{nr}] = {o} end"
        );
        let _ = writeln!(
          out,
          "{ind}  if {n} ~= nil then {av}[{na} + 1], {av}[{na} + 2], {na} = 0, {n}, {na} + 2 end"
        );
        let _ = writeln!(out, "{ind}end");
      }
      (Some(o), None) => {
        let rv = zs.rem_var.as_deref().expect("rem");
        let nr = zs.nr_var.as_deref().expect("nr");
        let _ = writeln!(
          out,
          "{ind}if {o} ~= nil then {nr} = {nr} + 1; {rv}[{nr}] = {o} end"
        );
      }
      (None, Some(n)) => {
        let av = zs.add_var.as_deref().expect("add");
        let na = zs.na_var.as_deref().expect("na");
        let _ = writeln!(
          out,
          "{ind}if {n} ~= nil then {av}[{na} + 1], {av}[{na} + 2], {na} = 0, {n}, {na} + 2 end"
        );
      }
      (None, None) => {}
    }
  }
}

fn emit_direct_slot_write(
  out: &mut String,
  active: &BatchUpdateSpec,
  slot_arg: &SlotWriteSpec<'_>,
) {
  let SlotWriteSpec {
    tbl,
    row_var,
    old_u_li,
    new_u_li,
    old_z_li,
    new_z_li,
    ind,
  } = *slot_arg;
  for (i, us) in active.u_li.iter().enumerate() {
    let idx = &tbl.index_li[us.pos];
    let key = format!("'u:{}'", us.name);
    let uval = unique_val_expr(tbl, idx, row_var);
    if !us.key_touched {
      let uk = new_u_li[i].as_deref().expect("uk");
      if idx_has_nullable_col(tbl, idx) || us.new_tri != TriBool::True {
        let _ = writeln!(
          out,
          "{ind}if {uk} ~= nil then HSET({key}, {uk}, {uval}) end"
        );
      } else {
        let _ = writeln!(out, "{ind}HSET({key}, {uk}, {uval})");
      }
      continue;
    }
    match (old_u_li[i].as_deref(), new_u_li[i].as_deref()) {
      (Some(o), Some(n)) => {
        let _ = writeln!(out, "{ind}if {o} ~= {n} then");
        let _ = writeln!(out, "{ind}  if {o} ~= nil then HDEL({key}, {o}) end");
        let _ = writeln!(
          out,
          "{ind}  if {n} ~= nil then HSET({key}, {n}, {uval}) end"
        );
        if us.inc_touched {
          let _ = writeln!(out, "{ind}elseif {n} ~= nil then");
          let _ = writeln!(out, "{ind}  HSET({key}, {n}, {uval})");
        }
        let _ = writeln!(out, "{ind}end");
      }
      (Some(o), None) => {
        let _ = writeln!(out, "{ind}if {o} ~= nil then HDEL({key}, {o}) end");
      }
      (None, Some(n)) => {
        let _ = writeln!(out, "{ind}if {n} ~= nil then HSET({key}, {n}, {uval}) end");
      }
      (None, None) => {}
    }
  }

  for (i, zs) in active.z_li.iter().enumerate() {
    let key = format!("'i:{}'", zs.name);
    match (old_z_li[i].as_deref(), new_z_li[i].as_deref()) {
      (Some(o), Some(n)) => {
        let _ = writeln!(out, "{ind}if {o} ~= {n} then");
        let _ = writeln!(out, "{ind}  if {o} ~= nil then ZREM({key}, {o}) end");
        let _ = writeln!(out, "{ind}  if {n} ~= nil then ZADD({key}, {n}) end");
        let _ = writeln!(out, "{ind}end");
      }
      (Some(o), None) => {
        let _ = writeln!(out, "{ind}if {o} ~= nil then ZREM({key}, {o}) end");
      }
      (None, Some(n)) => {
        let _ = writeln!(out, "{ind}if {n} ~= nil then ZADD({key}, {n}) end");
      }
      (None, None) => {}
    }
  }
}

fn guarded_key_expr(
  tbl: &TableDef,
  partial: Option<&PartialPred>,
  tri: TriBool,
  raw_key: String,
  mut col_lookup: impl FnMut(&str) -> String,
) -> Option<String> {
  match tri {
    TriBool::False => None,
    TriBool::True => Some(raw_key),
    TriBool::Unknown => {
      if let Some(g) = partial_guard_with(tbl, partial, &mut col_lookup) {
        Some(format!("(({g}) and ({raw_key}) or nil)"))
      } else {
        Some(raw_key)
      }
    }
  }
}

fn collect_col_dep_set(expr: &BoundExpr<BoundStmt>, out: &mut HashSet<String>) {
  match expr {
    Expr::Col { name, .. } => {
      out.insert(name.clone());
    }
    Expr::Neg(e)
    | Expr::Not(e)
    | Expr::Cast { expr: e, .. }
    | Expr::IsNull { expr: e, .. }
    | Expr::CountDistinct(e) => {
      collect_col_dep_set(e, out);
    }
    Expr::In { expr, list, .. } => {
      collect_col_dep_set(expr, out);
      for item in list {
        collect_col_dep_set(item, out);
      }
    }
    Expr::Call { arg_li, .. } | Expr::Tuple(arg_li) => {
      for a in arg_li {
        collect_col_dep_set(a, out);
      }
    }
    Expr::Binary { lhs, rhs, .. } => {
      collect_col_dep_set(lhs, out);
      collect_col_dep_set(rhs, out);
    }
    _ => {}
  }
}

/// Fast zero-table-allocation covering loop when the scanned index contains every column of `tbl`.
fn emit_covered_index_update_loop(
  out: &mut String,
  ctx: &mut EmitCtx<'_>,
  spec: &IndexUpdateLoopSpec<'_>,
) -> Result<()> {
  let IndexUpdateLoopSpec {
    upd,
    tbl,
    index_idx,
    scan_expr,
    post_filter_li,
    set_li,
    touched,
    batch,
    cnt_var,
    ind,
  } = *spec;
  let idx_def = &tbl.index_li[index_idx];
  let z = format!("z_{}", ctx.next_id());
  let zm = format!("zm_{}", ctx.next_id());
  let _ = writeln!(out, "{ind}local {z} = {scan_expr}");
  let _ = writeln!(out, "{ind}for i = 1, #{z} do");
  let body_ind = format!("{ind}  ");
  let _ = writeln!(out, "{body_ind}local {zm} = {z}[i]");

  // Compute per-branch partial states (tighter than batch defaults under PartitionUnion).
  let z_tri_li: Vec<(TriBool, TriBool)> = batch
    .z_li
    .iter()
    .map(|zs| {
      let p = tbl.index_li[zs.pos].partial.as_ref();
      let ot = eval_old_partial_static(tbl, p, Some(idx_def), post_filter_li, Some(&upd.alias));
      let nt = eval_new_partial_static(ctx, tbl, p, set_li, ot);
      (ot, nt)
    })
    .collect();
  let u_tri_li: Vec<(TriBool, TriBool)> = batch
    .u_li
    .iter()
    .map(|us| {
      let p = tbl.index_li[us.pos].partial.as_ref();
      let ot = eval_old_partial_static(tbl, p, Some(idx_def), post_filter_li, Some(&upd.alias));
      let nt = eval_new_partial_static(ctx, tbl, p, set_li, ot);
      (ot, nt)
    })
    .collect();

  // Determine the minimal set of columns that must be decoded into raw Lua values.
  let mut needed_col_set: HashSet<String> = HashSet::new();
  needed_col_set.insert(tbl.pk_col.clone());
  for pf in post_filter_li {
    collect_col_dep_set(pf, &mut needed_col_set);
  }
  for (_, rhs) in set_li {
    collect_col_dep_set(rhs, &mut needed_col_set);
  }
  for col in &tbl.col_li {
    if !col.primary_key && !touched.contains(&col.name) {
      needed_col_set.insert(col.name.clone());
    }
  }
  for (zi, zs) in batch.z_li.iter().enumerate() {
    let (ot, nt) = z_tri_li[zi];
    if ot == TriBool::False && nt == TriBool::False {
      continue;
    }
    let idx = &tbl.index_li[zs.pos];
    if (ot == TriBool::Unknown || nt == TriBool::Unknown)
      && let Some(PartialPred::GtZero(c) | PartialPred::EqZero(c) | PartialPred::NotNull(c)) =
        &idx.partial
    {
      needed_col_set.insert(c.clone());
    }
    if zs.pos != index_idx && ot != TriBool::False {
      for k in &idx.key_li {
        let c = tbl.col(&k.name).expect("col");
        let p = idx_def.member(tbl, &k.name).expect("covered");
        if !(c.not_null && p.desc == !k.asc && p.signed == c.ty.signed()) {
          needed_col_set.insert(k.name.clone());
        }
      }
      for inc in &idx.include_li {
        let p = idx_def.member(tbl, inc).expect("covered");
        if p.desc || p.signed {
          needed_col_set.insert(inc.clone());
        }
      }
    }
  }
  for (ui, us) in batch.u_li.iter().enumerate() {
    let (ot, nt) = u_tri_li[ui];
    if ot == TriBool::False && nt == TriBool::False {
      continue;
    }
    let idx = &tbl.index_li[us.pos];
    if (ot == TriBool::Unknown || nt == TriBool::Unknown)
      && let Some(PartialPred::GtZero(c) | PartialPred::EqZero(c) | PartialPred::NotNull(c)) =
        &idx.partial
    {
      needed_col_set.insert(c.clone());
    }
    for k in &idx.key_li {
      needed_col_set.insert(k.name.clone());
    }
    for inc in &idx.u_include_li {
      if !touched.contains(inc) {
        needed_col_set.insert(inc.clone());
      }
    }
  }

  let mut col_var_map: HashMap<&str, String> = HashMap::new();
  let mut col_override_li = Vec::with_capacity(needed_col_set.len());
  for c in &tbl.col_li {
    if needed_col_set.contains(&c.name) {
      let expr = try_zmember_col_expr(tbl, idx_def, &zm, &c.name).expect("covered");
      let lvar = format!("c_{}_{}", c.name, ctx.next_id());
      let _ = writeln!(out, "{body_ind}local {lvar} = {expr}");
      col_var_map.insert(c.name.as_str(), lvar.clone());
      col_override_li.push((c.name.clone(), lvar));
    }
  }

  ctx.push_alias(upd.alias.clone(), Some(tbl.name.clone()), zm.clone());
  if let Some(last) = ctx.alias_bind_li.last_mut() {
    last.col_expr_li = col_override_li;
  }

  emit_post_filter(
    out,
    ctx,
    post_filter_li,
    &body_ind,
    |f_out, c_ctx, f_ind| {
      let mut updated_map: HashMap<&str, &str> = HashMap::new();
      let mut upd_tmp_li: Vec<String> = Vec::with_capacity(set_li.len());
      for &(col, rhs) in set_li {
        let col_def = tbl.col(col);
        let ty = col_def.map(|c| c.ty);
        let non_null = is_guaranteed_non_null(c_ctx, rhs);
        let v_lua = emit_expr_for_type(f_out, c_ctx, rhs, ty, f_ind)?;
        let tmp = format!("upd_{}", c_ctx.next_id());
        if let Some(c) = col_def.filter(|c| c.not_null)
          && !non_null
        {
          let req = emit_required(c.ty, &v_lua);
          let _ = writeln!(f_out, "{f_ind}local {tmp} = {req}");
        } else {
          let _ = writeln!(f_out, "{f_ind}local {tmp} = {v_lua}");
        }
        upd_tmp_li.push(tmp);
      }
      for (&(col, _), tmp) in set_li.iter().zip(&upd_tmp_li) {
        updated_map.insert(col, tmp.as_str());
      }

      let mut pack_frag_li = Vec::with_capacity(tbl.col_li.len());
      for c in &tbl.col_li {
        if matches!(c.slot, StorageSlot::Fixed { .. }) {
          let val = updated_map
            .get(c.name.as_str())
            .copied()
            .unwrap_or_else(|| col_var_map[c.name.as_str()].as_str());
          pack_frag_li.push(val.to_owned());
        }
      }
      let pk_val = col_var_map[tbl.pk_col.as_str()].as_str();
      let pack_expr = if pack_frag_li.is_empty() {
        "''".to_owned()
      } else {
        pack_frag_li.join(" .. ")
      };

      let old_lookup = |col: &str| col_var_map[col].clone();
      let new_lookup = |col: &str| {
        updated_map
          .get(col)
          .copied()
          .map(str::to_owned)
          .unwrap_or_else(|| col_var_map[col].clone())
      };

      let mut old_u_li = Vec::with_capacity(batch.u_li.len());
      let mut new_u_li = Vec::with_capacity(batch.u_li.len());
      for (ui, us) in batch.u_li.iter().enumerate() {
        let (ot, nt) = u_tri_li[ui];
        let idx = &tbl.index_li[us.pos];
        let old_uk = if us.key_touched && ot != TriBool::False {
          let raw = ukey_from_lookup(tbl, idx, &col_var_map, None);
          guarded_key_expr(tbl, idx.partial.as_ref(), ot, raw, old_lookup).map(|expr| {
            let v = format!("ou_{}_{}", us.pos, c_ctx.next_id());
            let _ = writeln!(f_out, "{f_ind}local {v} = {expr}");
            v
          })
        } else {
          None
        };
        let new_uk = guarded_key_expr(
          tbl,
          idx.partial.as_ref(),
          nt,
          ukey_from_lookup(tbl, idx, &col_var_map, Some(&updated_map)),
          new_lookup,
        )
        .map(|expr| {
          let v = format!("nu_{}_{}", us.pos, c_ctx.next_id());
          let _ = writeln!(f_out, "{f_ind}local {v} = {expr}");
          v
        });
        if us.key_touched && (old_uk.is_some() || new_uk.is_some()) {
          let ou = old_uk.as_deref().unwrap_or("nil");
          let nu = new_uk.as_deref().unwrap_or("nil");
          let sv = batch.seen_var.as_deref().expect("seen");
          let _ = writeln!(
            f_out,
            "{f_ind}if {ou} ~= {nu} and not claim_unique({sv}, 'u:{}', {ou}, {nu}) then return redis.error_reply('ERR unique violation: {}') end",
            idx.name, idx.name
          );
        }
        old_u_li.push(old_uk);
        new_u_li.push(new_uk);
      }

      let _ = writeln!(
        f_out,
        "{f_ind}{rv}[{nt} + 1], {rv}[{nt} + 2], {nt} = {pk_val}, {pack_expr}, {nt} + 2",
        rv = batch.put_var,
        nt = batch.nt_var
      );

      for (i, us) in batch.u_li.iter().enumerate() {
        let idx = &tbl.index_li[us.pos];
        let uval = once(pk_val.to_owned())
          .chain(idx.u_include_li.iter().map(|inc| new_lookup(inc)))
          .collect::<Vec<_>>()
          .join(" .. ");
        let uh = &us.uh_var;
        let nuh = &us.nuh_var;
        match (old_u_li[i].as_deref(), new_u_li[i].as_deref()) {
          (Some(o), Some(n)) if us.key_touched => {
            let dv = us.ud_var.as_deref().expect("ud");
            let nd = us.nud_var.as_deref().expect("nud");
            let _ = writeln!(f_out, "{f_ind}if {o} ~= {n} then");
            let _ = writeln!(
              f_out,
              "{f_ind}  if {o} ~= nil then {nd} = {nd} + 1; {dv}[{nd}] = {o} end"
            );
            let _ = writeln!(
              f_out,
              "{f_ind}  if {n} ~= nil then {uh}[{nuh} + 1], {uh}[{nuh} + 2], {nuh} = {n}, {uval}, {nuh} + 2 end"
            );
            if us.inc_touched {
              let _ = writeln!(
                f_out,
                "{f_ind}elseif {n} ~= nil then {uh}[{nuh} + 1], {uh}[{nuh} + 2], {nuh} = {n}, {uval}, {nuh} + 2"
              );
            }
            let _ = writeln!(f_out, "{f_ind}end");
          }
          (None, Some(n)) => {
            let (_, nt) = u_tri_li[i];
            if idx_has_nullable_col(tbl, idx) || nt != TriBool::True {
              let _ = writeln!(
                f_out,
                "{f_ind}if {n} ~= nil then {uh}[{nuh} + 1], {uh}[{nuh} + 2], {nuh} = {n}, {uval}, {nuh} + 2 end"
              );
            } else {
              let _ = writeln!(
                f_out,
                "{f_ind}{uh}[{nuh} + 1], {uh}[{nuh} + 2], {nuh} = {n}, {uval}, {nuh} + 2"
              );
            }
          }
          (Some(o), None) => {
            let (ot, _) = u_tri_li[i];
            let dv = us.ud_var.as_deref().expect("ud");
            let nd = us.nud_var.as_deref().expect("nud");
            if idx_has_nullable_col(tbl, idx) || ot != TriBool::True {
              let _ = writeln!(
                f_out,
                "{f_ind}if {o} ~= nil then {nd} = {nd} + 1; {dv}[{nd}] = {o} end"
              );
            } else {
              let _ = writeln!(f_out, "{f_ind}{nd} = {nd} + 1; {dv}[{nd}] = {o}");
            }
          }
          _ => {}
        }
      }

      for (zi, zs) in batch.z_li.iter().enumerate() {
        let (ot, nt) = z_tri_li[zi];
        let idx = &tbl.index_li[zs.pos];
        let old_z = if ot == TriBool::False {
          None
        } else if zs.pos == index_idx {
          Some(zm.clone())
        } else {
          let raw = zkey_from_covered(tbl, idx, idx_def, &zm, &col_var_map, None);
          guarded_key_expr(tbl, idx.partial.as_ref(), ot, raw, old_lookup).map(|expr| {
            if ot == TriBool::Unknown || nt != TriBool::False {
              let v = format!("oz_{}_{}", zs.pos, c_ctx.next_id());
              let _ = writeln!(f_out, "{f_ind}local {v} = {expr}");
              v
            } else {
              expr
            }
          })
        };
        let new_z = guarded_key_expr(
          tbl,
          idx.partial.as_ref(),
          nt,
          zkey_from_covered(tbl, idx, idx_def, &zm, &col_var_map, Some(&updated_map)),
          new_lookup,
        )
        .map(|expr| {
          if nt == TriBool::Unknown || old_z.is_some() {
            let v = format!("nz_{}_{}", zs.pos, c_ctx.next_id());
            let _ = writeln!(f_out, "{f_ind}local {v} = {expr}");
            v
          } else {
            expr
          }
        });

        match (old_z, new_z) {
          (Some(o), Some(n)) => {
            let rv = zs.rem_var.as_deref().expect("rem");
            let nr = zs.nr_var.as_deref().expect("nr");
            let av = zs.add_var.as_deref().expect("add");
            let na = zs.na_var.as_deref().expect("na");
            let _ = writeln!(f_out, "{f_ind}if {o} ~= {n} then");
            if ot == TriBool::True {
              let _ = writeln!(f_out, "{f_ind}  {nr} = {nr} + 1; {rv}[{nr}] = {o}");
            } else {
              let _ = writeln!(
                f_out,
                "{f_ind}  if {o} ~= nil then {nr} = {nr} + 1; {rv}[{nr}] = {o} end"
              );
            }
            if nt == TriBool::True {
              let _ = writeln!(
                f_out,
                "{f_ind}  {av}[{na} + 1], {av}[{na} + 2], {na} = 0, {n}, {na} + 2"
              );
            } else {
              let _ = writeln!(
                f_out,
                "{f_ind}  if {n} ~= nil then {av}[{na} + 1], {av}[{na} + 2], {na} = 0, {n}, {na} + 2 end"
              );
            }
            let _ = writeln!(f_out, "{f_ind}end");
          }
          (Some(o), None) => {
            let rv = zs.rem_var.as_deref().expect("rem");
            let nr = zs.nr_var.as_deref().expect("nr");
            if ot == TriBool::True {
              let _ = writeln!(f_out, "{f_ind}{nr} = {nr} + 1; {rv}[{nr}] = {o}");
            } else {
              let _ = writeln!(
                f_out,
                "{f_ind}if {o} ~= nil then {nr} = {nr} + 1; {rv}[{nr}] = {o} end"
              );
            }
          }
          (None, Some(n)) => {
            let av = zs.add_var.as_deref().expect("add");
            let na = zs.na_var.as_deref().expect("na");
            if nt == TriBool::True {
              let _ = writeln!(
                f_out,
                "{f_ind}{av}[{na} + 1], {av}[{na} + 2], {na} = 0, {n}, {na} + 2"
              );
            } else {
              let _ = writeln!(
                f_out,
                "{f_ind}if {n} ~= nil then {av}[{na} + 1], {av}[{na} + 2], {na} = 0, {n}, {na} + 2 end"
              );
            }
          }
          (None, None) => {}
        }
      }

      if let Some(cv) = cnt_var {
        let _ = writeln!(f_out, "{f_ind}{cv} = {cv} + 1");
      }
      Ok(())
    },
  )?;

  ctx.pop_alias();
  let _ = writeln!(out, "{ind}end");
  Ok(())
}

/// Scan a single `IndexScan` table where not all table columns are in the index:
/// filter index-covered predicates on `zm`, batch `hmget_rows`, and reuse `zm` on updates.
fn emit_noncovered_index_update_loop(
  out: &mut String,
  ctx: &mut EmitCtx<'_>,
  spec: &IndexUpdateLoopSpec<'_>,
) -> Result<()> {
  let IndexUpdateLoopSpec {
    upd,
    tbl,
    index_idx,
    scan_expr,
    post_filter_li,
    set_li,
    touched,
    batch,
    cnt_var,
    ind,
  } = *spec;
  let idx_def = &tbl.index_li[index_idx];
  let (idx_filter_li, row_filter_li) = partition_post_filter(tbl, idx_def, post_filter_li);
  let z = format!("z_{}", ctx.next_id());
  let _ = writeln!(out, "{ind}local {z} = {scan_expr}");
  let _ = writeln!(out, "{ind}if #{z} > 0 then");
  let inner = format!("{ind}  ");
  let pk_li = format!("pk_{}", ctx.next_id());
  let z_keep = format!("zk_{}", ctx.next_id());
  let _ = writeln!(out, "{inner}local {pk_li}, {z_keep}, nk = {{}}, {{}}, 0");
  let zm = format!("zm_{}", ctx.next_id());
  let _ = writeln!(out, "{inner}for i = 1, #{z} do");
  let loop_i = format!("{inner}  ");
  let _ = writeln!(out, "{loop_i}local {zm} = {z}[i]");
  let pk_expr = try_zmember_col_expr(tbl, idx_def, &zm, &tbl.pk_col).expect("pk");
  if !idx_filter_li.is_empty() {
    let cover_li: Vec<_> = tbl
      .col_li
      .iter()
      .filter_map(|c| {
        Some((
          c.name.clone(),
          try_zmember_col_expr(tbl, idx_def, &zm, &c.name)?,
        ))
      })
      .collect();
    ctx.push_cover(&upd.step_li[0], zm.clone(), cover_li);
    emit_post_filter(out, ctx, &idx_filter_li, &loop_i, |f_out, _, f_ind| {
      let _ = writeln!(
        f_out,
        "{f_ind}nk = nk + 1; {pk_li}[nk] = {pk_expr}; {z_keep}[nk] = {zm}"
      );
      Ok(())
    })?;
    ctx.pop_alias();
  } else {
    let _ = writeln!(
      out,
      "{loop_i}nk = nk + 1; {pk_li}[nk] = {pk_expr}; {z_keep}[nk] = {zm}"
    );
  }
  let _ = writeln!(out, "{inner}end");
  let rows_v = format!("rows_{}", ctx.next_id());
  let r_v = format!("row_{}", ctx.next_id());
  let k_v = format!("ki_{}", ctx.next_id());
  let _ = writeln!(
    out,
    "{inner}local {rows_v}, {k_v} = hmget_rows(T_{}, {pk_li}), 1",
    tbl.name
  );
  let _ = writeln!(out, "{inner}for i = 1, #{rows_v} do");
  let r_ind = format!("{inner}  ");
  let _ = writeln!(out, "{r_ind}local {r_v} = {rows_v}[i]");
  let _ = writeln!(
    out,
    "{r_ind}while {pk_li}[{k_v}] ~= {r_v}.{} do {k_v} = {k_v} + 1 end",
    tbl.pk_col
  );
  let _ = writeln!(
    out,
    "{r_ind}local {zm} = {z_keep}[{k_v}]; {k_v} = {k_v} + 1"
  );

  ctx.push_alias(upd.alias.clone(), Some(tbl.name.clone()), r_v.clone());
  emit_post_filter(out, ctx, &row_filter_li, &r_ind, |f_out, c_ctx, f_ind| {
    emit_row_update_core(
      f_out,
      c_ctx,
      RowUpdateSpec {
        tbl,
        row_var: &r_v,
        set_li,
        touched,
        batch: Some(batch),
        scan: Some((index_idx, idx_def, &zm)),
        old_filter: (post_filter_li, Some(&upd.alias)),
        ind: f_ind,
      },
    )?;
    if let Some(cv) = cnt_var {
      let _ = writeln!(f_out, "{f_ind}{cv} = {cv} + 1");
    }
    Ok(())
  })?;
  ctx.pop_alias();
  let _ = writeln!(out, "{inner}end");
  let _ = writeln!(out, "{ind}end");
  Ok(())
}

/// Return index from which all remaining join steps are pure existence checks for `upd`.
fn pure_existence_tail_start(catalog: &Catalog, upd: &BoundUpdate) -> usize {
  let mut start = upd.step_li.len();
  while start > 0 {
    let j = start - 1;
    let step = &upd.step_li[j];
    if step.alias == upd.alias {
      break;
    }
    let used_in_set = upd
      .set_li
      .iter()
      .any(|(_, e)| expr_mentions_step(catalog, e, step));
    let used_in_other = upd
      .step_li
      .iter()
      .enumerate()
      .filter(|(k, _)| *k != j)
      .any(|(_, s)| step_mentions_step(catalog, s, step));
    if used_in_set || used_in_other {
      break;
    }
    start = j;
  }
  start
}

fn expr_mentions_step(catalog: &Catalog, expr: &BoundExpr<BoundStmt>, step: &TableStep) -> bool {
  let tbl = catalog.table(&step.table);
  match expr {
    Expr::Col {
      qualifier: Some(q), ..
    } => q == &step.alias,
    Expr::Col {
      qualifier: None,
      name,
    } => tbl.is_some_and(|t| t.col(name).is_some()),
    Expr::Neg(e)
    | Expr::Not(e)
    | Expr::Cast { expr: e, .. }
    | Expr::IsNull { expr: e, .. }
    | Expr::CountDistinct(e) => expr_mentions_step(catalog, e, step),
    Expr::In { expr, list, .. } => {
      expr_mentions_step(catalog, expr, step)
        || list.iter().any(|x| expr_mentions_step(catalog, x, step))
    }
    Expr::Call { arg_li, .. } | Expr::Tuple(arg_li) => {
      arg_li.iter().any(|x| expr_mentions_step(catalog, x, step))
    }
    Expr::Binary { lhs, rhs, .. } => {
      expr_mentions_step(catalog, lhs, step) || expr_mentions_step(catalog, rhs, step)
    }
    Expr::Subquery(_) | Expr::Exists(_) => true,
    _ => false,
  }
}

fn step_mentions_step(catalog: &Catalog, s: &TableStep, target: &TableStep) -> bool {
  let acc = match &s.access {
    TableAccess::PkGet { key_expr } => expr_mentions_step(catalog, key_expr, target),
    TableAccess::PkIn { key_expr_li }
    | TableAccess::UniqueGet { key_expr_li, .. }
    | TableAccess::UniqueIn { key_expr_li, .. } => key_expr_li
      .iter()
      .any(|e| expr_mentions_step(catalog, e, target)),
    TableAccess::IndexScan {
      eq_expr_li, range, ..
    } => {
      eq_expr_li
        .iter()
        .any(|e| expr_mentions_step(catalog, e, target))
        || range
          .as_ref()
          .is_some_and(|r| r.iter().any(|e| expr_mentions_step(catalog, e, target)))
    }
    TableAccess::IndexIn {
      eq_expr_li,
      in_expr_li,
      ..
    } => eq_expr_li
      .iter()
      .chain(in_expr_li)
      .any(|e| expr_mentions_step(catalog, e, target)),
    TableAccess::PartitionUnion { eq_expr_li, .. } => eq_expr_li
      .iter()
      .any(|e| expr_mentions_step(catalog, e, target)),
    TableAccess::AdaptiveScan { cand_li } => cand_li.iter().any(|c| {
      c.eq_expr_li
        .iter()
        .any(|e| expr_mentions_step(catalog, e, target))
        || c
          .range
          .as_ref()
          .is_some_and(|r| r.iter().any(|e| expr_mentions_step(catalog, e, target)))
        || c
          .post_filter_li
          .iter()
          .any(|e| expr_mentions_step(catalog, e, target))
    }),
    TableAccess::Union { branch_li } => branch_li
      .iter()
      .any(|b| step_mentions_step(catalog, b, target)),
    TableAccess::PkScan { .. } => false,
  };
  acc
    || s
      .post_filter_li
      .iter()
      .any(|e| expr_mentions_step(catalog, e, target))
}

fn emit_existence_tail_probe(
  out: &mut String,
  ctx: &mut EmitCtx<'_>,
  step_li: &[TableStep],
  idx: usize,
  indent: &str,
  leaf: &mut impl FnMut(&mut String, &mut EmitCtx<'_>, &str) -> Result<()>,
) -> Result<()> {
  if idx >= step_li.len() {
    return leaf(out, ctx, indent);
  }
  let step = &step_li[idx];
  if step.post_filter_li.is_empty() {
    let tbl = ctx.catalog.table(&step.table).expect("validated table");
    if let TableAccess::IndexScan {
      index_idx,
      eq_expr_li,
      range,
      order,
    } = &step.access
    {
      let scan = emit_zscan_expr(
        out,
        ctx,
        ZScanSpec {
          tbl,
          idx_def: &tbl.index_li[*index_idx],
          eq_expr_li,
          range: range.as_ref(),
          reverse: *order == ScanOrder::Reverse,
          z_limit: Some("1"),
          indent,
        },
      )?;
      let _ = writeln!(out, "{indent}if {scan}[1] ~= nil then");
      emit_existence_tail_probe(out, ctx, step_li, idx + 1, &format!("{indent}  "), leaf)?;
      let _ = writeln!(out, "{indent}end");
      return Ok(());
    }
  }
  let hit_var = format!("hit_{}", ctx.next_id());
  let _ = writeln!(out, "{indent}local {hit_var} = false");
  emit_step_loop_until(
    out,
    ctx,
    step_li,
    idx,
    &hit_var,
    indent,
    &mut |inner_out, c_ctx, ind| {
      let _ = writeln!(inner_out, "{ind}if not {hit_var} then");
      let _ = writeln!(inner_out, "{ind}  {hit_var} = true");
      leaf(inner_out, c_ctx, &format!("{ind}  "))?;
      let _ = writeln!(inner_out, "{ind}end");
      Ok(())
    },
  )
}

fn emit_single_index_update(
  out: &mut String,
  ctx: &mut EmitCtx<'_>,
  spec: &IndexUpdateLoopSpec<'_>,
) -> Result<()> {
  let idx_def = &spec.tbl.index_li[spec.index_idx];
  let all_covered = spec.batch.cnt_li.is_empty()
    && spec
      .tbl
      .col_li
      .iter()
      .all(|c| idx_def.member(spec.tbl, &c.name).is_some());
  if all_covered {
    emit_covered_index_update_loop(out, ctx, spec)
  } else {
    emit_noncovered_index_update_loop(out, ctx, spec)
  }
}

pub(super) fn emit_update(
  out: &mut String,
  ctx: &mut EmitCtx<'_>,
  upd: &BoundUpdate,
  indent: &str,
  is_return: bool,
  cte_out: Option<&str>,
) -> Result<()> {
  let guarded_cte_li: Vec<&str> = upd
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

  let tbl = ctx.catalog.table(&upd.table).expect("validated table");
  let cnt_var = init_cnt_var(out, ctx, indent, cte_out);
  let touched: HashSet<String> = upd.set_li.iter().map(|(c, _)| c.clone()).collect();
  let pair_li: Vec<(&str, &BoundExpr<BoundStmt>)> =
    upd.set_li.iter().map(|(c, v)| (c.as_str(), v)).collect();

  let need_if_guard = !guarded_cte_li.is_empty() && (cte_out.is_some() || !is_return);
  let loop_ind = if need_if_guard {
    let cond = guarded_cte_li
      .iter()
      .map(|c| format!("cte_{c}"))
      .collect::<Vec<_>>()
      .join(" and ");
    let _ = writeln!(out, "{indent}if {cond} then");
    format!("{indent}  ")
  } else {
    indent.to_owned()
  };

  let exist_start = pure_existence_tail_start(ctx.catalog, upd);
  let non_exist_multi = upd.step_li[..exist_start].iter().any(|s| {
    !matches!(
      s.access,
      TableAccess::PkGet { .. } | TableAccess::UniqueGet { .. }
    )
  });
  let u = ctx.usage.table_usage(&tbl.name);

  if let [step] = upd.step_li.as_slice()
    && let TableAccess::IndexScan {
      index_idx,
      eq_expr_li,
      range,
      order,
    } = &step.access
  {
    let idx_def = &tbl.index_li[*index_idx];
    let batch = build_batch_spec(
      ctx,
      tbl,
      u,
      &touched,
      &pair_li,
      Some(idx_def),
      (&step.post_filter_li, Some(&upd.alias)),
    );
    emit_batch_init(out, ctx.catalog, &batch, &loop_ind);
    let scan = emit_zscan_expr(
      out,
      ctx,
      ZScanSpec {
        tbl,
        idx_def,
        eq_expr_li,
        range: range.as_ref(),
        reverse: *order == ScanOrder::Reverse,
        z_limit: None,
        indent: &loop_ind,
      },
    )?;
    emit_single_index_update(
      out,
      ctx,
      &IndexUpdateLoopSpec {
        upd,
        tbl,
        index_idx: *index_idx,
        scan_expr: &scan,
        post_filter_li: &step.post_filter_li,
        set_li: &pair_li,
        touched: &touched,
        batch: &batch,
        cnt_var: cnt_var.as_deref(),
        ind: &loop_ind,
      },
    )?;
    emit_batch_flush(out, ctx.catalog, tbl, &batch, &loop_ind);
  } else if let [step] = upd.step_li.as_slice()
    && let TableAccess::PartitionUnion {
      index_idx_li,
      eq_expr_li,
    } = &step.access
  {
    let batch = build_batch_spec(
      ctx,
      tbl,
      u,
      &touched,
      &pair_li,
      None,
      (&step.post_filter_li, Some(&upd.alias)),
    );
    emit_batch_init(out, ctx.catalog, &batch, &loop_ind);
    for &idx_pos in index_idx_li {
      let idx_def = &tbl.index_li[idx_pos];
      let scan = emit_zscan_expr(
        out,
        ctx,
        ZScanSpec {
          tbl,
          idx_def,
          eq_expr_li,
          range: None,
          reverse: false,
          z_limit: None,
          indent: &loop_ind,
        },
      )?;
      emit_single_index_update(
        out,
        ctx,
        &IndexUpdateLoopSpec {
          upd,
          tbl,
          index_idx: idx_pos,
          scan_expr: &scan,
          post_filter_li: &step.post_filter_li,
          set_li: &pair_li,
          touched: &touched,
          batch: &batch,
          cnt_var: cnt_var.as_deref(),
          ind: &loop_ind,
        },
      )?;
    }
    emit_batch_flush(out, ctx.catalog, tbl, &batch, &loop_ind);
  } else {
    let target_filter: &[BoundExpr<BoundStmt>] = upd
      .step_li
      .iter()
      .find(|s| s.alias == upd.alias)
      .map_or(&[], |s| s.post_filter_li.as_slice());
    let old_filter = (target_filter, Some(upd.alias.as_str()));
    let batch =
      non_exist_multi.then(|| build_batch_spec(ctx, tbl, u, &touched, &pair_li, None, old_filter));
    if let Some(b) = &batch {
      emit_batch_init(out, ctx.catalog, b, &loop_ind);
    }
    let dedup = batch.as_ref().filter(|_| exist_start > 1);
    let done_var = dedup.map(|_| format!("done_{}", ctx.next_id()));
    if let Some(dv) = &done_var {
      let _ = writeln!(out, "{loop_ind}local {dv} = {{}}");
    }

    let mut run_leaf = |inner_out: &mut String, c_ctx: &mut EmitCtx<'_>, outer: &str| {
      let target_var = c_ctx
        .resolve_alias_bind(Some(&upd.alias))
        .expect("target alias")
        .lua_var
        .clone();
      let nested;
      let ind = if let Some(dv) = &done_var {
        let key = format!("{dv}[{target_var}.{}]", tbl.pk_col);
        let _ = writeln!(inner_out, "{outer}if not {key} then\n{outer}  {key} = true");
        nested = format!("{outer}  ");
        &nested
      } else {
        outer
      };
      emit_row_update_core(
        inner_out,
        c_ctx,
        RowUpdateSpec {
          tbl,
          row_var: &target_var,
          set_li: &pair_li,
          touched: &touched,
          batch: batch.as_ref(),
          scan: None,
          old_filter,
          ind,
        },
      )?;
      if let Some(cv) = &cnt_var {
        let _ = writeln!(inner_out, "{ind}{cv} = {cv} + 1");
      }
      if done_var.is_some() {
        let _ = writeln!(inner_out, "{outer}end");
      }
      Ok(())
    };

    if exist_start < upd.step_li.len() {
      emit_step_loop_default(
        out,
        ctx,
        &upd.step_li[..exist_start],
        0,
        None,
        &loop_ind,
        &mut |m_out, m_ctx, m_ind| {
          emit_existence_tail_probe(
            m_out,
            m_ctx,
            &upd.step_li,
            exist_start,
            m_ind,
            &mut run_leaf,
          )
        },
      )?;
    } else {
      emit_step_loop_default(out, ctx, &upd.step_li, 0, None, &loop_ind, &mut run_leaf)?;
    }

    if let Some(b) = &batch {
      emit_batch_flush(out, ctx.catalog, tbl, b, &loop_ind);
    }
  }

  if need_if_guard {
    let _ = writeln!(out, "{indent}end");
  }

  if is_return && cte_out.is_none() {
    if let Some(cv) = &cnt_var {
      emit_dml_ret(out, ctx.ret, cv, indent);
    } else {
      emit_dml_void_ret(out, ctx.ret, indent);
    }
  }
  Ok(())
}
