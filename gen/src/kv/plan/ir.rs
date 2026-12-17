use ihash::{HashMap, HashSet, HashSetExt};

use super::{
  count::CountQueryPlan,
  param::{BoundConflictAction, BoundExpr, BoundOrderItem, BoundSelectItem},
};
use crate::{
  kv::schema::Catalog,
  span::Span,
  sql::ast::{FnParam, FnRet, SqlType},
  trigger::Trigger,
};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ScanOrder {
  Forward,
  Reverse,
  Sort,
}

/// One candidate window for runtime `ZLEXCOUNT`-based adaptive index selection.
#[derive(Debug, Clone)]
pub struct AdaptiveCand {
  pub index_idx: usize,
  pub eq_expr_li: Vec<BoundExpr<BoundStmt>>,
  pub range: Option<IndexRange>,
  pub order: ScanOrder,
  pub post_filter_li: Vec<BoundExpr<BoundStmt>>,
}

/// Single-table access strategy selected by the strict index planner.
#[derive(Debug, Clone)]
pub enum TableAccess {
  /// Point lookup by primary key (`HGET t:<table> id_be8`).
  PkGet { key_expr: BoundExpr<BoundStmt> },
  /// Batched primary-key lookup (`WHERE pk IN (...)`).
  PkIn {
    key_expr_li: Vec<BoundExpr<BoundStmt>>,
  },
  /// Ordered full-table scan over maintained primary-key ZSet (`pk:<table>`).
  PkScan { asc: bool },
  /// Point lookup by a `UNIQUE` index (`HGET u:<idx> encoded_key`).
  UniqueGet {
    index_idx: usize,
    key_expr_li: Vec<BoundExpr<BoundStmt>>,
  },
  /// Batched lookup by a single-column `UNIQUE` index (`HMGET u:<idx> ...`).
  UniqueIn {
    index_idx: usize,
    key_expr_li: Vec<BoundExpr<BoundStmt>>,
  },
  /// Ordered or range scan over a ZSet composite/partial index (`i:<idx>`).
  IndexScan {
    index_idx: usize,
    eq_expr_li: Vec<BoundExpr<BoundStmt>>,
    range: Option<IndexRange>,
    order: ScanOrder,
  },
  /// Multi-prefix scan for `IN (...)` on an index column after an equality prefix.
  IndexIn {
    index_idx: usize,
    eq_expr_li: Vec<BoundExpr<BoundStmt>>,
    in_expr_li: Vec<BoundExpr<BoundStmt>>,
    order: ScanOrder,
  },
  /// Disjoint union of complementary partial indexes replacing an unordered full index scan.
  PartitionUnion {
    index_idx_li: Vec<usize>,
    eq_expr_li: Vec<BoundExpr<BoundStmt>>,
  },
  /// Runtime `ZLEXCOUNT`-based choice between incomparable index candidates.
  AdaptiveScan { cand_li: Vec<AdaptiveCand> },
  /// Deduplicated union of single-table `OR` branches.
  Union { branch_li: Vec<TableStep> },
}

impl TableAccess {
  pub fn needs_sort(&self, has_order: bool) -> bool {
    match self {
      Self::IndexScan { order, .. } | Self::IndexIn { order, .. } => *order == ScanOrder::Sort,
      Self::AdaptiveScan { cand_li } => cand_li.iter().any(|c| c.order == ScanOrder::Sort),
      Self::PkIn { .. }
      | Self::UniqueIn { .. }
      | Self::PartitionUnion { .. }
      | Self::Union { .. } => has_order,
      _ => false,
    }
  }
}

/// SQL bounds on consecutive index columns after the equality prefix.
#[derive(Debug, Clone, Default)]
pub struct IndexRange<B = IndexBound> {
  pub lower: Option<B>,
  pub upper: Option<B>,
}

#[derive(Debug, Clone)]
pub struct IndexBound {
  pub inclusive: bool,
  pub expr_li: Vec<BoundExpr<BoundStmt>>,
}

impl IndexRange {
  pub fn iter(&self) -> impl Iterator<Item = &BoundExpr<BoundStmt>> {
    self
      .lower
      .iter()
      .chain(&self.upper)
      .flat_map(|b| &b.expr_li)
  }

  pub fn iter_mut(&mut self) -> impl Iterator<Item = &mut BoundExpr<BoundStmt>> {
    self
      .lower
      .iter_mut()
      .chain(&mut self.upper)
      .flat_map(|b| &mut b.expr_li)
  }
}

/// Planned join/base step inside a `SELECT`, `UPDATE`, or `DELETE` query.
#[derive(Debug, Clone)]
pub struct TableStep {
  pub table: String,
  pub alias: String,
  pub access: TableAccess,
  pub post_filter_li: Vec<BoundExpr<BoundStmt>>,
}

/// Bound statement plan after validating tables, columns, and index coverage.
#[derive(Debug, Clone)]
pub enum BoundStmt {
  With {
    cte_li: Vec<BoundCte>,
    main: Box<BoundStmt>,
  },
  Select(BoundSelect),
  Insert(BoundInsert),
  Update(BoundUpdate),
  Delete(BoundDelete),
}

/// Bound CTE step.
#[derive(Debug, Clone)]
pub struct BoundCte {
  pub name: String,
  pub stmt: Box<BoundStmt>,
}

/// Bound `SELECT` plan with ordered join steps.
#[derive(Debug, Clone)]
pub struct BoundSelect {
  pub span: Span,
  pub distinct: bool,
  pub proj_li: Vec<BoundSelectItem<BoundStmt>>,
  /// `Some(cte)` when selecting from an in-memory CTE without physical table scans.
  pub cte_source: Option<String>,
  /// Column-free filter predicates evaluated once before executing table/projection steps.
  pub const_filter_li: Vec<BoundExpr<BoundStmt>>,
  pub step_li: Vec<TableStep>,
  pub group_by_li: Vec<BoundExpr<BoundStmt>>,
  pub order_li: Vec<BoundOrderItem<BoundStmt>>,
  pub limit: Option<BoundExpr<BoundStmt>>,
  pub offset: Option<BoundExpr<BoundStmt>>,
  /// True when constant folding or contradictory bounds prove 0 rows can match.
  pub always_empty: bool,
  /// Materialized execution plan for physical-table `SELECT count(...)` queries.
  pub count_plan: Option<Box<CountQueryPlan>>,
}

/// Bound `INSERT` plan including validated `ON CONFLICT` index metadata.
#[derive(Debug, Clone)]
pub struct BoundInsert {
  pub table: String,
  pub col_li: Vec<String>,
  pub source: BoundInsertSource,
  pub conflict: Option<BoundConflict>,
  pub returning_li: Vec<BoundSelectItem<BoundStmt>>,
}

/// Bound `INSERT` value source.
#[derive(Debug, Clone)]
pub enum BoundInsertSource {
  Values(Vec<BoundExpr<BoundStmt>>),
  CteSelect {
    cte_li: Vec<String>,
    proj_li: Vec<BoundExpr<BoundStmt>>,
  },
}

/// Validated `ON CONFLICT` target and action.
#[derive(Debug, Clone)]
pub struct BoundConflict {
  /// `None` if target is the primary key; `Some(idx)` for a `UNIQUE` index on `table`.
  pub index_idx: Option<usize>,
  pub action: BoundConflictAction<BoundStmt>,
}

/// Bound `UPDATE` plan.
#[derive(Debug, Clone)]
pub struct BoundUpdate {
  pub table: String,
  pub alias: String,
  pub set_li: Vec<(String, BoundExpr<BoundStmt>)>,
  pub cte_ref_li: Vec<String>,
  pub step_li: Vec<TableStep>,
}

/// Bound `DELETE` plan.
#[derive(Debug, Clone)]
pub struct BoundDelete {
  pub table: String,
  pub alias: String,
  pub cte_ref_li: Vec<String>,
  pub step_li: Vec<TableStep>,
  pub limit: Option<BoundExpr<BoundStmt>>,
}

/// Key column descriptor for `-- @stream` cursor pagination.
#[derive(Debug, Clone)]
pub struct StreamKeyCol {
  pub col: String,
  pub ty: SqlType,
  pub desc: bool,
  /// Zero-based column index inside `SELECT` projection when already returned to the caller.
  pub proj_idx: Option<usize>,
  /// Bound column expression used when appending hidden cursor keys to PG `SELECT`.
  pub expr: BoundExpr<BoundStmt>,
}

/// Metadata for `-- @stream` functions providing stateless keyset pagination.
#[derive(Debug, Clone)]
pub struct StreamPlan {
  pub key_li: Vec<StreamKeyCol>,
  /// True when all key columns share the same direction (allows PG tuple comparison).
  pub uniform_dir: bool,
}

impl BoundSelect {
  /// True when this `SELECT` is statically guaranteed to return at most one row.
  pub fn is_singleton(&self) -> bool {
    if self
      .limit
      .as_ref()
      .is_some_and(super::param::BoundExpr::is_one)
    {
      return true;
    }
    if let Some(cp) = &self.count_plan {
      return matches!(**cp, CountQueryPlan::Scalar { .. });
    }
    if self.step_li.is_empty() && self.cte_source.is_none() {
      return true;
    }
    !self.step_li.is_empty()
      && self.step_li.iter().all(|s| {
        matches!(
          s.access,
          TableAccess::PkGet { .. } | TableAccess::UniqueGet { .. }
        )
      })
  }
}

impl BoundStmt {
  fn is_singleton_in<'a>(&'a self, singleton_cte: &HashSet<&'a str>) -> bool {
    let mut cur = self;
    let mut local = singleton_cte.clone();
    while let Self::With { cte_li, main } = cur {
      for cte in cte_li {
        if cte.stmt.is_singleton_in(&local) {
          local.insert(cte.name.as_str());
        }
      }
      cur = main;
    }
    match cur {
      Self::Insert(ins) => match &ins.source {
        BoundInsertSource::Values(_) => true,
        BoundInsertSource::CteSelect { cte_li, .. } => {
          !cte_li.is_empty() && cte_li.iter().all(|c| local.contains(c.as_str()))
        }
      },
      Self::Select(sel) => {
        sel.is_singleton() || sel.cte_source.as_deref().is_some_and(|c| local.contains(c))
      }
      Self::Update(_) | Self::Delete(_) => false,
      Self::With { .. } => unreachable!(),
    }
  }

  /// True when a `RETURNS TABLE(...)` / `RETURNS SETOF` function returns at most one row.
  pub fn is_singleton(&self) -> bool {
    let empty = HashSet::new();
    self.is_singleton_in(&empty)
  }
}

/// Planned PostgreSQL function ready for Lua & Rust code generation.
#[derive(Debug, Clone)]
pub struct FnPlan {
  pub(crate) trigger: Option<Trigger>,
  pub name: String,
  pub file: String,
  pub span: Span,
  pub param_li: Vec<FnParam>,
  pub ret: FnRet,
  pub read_only: bool,
  pub strict: bool,
  pub bounded: bool,
  pub max_limit: u32,
  pub limit_param_li: Vec<usize>,
  pub stream: Option<StreamPlan>,
  pub body: BoundStmt,
}

pub(super) struct PlanCtx<'a> {
  pub catalog: &'a Catalog,
  pub file: &'a str,
  pub param_map: &'a HashMap<&'a str, u32>,
  pub cte_set: &'a HashSet<String>,
  pub outer_alias_set: &'a HashSet<String>,
  pub outer_col_set: &'a HashSet<String>,
}
