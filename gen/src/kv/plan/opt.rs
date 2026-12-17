use std::mem::take;

use ihash::{HashMap, HashMapExt};

use super::{
  BoundConflict, BoundExpr, BoundInsertSource, BoundStmt, CountViewDef, FnPlan, ScanOrder,
  TableAccess, TableStep, count::materialize_count_views,
};
use crate::{
  Result,
  kv::schema::{Catalog, IndexDef, PartialPred, TableDef},
  sql::ast::ConflictAction,
};

#[derive(Default)]
struct IdxUse {
  used_in_scan: bool,
  all_unordered_eq: bool,
  eq_len_li: Vec<usize>,
}

/// Bundle-level optimization pass:
/// 1. Replace unordered full-index `IndexScan`s with `PartitionUnion` over a pair of
///    complementary partial indexes that are already maintained by other queries.
/// 2. Deduplicate and bind all materialized `SELECT count(...)` views into `catalog`.
pub(crate) fn optimize_bundle(
  catalog: &mut Catalog,
  fn_li: &mut [FnPlan],
  extra_view_li: &[CountViewDef],
) -> Result<()> {
  materialize_count_views(catalog, fn_li, extra_view_li)?;

  let mut usage: HashMap<&str, Vec<IdxUse>> = HashMap::new();
  for (name, tbl) in &catalog.table_map {
    let mut li = Vec::with_capacity(tbl.index_li.len());
    li.resize_with(tbl.index_li.len(), IdxUse::default);
    for u in &mut li {
      u.all_unordered_eq = true;
    }
    usage.insert(name.as_str(), li);
  }

  for f in fn_li.iter() {
    collect_stmt_scan_usage(&f.body, &mut usage);
  }

  let mut rewrite_map: HashMap<(&str, usize), Vec<usize>> = HashMap::new();
  for (tbl_name, tbl) in &catalog.table_map {
    let Some(u_li) = usage.get(tbl_name.as_str()) else {
      continue;
    };
    for (idx_pos, idx) in tbl.index_li.iter().enumerate() {
      let u = &u_li[idx_pos];
      if !u.used_in_scan || !u.all_unordered_eq || idx.partial.is_some() || u.eq_len_li.is_empty() {
        continue;
      }
      if let Some(pair) = find_complementary_partial_pair(tbl, idx, u_li, &u.eq_len_li) {
        rewrite_map.insert((tbl_name.as_str(), idx_pos), pair);
      }
    }
  }

  if rewrite_map.is_empty() {
    return Ok(());
  }

  for f in fn_li.iter_mut() {
    if f.stream.is_some() {
      continue;
    }
    rewrite_stmt_scan(&mut f.body, &rewrite_map);
  }
  Ok(())
}

fn find_complementary_partial_pair(
  tbl: &TableDef,
  src_idx: &IndexDef,
  u_li: &[IdxUse],
  eq_len_li: &[usize],
) -> Option<Vec<usize>> {
  let max_eq = eq_len_li.iter().copied().max()?;
  if src_idx.key_li.len() < max_eq {
    return None;
  }
  for (i, idx_a) in tbl.index_li.iter().enumerate() {
    let Some(PartialPred::GtZero(col_a)) = &idx_a.partial else {
      continue;
    };
    if !u_li[i].used_in_scan {
      continue;
    }
    let Some(col_def) = tbl.col(col_a) else {
      continue;
    };
    if !col_def.not_null || col_def.ty.signed() {
      continue;
    }
    for (j, idx_b) in tbl.index_li.iter().enumerate() {
      if i == j || !u_li[j].used_in_scan {
        continue;
      }
      if !matches!(&idx_b.partial, Some(PartialPred::EqZero(col_b)) if col_b == col_a) {
        continue;
      }
      let both_prefix = eq_len_li.iter().all(|&len| {
        let prefix = &src_idx.key_li[..len];
        idx_a.key_li.len() >= len
          && idx_b.key_li.len() >= len
          && idx_a
            .key_li
            .iter()
            .zip(prefix)
            .all(|(k, s)| k.name == s.name)
          && idx_b
            .key_li
            .iter()
            .zip(prefix)
            .all(|(k, s)| k.name == s.name)
      });
      if both_prefix {
        return Some(vec![i, j]);
      }
    }
  }
  None
}

fn collect_stmt_scan_usage(stmt: &BoundStmt, usage: &mut HashMap<&str, Vec<IdxUse>>) {
  match stmt {
    BoundStmt::With { cte_li, main } => {
      for c in cte_li {
        collect_stmt_scan_usage(&c.stmt, usage);
      }
      collect_stmt_scan_usage(main, usage);
    }
    BoundStmt::Select(sel) => {
      let order_ignored = sel.order_li.is_empty() && sel.limit.is_none() && sel.offset.is_none();
      for step in &sel.step_li {
        collect_step_scan_usage(step, usage, order_ignored);
      }
      for item in &sel.proj_li {
        collect_expr_scan_usage(&item.expr, usage);
      }
      for p in &sel.const_filter_li {
        collect_expr_scan_usage(p, usage);
      }
      for ord in &sel.order_li {
        collect_expr_scan_usage(&ord.expr, usage);
      }
      if let Some(lim) = &sel.limit {
        collect_expr_scan_usage(lim, usage);
      }
      if let Some(off) = &sel.offset {
        collect_expr_scan_usage(off, usage);
      }
    }
    BoundStmt::Insert(ins) => {
      match &ins.source {
        BoundInsertSource::Values(ex_li) | BoundInsertSource::CteSelect { proj_li: ex_li, .. } => {
          for ex in ex_li {
            collect_expr_scan_usage(ex, usage);
          }
        }
      }
      if let Some(BoundConflict {
        action: ConflictAction::Update { set_li, where_pred },
        ..
      }) = &ins.conflict
      {
        for a in set_li {
          collect_expr_scan_usage(&a.val, usage);
        }
        if let Some(wp) = where_pred {
          collect_expr_scan_usage(wp, usage);
        }
      }
      for item in &ins.returning_li {
        collect_expr_scan_usage(&item.expr, usage);
      }
    }
    BoundStmt::Update(upd) => {
      for step in &upd.step_li {
        collect_step_scan_usage(step, usage, true);
      }
      for (_, ex) in &upd.set_li {
        collect_expr_scan_usage(ex, usage);
      }
    }
    BoundStmt::Delete(del) => {
      let order_ignored = del.limit.is_none();
      for step in &del.step_li {
        collect_step_scan_usage(step, usage, order_ignored);
      }
      if let Some(lim) = &del.limit {
        collect_expr_scan_usage(lim, usage);
      }
    }
  }
}

fn collect_step_scan_usage(
  step: &TableStep,
  usage: &mut HashMap<&str, Vec<IdxUse>>,
  order_ignored: bool,
) {
  match &step.access {
    TableAccess::IndexScan {
      index_idx,
      eq_expr_li,
      range,
      order,
    } => {
      if let Some(u_li) = usage.get_mut(step.table.as_str())
        && let Some(u) = u_li.get_mut(*index_idx)
      {
        u.used_in_scan = true;
        if !order_ignored
          || eq_expr_li.is_empty()
          || range.is_some()
          || *order == ScanOrder::Reverse
        {
          u.all_unordered_eq = false;
        } else {
          u.eq_len_li.push(eq_expr_li.len());
        }
      }
    }
    TableAccess::AdaptiveScan { cand_li } => {
      for c in cand_li {
        if let Some(u_li) = usage.get_mut(step.table.as_str())
          && let Some(u) = u_li.get_mut(c.index_idx)
        {
          u.used_in_scan = true;
          u.all_unordered_eq = false;
        }
      }
    }
    TableAccess::IndexIn { index_idx, .. } => {
      if let Some(u_li) = usage.get_mut(step.table.as_str())
        && let Some(u) = u_li.get_mut(*index_idx)
      {
        u.used_in_scan = true;
        u.all_unordered_eq = false;
      }
    }
    TableAccess::Union { branch_li } => {
      for b in branch_li {
        collect_step_scan_usage(b, usage, order_ignored);
      }
    }
    _ => {}
  }

  for pf in &step.post_filter_li {
    collect_expr_scan_usage(pf, usage);
  }
}

fn collect_expr_scan_usage(expr: &BoundExpr<BoundStmt>, usage: &mut HashMap<&str, Vec<IdxUse>>) {
  use crate::sql::ast::Expr;
  match expr {
    Expr::Neg(e)
    | Expr::Not(e)
    | Expr::Cast { expr: e, .. }
    | Expr::IsNull { expr: e, .. }
    | Expr::CountDistinct(e) => {
      collect_expr_scan_usage(e, usage);
    }
    Expr::Binary { lhs, rhs, .. } => {
      collect_expr_scan_usage(lhs, usage);
      collect_expr_scan_usage(rhs, usage);
    }
    Expr::Call { arg_li, .. } | Expr::Tuple(arg_li) => {
      for a in arg_li {
        collect_expr_scan_usage(a, usage);
      }
    }
    Expr::In { expr: e, list, .. } => {
      collect_expr_scan_usage(e, usage);
      for a in list {
        collect_expr_scan_usage(a, usage);
      }
    }
    Expr::Subquery(s) | Expr::Exists(s) => {
      collect_stmt_scan_usage(s, usage);
    }
    _ => {}
  }
}

fn rewrite_stmt_scan(stmt: &mut BoundStmt, map: &HashMap<(&str, usize), Vec<usize>>) {
  match stmt {
    BoundStmt::With { cte_li, main } => {
      for c in cte_li {
        rewrite_stmt_scan(&mut c.stmt, map);
      }
      rewrite_stmt_scan(main, map);
    }
    BoundStmt::Select(sel) => {
      for step in &mut sel.step_li {
        rewrite_step_scan(step, map);
      }
      for item in &mut sel.proj_li {
        rewrite_expr_scan(&mut item.expr, map);
      }
      for p in &mut sel.const_filter_li {
        rewrite_expr_scan(p, map);
      }
      for ord in &mut sel.order_li {
        rewrite_expr_scan(&mut ord.expr, map);
      }
      if let Some(lim) = &mut sel.limit {
        rewrite_expr_scan(lim, map);
      }
      if let Some(off) = &mut sel.offset {
        rewrite_expr_scan(off, map);
      }
    }
    BoundStmt::Insert(ins) => {
      match &mut ins.source {
        BoundInsertSource::Values(ex_li) | BoundInsertSource::CteSelect { proj_li: ex_li, .. } => {
          for ex in ex_li {
            rewrite_expr_scan(ex, map);
          }
        }
      }
      if let Some(BoundConflict {
        action: ConflictAction::Update { set_li, where_pred },
        ..
      }) = &mut ins.conflict
      {
        for a in set_li {
          rewrite_expr_scan(&mut a.val, map);
        }
        if let Some(wp) = where_pred {
          rewrite_expr_scan(wp, map);
        }
      }
      for item in &mut ins.returning_li {
        rewrite_expr_scan(&mut item.expr, map);
      }
    }
    BoundStmt::Update(upd) => {
      for step in &mut upd.step_li {
        rewrite_step_scan(step, map);
      }
      for (_, ex) in &mut upd.set_li {
        rewrite_expr_scan(ex, map);
      }
    }
    BoundStmt::Delete(del) => {
      for step in &mut del.step_li {
        rewrite_step_scan(step, map);
      }
      if let Some(lim) = &mut del.limit {
        rewrite_expr_scan(lim, map);
      }
    }
  }
}

fn rewrite_step_scan(step: &mut TableStep, map: &HashMap<(&str, usize), Vec<usize>>) {
  if let TableAccess::IndexScan {
    index_idx,
    eq_expr_li,
    ..
  } = &mut step.access
    && let Some(part_li) = map.get(&(step.table.as_str(), *index_idx))
  {
    step.access = TableAccess::PartitionUnion {
      index_idx_li: part_li.clone(),
      eq_expr_li: take(eq_expr_li),
    };
  } else if let TableAccess::Union { branch_li } = &mut step.access {
    for b in branch_li {
      rewrite_step_scan(b, map);
    }
  }
  for pf in &mut step.post_filter_li {
    rewrite_expr_scan(pf, map);
  }
}

fn rewrite_expr_scan(expr: &mut BoundExpr<BoundStmt>, map: &HashMap<(&str, usize), Vec<usize>>) {
  use crate::sql::ast::Expr;
  match expr {
    Expr::Neg(e)
    | Expr::Not(e)
    | Expr::Cast { expr: e, .. }
    | Expr::IsNull { expr: e, .. }
    | Expr::CountDistinct(e) => {
      rewrite_expr_scan(e, map);
    }
    Expr::Binary { lhs, rhs, .. } => {
      rewrite_expr_scan(lhs, map);
      rewrite_expr_scan(rhs, map);
    }
    Expr::Call { arg_li, .. } | Expr::Tuple(arg_li) => {
      for a in arg_li {
        rewrite_expr_scan(a, map);
      }
    }
    Expr::In { expr: e, list, .. } => {
      rewrite_expr_scan(e, map);
      for a in list {
        rewrite_expr_scan(a, map);
      }
    }
    Expr::Subquery(s) | Expr::Exists(s) => {
      rewrite_stmt_scan(s, map);
    }
    _ => {}
  }
}
