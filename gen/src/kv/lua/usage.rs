use ihash::{HashMap, HashSet, HashSetExt};

use super::zscan::single_step_col_name;
use crate::{
  kv::{
    plan::{
      BoundConflict, BoundDelete, BoundExpr, BoundInsertSource, BoundSelectItem, BoundStmt,
      BoundUpdate, CountCombine, CountGroupProj, CountLookup, CountQueryPlan, CountViewKind,
      FnPlan, ScanOrder, TableAccess, TableStep,
      count::for_each_count_plan_expr,
      scope::{collect_bound_select_used_col, pred_mentions_any_col},
    },
    schema::{Catalog, IndexDef, PartialPred, TableDef},
  },
  sql::ast::{ConflictAction, Expr},
};

#[derive(Debug, Clone, Default)]
pub(crate) struct TableUsage {
  pub read: bool,
  pub meta_read: bool,
  pub insert: bool,
  pub update: bool,
  pub delete: bool,
  pub batch_del: bool,
  pub pk_scan: bool,
  pub z_mask: u64,
  include_map: HashMap<usize, HashSet<String>>,
  u_include_map: HashMap<usize, HashSet<String>>,
  pub all_idx_mask: u64,
  pub upd_uk_mask: u64,
  pub cnt_view_li: Vec<usize>,
}

impl TableUsage {
  #[inline]
  pub fn any(&self) -> bool {
    self.read
      || self.meta_read
      || self.insert
      || self.update
      || self.delete
      || self.pk_scan
      || !self.cnt_view_li.is_empty()
  }

  #[inline]
  pub fn has_mat_cnt(&self) -> bool {
    !self.cnt_view_li.is_empty()
  }

  #[inline]
  pub fn needs_zset(&self, idx_pos: usize) -> bool {
    idx_pos < 64 && (self.z_mask & (1u64 << idx_pos)) != 0
  }

  #[inline]
  pub fn needs_uk_fn(&self, idx_pos: usize, is_unique: bool) -> bool {
    is_unique
      && (self.insert
        || self.delete
        || (self.update && idx_pos < 64 && (self.upd_uk_mask & (1u64 << idx_pos)) != 0))
  }

  pub fn touched_idx_mask(&self, tbl: &TableDef, col_set: &HashSet<String>) -> u64 {
    let mut mask = 0u64;
    for (pos, idx) in tbl.index_li.iter().enumerate() {
      if pos < 64
        && (idx.unique || self.needs_zset(pos))
        && (index_touches_col_set(idx, col_set)
          || (idx.unique && idx.u_include_li.iter().any(|c| col_set.contains(c)))
          || (self.needs_zset(pos) && idx.include_li.iter().any(|c| col_set.contains(c))))
      {
        mask |= 1u64 << pos;
      }
    }
    mask
  }
}

#[derive(Default)]
pub(crate) struct BundleUsage {
  table_map: HashMap<String, TableUsage>,
  empty: TableUsage,
}

impl BundleUsage {
  #[inline]
  pub fn table_usage(&self, name: &str) -> &TableUsage {
    self.table_map.get(name).unwrap_or(&self.empty)
  }

  #[inline]
  pub fn any_pk_scan(&self) -> bool {
    self.table_map.values().any(|u| u.pk_scan)
  }

  fn entry(&mut self, name: &str) -> &mut TableUsage {
    self.table_map.entry(name.to_owned()).or_default()
  }
}

pub(super) fn index_touches_col_set(idx: &IndexDef, col_set: &HashSet<String>) -> bool {
  idx.key_li.iter().any(|k| col_set.contains(&k.name))
    || match &idx.partial {
      None => false,
      Some(PartialPred::GtZero(c) | PartialPred::EqZero(c) | PartialPred::NotNull(c)) => {
        col_set.contains(c)
      }
    }
}

pub(super) fn collect_bundle_usage(catalog: &mut Catalog, fn_li: &[FnPlan]) -> BundleUsage {
  let mut usage = BundleUsage::default();
  let mut cte_set = HashSet::new();
  for f in fn_li {
    cte_set.clear();
    collect_stmt_usage(catalog, &f.body, &mut cte_set, &mut usage);
  }

  if fn_li.iter().any(|f| f.trigger.is_some()) {
    // The control library writes the same indexes queried by the site library.
    usage.entry("audit_action").insert = true;
    let log = usage.entry("audit_log");
    log.insert = true;
    log.z_mask = u64::MAX;
  }

  for (vidx, view) in catalog.count_view_li.iter().enumerate() {
    if !matches!(view.kind, CountViewKind::TableTotal) && view.reuse_index_idx.is_none() {
      usage.entry(&view.table).cnt_view_li.push(vidx);
    }
  }

  for (name, tbl) in &mut catalog.table_map {
    if let Some(ent) = usage.table_map.get_mut(name.as_str()) {
      let mut all_mask = 0u64;
      for (pos, idx) in tbl.index_li.iter_mut().enumerate() {
        let old_len = idx.include_li.len();
        let old_u_len = idx.u_include_li.len();
        let needed = ent.include_map.get(&pos);
        idx
          .include_li
          .retain(|c| needed.is_some_and(|set| set.contains(c)));
        let u_needed = ent.u_include_map.get(&pos);
        idx
          .u_include_li
          .retain(|c| idx.unique && u_needed.is_some_and(|set| set.contains(c)));
        if old_len != idx.include_li.len() || old_u_len != idx.u_include_li.len() {
          idx.layout(&tbl.col_li, &tbl.pk_col);
        }
        if pos < 64 && (idx.unique || ent.needs_zset(pos)) {
          all_mask |= 1u64 << pos;
        }
      }
      ent.all_idx_mask = all_mask;
    }
  }

  usage
}

pub(super) fn can_fast_single_step_delete(del: &BoundDelete) -> bool {
  if del.step_li.len() != 1
    || !del.step_li[0]
      .post_filter_li
      .iter()
      .all(|pf| !pred_mentions_any_col(pf))
  {
    return false;
  }
  match &del.step_li[0].access {
    TableAccess::PkGet { .. } | TableAccess::UniqueGet { .. } | TableAccess::IndexScan { .. } => {
      true
    }
    TableAccess::PartitionUnion { .. } => del.limit.is_none(),
    _ => false,
  }
}

fn mark_touched_uk(
  catalog: &Catalog,
  table: &str,
  col_set: &HashSet<String>,
  usage: &mut BundleUsage,
) {
  let Some(tbl) = catalog.table(table) else {
    return;
  };
  let ent = usage.entry(table);
  for (pos, idx) in tbl.index_li.iter().enumerate() {
    if pos < 64
      && idx.unique
      && (index_touches_col_set(idx, col_set)
        || idx.u_include_li.iter().any(|c| col_set.contains(c)))
    {
      ent.upd_uk_mask |= 1u64 << pos;
    }
  }
}

fn collect_stmt_usage(
  catalog: &Catalog,
  stmt: &BoundStmt,
  cte_set: &mut HashSet<String>,
  usage: &mut BundleUsage,
) {
  match stmt {
    BoundStmt::With { cte_li, main } => {
      for cte in cte_li {
        collect_stmt_usage(catalog, &cte.stmt, cte_set, usage);
        cte_set.insert(cte.name.clone());
      }
      collect_stmt_usage(catalog, main, cte_set, usage);
    }
    BoundStmt::Select(sel) => {
      // Only pay for payload bytes when a single-table query can skip the primary hash.
      if let [step] = sel.step_li.as_slice()
        && step.post_filter_li.is_empty()
        && let Some(tbl) = catalog.table(&step.table)
      {
        match step.access {
          TableAccess::IndexScan {
            index_idx, order, ..
          } if order != ScanOrder::Sort => {
            let idx = &tbl.index_li[index_idx];
            if !idx.include_li.is_empty()
              && sel.proj_li.iter().all(|p| {
                single_step_col_name(step, &p.expr).is_some_and(|c| idx.member(tbl, c).is_some())
              })
            {
              let set = usage
                .entry(&step.table)
                .include_map
                .entry(index_idx)
                .or_default();
              for p in &sel.proj_li {
                if let Some(c) = single_step_col_name(step, &p.expr) {
                  set.insert(c.to_owned());
                }
              }
            }
          }
          TableAccess::UniqueGet { index_idx, .. } => {
            let idx = &tbl.index_li[index_idx];
            if !idx.u_include_li.is_empty() {
              let col_map = collect_bound_select_used_col(catalog, sel);
              if let Some(col_set) = col_map.get(&step.alias)
                && col_set
                  .iter()
                  .all(|c| c == &tbl.pk_col || idx.u_include_li.contains(c))
              {
                let set = usage
                  .entry(&step.table)
                  .u_include_map
                  .entry(index_idx)
                  .or_default();
                for c in col_set {
                  if idx.u_include_li.contains(c) {
                    set.insert(c.clone());
                  }
                }
              }
            }
          }
          _ => {}
        }
      }
      if let Some(cp) = &sel.count_plan {
        collect_count_plan_usage(catalog, cp, cte_set, usage);
      }
      collect_step_li_usage(catalog, &sel.step_li, cte_set, usage, false);
      for item in &sel.proj_li {
        collect_expr_usage(catalog, &item.expr, cte_set, usage);
      }
      for p in &sel.const_filter_li {
        collect_expr_usage(catalog, p, cte_set, usage);
      }
      for ord in &sel.order_li {
        collect_expr_usage(catalog, &ord.expr, cte_set, usage);
      }
      if let Some(lim) = &sel.limit {
        collect_expr_usage(catalog, lim, cte_set, usage);
      }
      if let Some(off) = &sel.offset {
        collect_expr_usage(catalog, off, cte_set, usage);
      }
    }
    BoundStmt::Insert(ins) => {
      usage.entry(&ins.table).insert = true;
      match &ins.source {
        BoundInsertSource::Values(val_li) => {
          for ex in val_li {
            collect_expr_usage(catalog, ex, cte_set, usage);
          }
        }
        BoundInsertSource::CteSelect { proj_li, .. } => {
          for ex in proj_li {
            collect_expr_usage(catalog, ex, cte_set, usage);
          }
        }
      }
      if let Some(BoundConflict { action, .. }) = &ins.conflict {
        match action {
          ConflictAction::Select => {
            if !is_pk_only_returning(catalog, &ins.table, &ins.returning_li) {
              usage.entry(&ins.table).read = true;
            }
          }
          ConflictAction::Nothing => {}
          ConflictAction::Update { set_li, where_pred } => {
            let ent = usage.entry(&ins.table);
            ent.read = true;
            ent.update = true;
            let mut touched = HashSet::with_capacity(set_li.len());
            for a in set_li {
              touched.insert(a.col.clone());
              collect_expr_usage(catalog, &a.val, cte_set, usage);
            }
            mark_touched_uk(catalog, &ins.table, &touched, usage);
            if let Some(wp) = where_pred {
              collect_expr_usage(catalog, wp, cte_set, usage);
            }
          }
        }
      }
      for ret in &ins.returning_li {
        collect_expr_usage(catalog, &ret.expr, cte_set, usage);
      }
    }
    BoundStmt::Update(upd) => collect_update_usage(catalog, upd, cte_set, usage),
    BoundStmt::Delete(del) => {
      let ent = usage.entry(&del.table);
      ent.delete = true;
      let fast = can_fast_single_step_delete(del);
      if !fast
        || matches!(
          del.step_li[0].access,
          TableAccess::IndexScan { .. } | TableAccess::PartitionUnion { .. }
        )
      {
        ent.batch_del = true;
      }
      collect_step_li_usage(catalog, &del.step_li, cte_set, usage, fast);
      if let Some(lim) = &del.limit {
        collect_expr_usage(catalog, lim, cte_set, usage);
      }
    }
  }
}

pub(super) fn is_pk_only_returning(
  catalog: &Catalog,
  table: &str,
  returning_li: &[BoundSelectItem<BoundStmt>],
) -> bool {
  if returning_li.len() != 1 {
    return false;
  }
  let Some(tbl) = catalog.table(table) else {
    return false;
  };
  matches!(
    &returning_li[0].expr,
    Expr::Col { qualifier, name }
      if *name == tbl.pk_col && qualifier.as_deref().is_none_or(|q| q == tbl.name)
  )
}

fn collect_update_usage(
  catalog: &Catalog,
  upd: &BoundUpdate,
  cte_set: &mut HashSet<String>,
  usage: &mut BundleUsage,
) {
  usage.entry(&upd.table).update = true;
  collect_step_li_usage(catalog, &upd.step_li, cte_set, usage, false);
  let mut touched = HashSet::with_capacity(upd.set_li.len());
  for (col, val) in &upd.set_li {
    touched.insert(col.clone());
    collect_expr_usage(catalog, val, cte_set, usage);
  }
  mark_touched_uk(catalog, &upd.table, &touched, usage);
}

fn collect_step_li_usage(
  catalog: &Catalog,
  step_li: &[TableStep],
  cte_set: &HashSet<String>,
  usage: &mut BundleUsage,
  skip_first_read: bool,
) {
  for step in step_li.iter() {
    let skip = skip_first_read;
    if !skip {
      usage.entry(&step.table).read = true;
    }
    collect_access_usage(catalog, &step.table, &step.access, cte_set, usage);
    for pf in &step.post_filter_li {
      collect_expr_usage(catalog, pf, cte_set, usage);
    }
  }
}

fn collect_access_usage(
  catalog: &Catalog,
  table: &str,
  access: &TableAccess,
  cte_set: &HashSet<String>,
  usage: &mut BundleUsage,
) {
  match access {
    TableAccess::PkGet { key_expr } => {
      collect_expr_usage(catalog, key_expr, cte_set, usage);
    }
    TableAccess::PkIn { key_expr_li } => {
      for ex in key_expr_li {
        collect_expr_usage(catalog, ex, cte_set, usage);
      }
    }
    TableAccess::PkScan { .. } => {
      usage.entry(table).pk_scan = true;
    }
    TableAccess::UniqueGet { key_expr_li, .. } | TableAccess::UniqueIn { key_expr_li, .. } => {
      for ex in key_expr_li {
        collect_expr_usage(catalog, ex, cte_set, usage);
      }
    }
    TableAccess::IndexScan {
      index_idx,
      eq_expr_li,
      range,
      ..
    } => {
      if *index_idx < 64 {
        usage.entry(table).z_mask |= 1u64 << *index_idx;
      }
      for ex in eq_expr_li {
        collect_expr_usage(catalog, ex, cte_set, usage);
      }
      if let Some(r) = range {
        for ex in r.iter() {
          collect_expr_usage(catalog, ex, cte_set, usage);
        }
      }
    }
    TableAccess::IndexIn {
      index_idx,
      eq_expr_li,
      in_expr_li,
      ..
    } => {
      if *index_idx < 64 {
        usage.entry(table).z_mask |= 1u64 << *index_idx;
      }
      for ex in eq_expr_li.iter().chain(in_expr_li) {
        collect_expr_usage(catalog, ex, cte_set, usage);
      }
    }
    TableAccess::PartitionUnion {
      index_idx_li,
      eq_expr_li,
    } => {
      for &idx_pos in index_idx_li {
        if idx_pos < 64 {
          usage.entry(table).z_mask |= 1u64 << idx_pos;
        }
      }
      for ex in eq_expr_li {
        collect_expr_usage(catalog, ex, cte_set, usage);
      }
    }
    TableAccess::AdaptiveScan { cand_li } => {
      for c in cand_li {
        if c.index_idx < 64 {
          usage.entry(table).z_mask |= 1u64 << c.index_idx;
        }
        for ex in &c.eq_expr_li {
          collect_expr_usage(catalog, ex, cte_set, usage);
        }
        if let Some(r) = &c.range {
          for ex in r.iter() {
            collect_expr_usage(catalog, ex, cte_set, usage);
          }
        }
        for pf in &c.post_filter_li {
          collect_expr_usage(catalog, pf, cte_set, usage);
        }
      }
    }
    TableAccess::Union { branch_li } => {
      collect_step_li_usage(catalog, branch_li, cte_set, usage, false);
    }
  }
}

fn collect_count_plan_usage(
  catalog: &Catalog,
  cp: &CountQueryPlan,
  cte_set: &HashSet<String>,
  usage: &mut BundleUsage,
) {
  let mut mark_view = |view_idx: usize| {
    if let Some(view) = catalog.count_view_li.get(view_idx) {
      let ent = usage.entry(&view.table);
      ent.meta_read = true;
      if let Some(idx_pos) = view.reuse_index_idx
        && idx_pos < 64
      {
        ent.z_mask |= 1u64 << idx_pos;
      }
    }
  };
  let mut mark_lookup = |lk: &CountLookup| {
    mark_view(lk.view_idx);
  };
  match cp {
    CountQueryPlan::Scalar { expr, .. } => match expr.as_ref() {
      CountCombine::Zero => {}
      CountCombine::Single(lk) => mark_lookup(lk),
      CountCombine::Sum(li) => {
        for lk in li {
          mark_lookup(lk);
        }
      }
      CountCombine::InclExcl { a, b, ab } => {
        mark_lookup(a);
        mark_lookup(b);
        mark_lookup(ab);
      }
    },
    CountQueryPlan::Grouped {
      view_idx, proj_li, ..
    } => {
      mark_view(*view_idx);
      for item in proj_li {
        if let CountGroupProj::CountSubView {
          view_idx: sub_idx, ..
        } = item
        {
          mark_view(*sub_idx);
        }
      }
    }
  }
  for_each_count_plan_expr(cp, &mut |ex| {
    collect_expr_usage(catalog, ex, cte_set, usage);
  });
}

fn collect_expr_usage(
  catalog: &Catalog,
  expr: &BoundExpr<BoundStmt>,
  cte_set: &HashSet<String>,
  usage: &mut BundleUsage,
) {
  match expr {
    Expr::Neg(inner)
    | Expr::Not(inner)
    | Expr::Cast { expr: inner, .. }
    | Expr::IsNull { expr: inner, .. }
    | Expr::CountDistinct(inner) => {
      collect_expr_usage(catalog, inner, cte_set, usage);
    }
    Expr::Call { arg_li, .. } | Expr::Tuple(arg_li) => {
      for ex in arg_li {
        collect_expr_usage(catalog, ex, cte_set, usage);
      }
    }
    Expr::In {
      expr: inner, list, ..
    } => {
      collect_expr_usage(catalog, inner, cte_set, usage);
      for ex in list {
        collect_expr_usage(catalog, ex, cte_set, usage);
      }
    }
    Expr::Binary { lhs, rhs, .. } => {
      collect_expr_usage(catalog, lhs, cte_set, usage);
      collect_expr_usage(catalog, rhs, cte_set, usage);
    }
    Expr::Exists(bound) => {
      if let BoundStmt::Select(sel) = bound.as_ref()
        && let Some(cte_name) = &sel.cte_source
        && cte_set.contains(cte_name)
      {
        return;
      }
      let mut sub_cte = cte_set.clone();
      collect_stmt_usage(catalog, bound, &mut sub_cte, usage);
    }
    Expr::Subquery(bound) => {
      let mut sub_cte = cte_set.clone();
      collect_stmt_usage(catalog, bound, &mut sub_cte, usage);
    }
    Expr::Param(_)
    | Expr::Col { .. }
    | Expr::Int(_)
    | Expr::Str(_)
    | Expr::Bool(_)
    | Expr::Null
    | Expr::NowEpoch => {}
  }
}
