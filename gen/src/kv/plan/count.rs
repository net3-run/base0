use std::cmp::Ordering;

use ihash::{HashMap, HashMapExt, HashSet, HashSetExt};

use super::{
  BoundExpr, BoundOrderItem, BoundSelectItem, BoundStmt, FnPlan, PlanCtx,
  fold::{ConstInt, as_const_int},
  param::{matches_col_expr, split_and, split_or},
  scope::{ColScope, Scope, validate_plan_expr_col},
};
use crate::{
  Error, Result,
  kv::schema::{Catalog, IndexDef, PartialPred, TableDef},
  span::Span,
  sql::ast::{BinOp, ConflictAction, Expr, SelectStmt, SqlType, TableRef},
};

/// Canonicalized compile-time SQL literal used in materialized count predicates.
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum CountConst {
  Bool(bool),
  Int(i128),
  UInt(u128),
  Str(String),
}

impl CountConst {
  fn tag(&self) -> u8 {
    match self {
      Self::Bool(_) => 1,
      Self::Int(_) => 2,
      Self::UInt(_) => 3,
      Self::Str(_) => 4,
    }
  }
}

/// Static column predicate baked into a materialized count view definition.
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum CountPred {
  Eq(String, CountConst),
  Ne(String, CountConst),
  Lt(String, CountConst),
  Le(String, CountConst),
  Gt(String, CountConst),
  Ge(String, CountConst),
  IsNull(String),
  IsNotNull(String),
  In(String, Vec<CountConst>),
  NotIn(String, Vec<CountConst>),
}

impl CountPred {
  pub fn col(&self) -> &str {
    match self {
      Self::Eq(c, _)
      | Self::Ne(c, _)
      | Self::Lt(c, _)
      | Self::Le(c, _)
      | Self::Gt(c, _)
      | Self::Ge(c, _)
      | Self::IsNull(c)
      | Self::IsNotNull(c)
      | Self::In(c, _)
      | Self::NotIn(c, _) => c,
    }
  }
}

/// Storage & maintenance strategy for a materialized count view.
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum CountViewKind {
  /// Unfiltered table row count (`HLEN t:<table>` on Valkey, `_cnt_<table>` 16-bucket table on PG).
  TableTotal,
  /// Static-predicate filtered global count (`HGET c:g <view>` on Valkey, `_cnt_<view>` on PG).
  GlobalFiltered,
  /// Keyed count Hash (`c:<view>` + optional `cg:<view>` on Valkey, `_cnt_<view>` on PG).
  GroupHash,
  /// Parameterized range count (`ZLEXCOUNT` on `i:<idx>` / `cz:<view>` on Valkey, 2-level buckets on PG).
  Range { range_col: String },
  /// Refcounted `COUNT(DISTINCT col)` (`cr:<view>` + `c:<view>` / `c:g` on Valkey, `_cnt_ref_<view>` on PG).
  Distinct { distinct_col: String },
}

/// Structural signature used to deduplicate identical materialized count views across functions.
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct CountViewSpec {
  pub table: String,
  pub kind: CountViewKind,
  pub pred_li: Vec<CountPred>,
  pub key_col_li: Vec<String>,
}

impl CountViewSpec {
  /// Deterministic short name keeping generated PG `_cnt_rng_<name>_tg_u` well within 63 bytes.
  pub fn view_name(&self) -> String {
    if matches!(self.kind, CountViewKind::TableTotal) {
      return self.table.clone();
    }
    let tag = match &self.kind {
      CountViewKind::TableTotal => unreachable!(),
      CountViewKind::GlobalFiltered => "gf",
      CountViewKind::GroupHash => "gh",
      CountViewKind::Range { .. } => "rng",
      CountViewKind::Distinct { .. } => "dst",
    };
    let hash = self.canonical_hash();
    let short = &self.table[..self.table.len().min(20)];
    format!("{short}_{tag}_{hash:010x}")
  }

  fn canonical_hash(&self) -> u64 {
    struct Hasher(u64);
    impl Hasher {
      fn bytes(&mut self, li: &[u8]) {
        for &b in li {
          self.0 ^= u64::from(b);
          self.0 = self.0.wrapping_mul(0x0100_0000_01b3);
        }
        self.0 ^= 0xff;
        self.0 = self.0.wrapping_mul(0x0100_0000_01b3);
      }

      fn str(&mut self, s: &str) {
        self.bytes(&(s.len() as u64).to_le_bytes());
        self.bytes(s.as_bytes());
      }

      fn push_const(&mut self, c: &CountConst) {
        self.bytes(&[c.tag()]);
        match c {
          CountConst::Bool(b) => self.bytes(&[u8::from(*b)]),
          CountConst::Int(v) => self.bytes(&v.to_le_bytes()),
          CountConst::UInt(v) => self.bytes(&v.to_le_bytes()),
          CountConst::Str(s) => self.str(s),
        }
      }
    }

    let mut h = Hasher(0xcbf2_9ce4_8422_2325);
    h.str(&self.table);
    match &self.kind {
      CountViewKind::TableTotal => h.bytes(&[1]),
      CountViewKind::GlobalFiltered => h.bytes(&[2]),
      CountViewKind::GroupHash => h.bytes(&[3]),
      CountViewKind::Range { range_col } => {
        h.bytes(&[4]);
        h.str(range_col);
      }
      CountViewKind::Distinct { distinct_col } => {
        h.bytes(&[5]);
        h.str(distinct_col);
      }
    }
    h.bytes(&(self.key_col_li.len() as u64).to_le_bytes());
    for k in &self.key_col_li {
      h.str(k);
    }
    h.bytes(&(self.pred_li.len() as u64).to_le_bytes());
    for p in &self.pred_li {
      match p {
        CountPred::Eq(c, v) => {
          h.bytes(&[10]);
          h.str(c);
          h.push_const(v);
        }
        CountPred::Ne(c, v) => {
          h.bytes(&[11]);
          h.str(c);
          h.push_const(v);
        }
        CountPred::Lt(c, v) => {
          h.bytes(&[12]);
          h.str(c);
          h.push_const(v);
        }
        CountPred::Le(c, v) => {
          h.bytes(&[13]);
          h.str(c);
          h.push_const(v);
        }
        CountPred::Gt(c, v) => {
          h.bytes(&[14]);
          h.str(c);
          h.push_const(v);
        }
        CountPred::Ge(c, v) => {
          h.bytes(&[15]);
          h.str(c);
          h.push_const(v);
        }
        CountPred::IsNull(c) => {
          h.bytes(&[16]);
          h.str(c);
        }
        CountPred::IsNotNull(c) => {
          h.bytes(&[17]);
          h.str(c);
        }
        CountPred::In(c, v_li) => {
          h.bytes(&[18]);
          h.str(c);
          h.bytes(&(v_li.len() as u64).to_le_bytes());
          for v in v_li {
            h.push_const(v);
          }
        }
        CountPred::NotIn(c, v_li) => {
          h.bytes(&[19]);
          h.str(c);
          h.bytes(&(v_li.len() as u64).to_le_bytes());
          for v in v_li {
            h.push_const(v);
          }
        }
      }
    }
    h.0 & 0x00ff_ffff_ffff
  }
}

/// Bundle-wide materialized count view registered in [`Catalog`].
#[derive(Debug, Clone)]
pub struct CountViewDef {
  pub name: String,
  pub table: String,
  pub kind: CountViewKind,
  pub pred_li: Vec<CountPred>,
  pub key_col_li: Vec<String>,
  /// True when any `GROUP BY` query includes nullable key columns (needs null bucket encoding).
  pub include_null_key: bool,
  /// True when any `GROUP BY` query binds a strict prefix of `key_col_li` (needs `cg:<view>` ZSet).
  pub need_group_zset: bool,
  /// Existing DDL index reused by a `Range` view instead of creating a duplicate `cz:<view>` ZSet.
  pub reuse_index_idx: Option<usize>,
}

impl CountViewDef {
  #[inline]
  pub fn spec(&self) -> CountViewSpec {
    CountViewSpec {
      table: self.table.clone(),
      kind: self.kind.clone(),
      pred_li: self.pred_li.clone(),
      key_col_li: self.key_col_li.clone(),
    }
  }

  /// Collect every table column whose mutation affects this materialized count view.
  pub fn referenced_cols(&self) -> HashSet<&str> {
    let mut set = HashSet::new();
    for p in &self.pred_li {
      set.insert(p.col());
    }
    for k in &self.key_col_li {
      set.insert(k.as_str());
    }
    match &self.kind {
      CountViewKind::Range { range_col } => {
        set.insert(range_col.as_str());
      }
      CountViewKind::Distinct { distinct_col } => {
        set.insert(distinct_col.as_str());
      }
      CountViewKind::TableTotal | CountViewKind::GlobalFiltered | CountViewKind::GroupHash => {}
    }
    set
  }
}

/// Range boundary on a parameterized count lookup.
#[derive(Debug, Clone)]
pub struct RangeBound {
  pub expr: BoundExpr<BoundStmt>,
  pub inclusive: bool,
}

/// Lookup strategy against a single materialized count view.
#[derive(Debug, Clone)]
pub enum CountLookupKind {
  Total,
  Global,
  Eq(Vec<(String, BoundExpr<BoundStmt>)>),
  In {
    eq_li: Vec<(String, BoundExpr<BoundStmt>)>,
    in_col: String,
    in_expr_li: Vec<BoundExpr<BoundStmt>>,
  },
  Range {
    eq_li: Vec<(String, BoundExpr<BoundStmt>)>,
    range_col: String,
    lower: Option<RangeBound>,
    upper: Option<RangeBound>,
  },
}

/// Bound lookup node resolved against a specific [`CountViewDef`] index.
#[derive(Debug, Clone)]
pub struct CountLookup {
  pub view_spec: CountViewSpec,
  pub view_idx: usize,
  pub guard_li: Vec<BoundExpr<BoundStmt>>,
  pub kind: CountLookupKind,
}

/// Composition of one or more lookups answering an ungrouped `SELECT count(...)`.
#[derive(Debug, Clone)]
pub enum CountCombine {
  Zero,
  Single(Box<CountLookup>),
  Sum(Vec<CountLookup>),
  InclExcl {
    a: Box<CountLookup>,
    b: Box<CountLookup>,
    ab: Box<CountLookup>,
  },
}

/// Projection item inside a `GROUP BY` count query.
#[derive(Debug, Clone)]
pub enum CountGroupProj {
  KeyCol {
    col: String,
    key_pos: usize,
    not_null: bool,
  },
  CountAll {
    cast_ty: Option<SqlType>,
  },
  CountZero {
    cast_ty: Option<SqlType>,
  },
  CountSubView {
    cast_ty: Option<SqlType>,
    view_spec: CountViewSpec,
    view_idx: usize,
  },
}

/// Resolved `ORDER BY` term for a `GROUP BY` count query.
#[derive(Debug, Clone)]
pub struct GroupOrderItem {
  pub target: GroupOrderTarget,
  pub asc: bool,
  pub nulls_first: bool,
}

#[derive(Debug, Clone, Copy)]
pub enum GroupOrderTarget {
  KeyCol { key_pos: usize },
  ProjCount { proj_idx: usize },
}

/// Materialized execution plan for a physical-table `SELECT count(...)` query.
#[derive(Debug, Clone)]
pub enum CountQueryPlan {
  Scalar {
    cast_ty: Option<SqlType>,
    expr: Box<CountCombine>,
  },
  Grouped {
    view_spec: CountViewSpec,
    view_idx: usize,
    include_null_key: bool,
    need_group_zset: bool,
    eq_bind_li: Vec<(String, BoundExpr<BoundStmt>)>,
    proj_li: Vec<CountGroupProj>,
    order_li: Vec<GroupOrderItem>,
  },
}

#[derive(Clone, Copy)]
enum CountTarget<'a> {
  Star,
  Col(&'a str, bool),
  Distinct(&'a str, bool),
  Null,
}

pub(super) struct CountPlanInput<'a> {
  pub ctx: &'a PlanCtx<'a>,
  pub sel: &'a SelectStmt,
  pub tbl: &'a TableDef,
  pub proj_li: &'a [BoundSelectItem<BoundStmt>],
  pub pred_li: &'a [BoundExpr<BoundStmt>],
  pub group_by_li: &'a [BoundExpr<BoundStmt>],
  pub order_li: &'a [BoundOrderItem<BoundStmt>],
  pub const_empty: bool,
}

/// Inspect a single-table `SELECT` (non-CTE) and build a [`CountQueryPlan`] if it computes `count(...)`.
/// Returns `Ok(None)` only for non-count queries (and returns `Err` for unsupported/multi-table counts).
pub(super) fn try_plan_count_select(
  ctx: &PlanCtx<'_>,
  sel: &SelectStmt,
  proj_li: &[BoundSelectItem<BoundStmt>],
  pred_li: &[BoundExpr<BoundStmt>],
  group_by_li: &[BoundExpr<BoundStmt>],
  order_li: &[BoundOrderItem<BoundStmt>],
  const_empty: bool,
) -> Result<Option<(CountQueryPlan, bool)>> {
  let has_count_proj = proj_li.iter().any(|p| unwrap_count_expr(&p.expr).is_some());
  if !has_count_proj {
    if group_by_li.is_empty() {
      return Ok(None);
    }
    return Err(Error::plan(
      ctx.file,
      sel.span,
      "GROUP BY is only supported in SELECT count(...) queries",
    ));
  }
  if sel.from_li.len() != 1 {
    return Err(Error::plan(
      ctx.file,
      sel.span,
      "SELECT count(...) with JOIN / multiple tables is unsupported (only single-table counts can be materialized)",
    ));
  }
  let table_ref = &sel.from_li[0];
  let Some(tbl) = ctx.catalog.table(&table_ref.name) else {
    return Err(Error::plan(
      ctx.file,
      sel.span,
      format!("unknown table: {}", table_ref.name),
    ));
  };

  let input = CountPlanInput {
    ctx,
    sel,
    tbl,
    proj_li,
    pred_li,
    group_by_li,
    order_li,
    const_empty,
  };
  validate_count_cols(&input, table_ref)?;
  let alias = table_ref.alias.as_deref().unwrap_or(&table_ref.name);
  let mut unique_col_owner = HashMap::with_capacity(tbl.col_li.len());
  for col in &tbl.col_li {
    unique_col_owner.insert(col.name.clone(), alias.to_owned());
  }
  let empty_set = HashSet::new();
  let cs = ColScope {
    catalog: ctx.catalog,
    tbl,
    alias,
    is_only_ref: true,
    unique_col_owner: &unique_col_owner,
    ambiguous_col_set: &empty_set,
    outer_col_set: ctx.outer_col_set,
  };

  if !group_by_li.is_empty() {
    let (plan, empty) = plan_grouped_count(&input, &cs)?;
    return Ok(Some((plan, empty)));
  }

  if proj_li.len() != 1 {
    return Err(Error::plan(
      ctx.file,
      sel.span,
      "ungrouped SELECT count(...) requires a single projection or GROUP BY",
    ));
  }
  let Some((arg, is_distinct, cast_ty)) = unwrap_count_expr(&proj_li[0].expr) else {
    return Ok(None);
  };
  let target = resolve_count_target(ctx, tbl, &cs, arg, is_distinct, sel.span)?;

  if const_empty || matches!(target, CountTarget::Null) {
    return Ok(Some((
      CountQueryPlan::Scalar {
        cast_ty,
        expr: Box::new(CountCombine::Zero),
      },
      false,
    )));
  }

  let combine = plan_scalar_combine(&input, &cs, target)?;
  Ok(Some((
    CountQueryPlan::Scalar {
      cast_ty,
      expr: Box::new(combine),
    },
    false,
  )))
}

fn validate_count_cols(input: &CountPlanInput<'_>, table_ref: &TableRef) -> Result<()> {
  let ctx = input.ctx;
  let tbl = input.tbl;
  let proj_li = input.proj_li;
  let pred_li = input.pred_li;
  let group_by_li = input.group_by_li;
  let order_li = input.order_li;
  let span = input.sel.span;
  let remaining = [(table_ref, tbl)];
  let ambiguous_col_set = HashSet::new();
  let mut bound_alias_set = ctx.cte_set.clone();
  bound_alias_set.extend(ctx.outer_alias_set.iter().cloned());
  let top_scope = Scope::new(ctx.catalog);

  let check_expr = |ex: &BoundExpr<BoundStmt>| {
    validate_plan_expr_col(
      ex,
      &top_scope,
      &remaining,
      &ambiguous_col_set,
      &bound_alias_set,
      ctx.outer_col_set,
    )
    .map_err(|msg| Error::plan(ctx.file, span, msg))
  };

  for p in proj_li {
    if !matches!(&p.expr, Expr::Call { name, arg_li } if name == "count" && arg_li.len() == 1 && matches!(&arg_li[0], Expr::Col { name: c, .. } if c == "*"))
    {
      // Skip bare `*` inside count(*), validate everything else.
      if let Some((arg, ..)) = unwrap_count_expr(&p.expr) {
        if !matches!(arg, Expr::Col { qualifier: None, name } if name == "*") {
          check_expr(arg)?;
        }
      } else {
        check_expr(&p.expr)?;
      }
    }
  }
  for p in pred_li {
    check_expr(p)?;
  }
  for g in group_by_li {
    check_expr(g)?;
  }
  for o in order_li {
    // Skip alias reference (`ORDER BY c`) if it matches a projection alias.
    if let Expr::Col {
      qualifier: None,
      name,
    } = &o.expr
      && proj_li
        .iter()
        .any(|p| p.alias.as_deref() == Some(name.as_str()))
    {
      continue;
    }
    if let Some((arg, ..)) = unwrap_count_expr(&o.expr) {
      if !matches!(arg, Expr::Col { qualifier: None, name } if name == "*") {
        check_expr(arg)?;
      }
      continue;
    }
    check_expr(&o.expr)?;
  }
  Ok(())
}

/// Unwrap optional `::type` casts around `count(expr)` or `count(DISTINCT expr)`.
pub(crate) fn unwrap_count_expr(
  expr: &BoundExpr<BoundStmt>,
) -> Option<(&BoundExpr<BoundStmt>, bool, Option<SqlType>)> {
  let mut outer_ty = None;
  let mut cur = expr;
  while let Expr::Cast { expr: inner, ty } = cur {
    if outer_ty.is_none() {
      outer_ty = Some(*ty);
    }
    cur = inner;
  }
  match cur {
    Expr::CountDistinct(arg) => Some((arg.as_ref(), true, outer_ty)),
    Expr::Call { name, arg_li } if name == "count" && arg_li.len() == 1 => {
      Some((&arg_li[0], false, outer_ty))
    }
    _ => None,
  }
}

fn resolve_count_target<'a>(
  ctx: &PlanCtx<'_>,
  tbl: &'a TableDef,
  cs: &ColScope<'_>,
  arg: &'a BoundExpr<BoundStmt>,
  is_distinct: bool,
  span: Span,
) -> Result<CountTarget<'a>> {
  let mut cur = arg;
  while let Expr::Cast { expr, .. } = cur {
    cur = expr;
  }
  match cur {
    Expr::Col { qualifier, name } if qualifier.is_none() && name == "*" && !is_distinct => {
      Ok(CountTarget::Star)
    }
    Expr::Null => Ok(CountTarget::Null),
    _ => {
      if let Some(col_name) = matches_col_expr(cur, cs)
        && let Some(col) = tbl.col(col_name)
      {
        if is_distinct {
          return Ok(CountTarget::Distinct(col.name.as_str(), col.not_null));
        }
        return Ok(CountTarget::Col(col.name.as_str(), col.not_null));
      }
      if !is_distinct && !expr_mentions_table(cur, cs) && expr_is_non_null_const_simple(cur) {
        return Ok(CountTarget::Star);
      }
      Err(Error::plan(
        ctx.file,
        span,
        "count(...) argument on a physical table must be `*`, a table column, or NULL",
      ))
    }
  }
}

fn expr_is_non_null_const_simple(expr: &BoundExpr<BoundStmt>) -> bool {
  match expr {
    Expr::Int(_) | Expr::Str(_) | Expr::Bool(_) | Expr::NowEpoch => true,
    Expr::Neg(e) => expr_is_non_null_const_simple(e),
    Expr::Cast { expr: e, ty } => *ty != SqlType::Inet && expr_is_non_null_const_simple(e),
    _ => false,
  }
}

fn expr_mentions_table(expr: &BoundExpr<BoundStmt>, cs: &ColScope<'_>) -> bool {
  match expr {
    Expr::Col { qualifier, name } => match qualifier.as_deref() {
      Some(q) => q == cs.alias,
      None => cs.tbl.col(name).is_some(),
    },
    Expr::Neg(e)
    | Expr::Not(e)
    | Expr::Cast { expr: e, .. }
    | Expr::IsNull { expr: e, .. }
    | Expr::CountDistinct(e) => expr_mentions_table(e, cs),
    Expr::Binary { lhs, rhs, .. } => expr_mentions_table(lhs, cs) || expr_mentions_table(rhs, cs),
    Expr::In { expr: e, list, .. } => {
      expr_mentions_table(e, cs) || list.iter().any(|x| expr_mentions_table(x, cs))
    }
    Expr::Call { arg_li, .. } | Expr::Tuple(arg_li) => {
      arg_li.iter().any(|x| expr_mentions_table(x, cs))
    }
    Expr::Subquery(_) | Expr::Exists(_) => true,
    _ => false,
  }
}

/// Collapse `col = e1 OR col = e2 OR ...` (all equalities on the exact same column) into `Expr::In`.
fn try_collapse_or_to_in(
  expr: &BoundExpr<BoundStmt>,
  cs: &ColScope<'_>,
) -> Option<BoundExpr<BoundStmt>> {
  let mut branch_li = Vec::new();
  split_or(expr, &mut branch_li);
  if branch_li.len() < 2 {
    return None;
  }
  let mut target_col: Option<&str> = None;
  let mut val_li = Vec::with_capacity(branch_li.len());
  for b in branch_li {
    let Expr::Binary {
      op: BinOp::Eq,
      lhs,
      rhs,
    } = b
    else {
      return None;
    };
    let (col, val) = if let Some(c) = matches_col_expr(lhs, cs)
      && !expr_mentions_table(rhs, cs)
    {
      (c, rhs.as_ref())
    } else if let Some(c) = matches_col_expr(rhs, cs)
      && !expr_mentions_table(lhs, cs)
    {
      (c, lhs.as_ref())
    } else {
      return None;
    };
    match target_col {
      None => target_col = Some(col),
      Some(prev) if prev != col => return None,
      _ => {}
    }
    val_li.push(val.clone());
  }
  let col_name = target_col?;
  Some(Expr::In {
    expr: Box::new(Expr::Col {
      qualifier: Some(cs.alias.to_owned()),
      name: col_name.to_owned(),
    }),
    list: val_li,
    negated: false,
  })
}

fn plan_scalar_combine(
  input: &CountPlanInput<'_>,
  cs: &ColScope<'_>,
  target: CountTarget<'_>,
) -> Result<CountCombine> {
  let mut base_li = Vec::with_capacity(input.pred_li.len());
  let mut or_pair: Option<(&BoundExpr<BoundStmt>, &BoundExpr<BoundStmt>)> = None;

  let mut normalized = Vec::with_capacity(input.pred_li.len());
  for p in input.pred_li {
    if matches!(p, Expr::Binary { op: BinOp::Or, .. }) {
      if let Some(in_expr) = try_collapse_or_to_in(p, cs) {
        normalized.push(in_expr);
        continue;
      }
      if or_pair.is_some() {
        return Err(Error::plan(
          input.ctx.file,
          input.sel.span,
          "SELECT count(...) supports at most one non-collapsible OR disjunction",
        ));
      }
      normalized.push(p.clone());
    } else {
      normalized.push(p.clone());
    }
  }

  for p in &normalized {
    if let Expr::Binary {
      op: BinOp::Or,
      lhs,
      rhs,
    } = p
    {
      if or_pair.is_some() {
        return Err(Error::plan(
          input.ctx.file,
          input.sel.span,
          "SELECT count(...) supports at most one non-collapsible OR disjunction",
        ));
      }
      if matches!(lhs.as_ref(), Expr::Binary { op: BinOp::Or, .. })
        || matches!(rhs.as_ref(), Expr::Binary { op: BinOp::Or, .. })
      {
        return Err(Error::plan(
          input.ctx.file,
          input.sel.span,
          "SELECT count(...) supports at most a 2-way OR (unless comparing the same column with =)",
        ));
      }
      or_pair = Some((lhs.as_ref(), rhs.as_ref()));
    } else {
      base_li.push(p.clone());
    }
  }

  if let Some((lhs, rhs)) = or_pair {
    if matches!(target, CountTarget::Distinct(..)) {
      return Err(Error::plan(
        input.ctx.file,
        input.sel.span,
        "COUNT(DISTINCT ...) does not support multi-branch OR predicates",
      ));
    }
    let mut br_a = base_li.clone();
    split_and(lhs.clone(), &mut br_a);
    let mut br_b = base_li;
    split_and(rhs.clone(), &mut br_b);

    let mut br_ab = br_a.clone();
    br_ab.extend(br_b.iter().cloned());

    let plan_a = plan_conjunction(input, cs, &br_a, target)?;
    let plan_b = plan_conjunction(input, cs, &br_b, target)?;
    let plan_ab = plan_conjunction(input, cs, &br_ab, target)?;

    return Ok(match (plan_a, plan_b, plan_ab) {
      (None, None, _) => CountCombine::Zero,
      (Some(a), None, _) => CountCombine::Single(Box::new(a)),
      (None, Some(b), _) => CountCombine::Single(Box::new(b)),
      (Some(a), Some(b), None) => CountCombine::Sum(vec![a, b]),
      (Some(a), Some(b), Some(ab)) => CountCombine::InclExcl {
        a: Box::new(a),
        b: Box::new(b),
        ab: Box::new(ab),
      },
    });
  }

  Ok(match plan_conjunction(input, cs, &base_li, target)? {
    None => CountCombine::Zero,
    Some(lk) => CountCombine::Single(Box::new(lk)),
  })
}

#[derive(Default)]
struct ConjunctionFacts {
  pred_li: Vec<CountPred>,
  eq_li: Vec<(String, BoundExpr<BoundStmt>)>,
  in_cond: Option<(String, Vec<BoundExpr<BoundStmt>>)>,
  range_col: Option<String>,
  lower: Option<RangeBound>,
  upper: Option<RangeBound>,
  guard_li: Vec<BoundExpr<BoundStmt>>,
  static_empty: bool,
}

fn extract_const(
  expr: &BoundExpr<BoundStmt>,
  ty: SqlType,
  file: &str,
  span: Span,
) -> Result<Option<CountConst>> {
  let mut cur = expr;
  while let Expr::Cast { expr: inner, .. } = cur {
    cur = inner;
  }
  match ty {
    SqlType::Bool => match cur {
      Expr::Bool(b) => Ok(Some(CountConst::Bool(*b))),
      _ => Ok(None),
    },
    SqlType::Text | SqlType::Bytea => match cur {
      Expr::Str(s) => Ok(Some(CountConst::Str(s.clone()))),
      _ => Ok(None),
    },
    SqlType::Inet => match cur {
      Expr::Str(s) if !s.is_empty() => Ok(Some(CountConst::Str(s.clone()))),
      _ => Ok(None),
    },
    SqlType::U8 | SqlType::U32 | SqlType::U64 | SqlType::U128 => {
      let Some((ci, _)) = as_const_int(expr) else {
        return Ok(None);
      };
      let v = match ci {
        ConstInt::NonNeg(v) => v,
        ConstInt::Neg(_) => {
          return Err(Error::plan(
            file,
            span,
            format!("negative constant {ci} compared to unsigned column {ty:?}"),
          ));
        }
      };
      let max = match ty {
        SqlType::U8 => u128::from(u8::MAX),
        SqlType::U32 => u128::from(u32::MAX),
        SqlType::U64 => u128::from(u64::MAX),
        SqlType::U128 => u128::MAX,
        _ => unreachable!(),
      };
      if v > max {
        return Err(Error::plan(
          file,
          span,
          format!("integer constant {v} out of range for {ty:?}"),
        ));
      }
      Ok(Some(CountConst::UInt(v)))
    }
    SqlType::I64 | SqlType::I128 => {
      let Some((ci, _)) = as_const_int(expr) else {
        return Ok(None);
      };
      let Some(v) = ci.as_i128() else {
        return Err(Error::plan(
          file,
          span,
          format!("integer constant {ci} out of range for {ty:?}"),
        ));
      };
      if ty == SqlType::I64 && !(i128::from(i64::MIN)..=i128::from(i64::MAX)).contains(&v) {
        return Err(Error::plan(
          file,
          span,
          format!("integer constant {v} out of range for I64"),
        ));
      }
      Ok(Some(CountConst::Int(v)))
    }
  }
}

#[inline]
fn is_sql_null_lit(expr: &BoundExpr<BoundStmt>, ty: SqlType) -> bool {
  let mut cur = expr;
  while let Expr::Cast { expr: inner, .. } = cur {
    cur = inner;
  }
  matches!(cur, Expr::Null) || (ty == SqlType::Inet && matches!(cur, Expr::Str(s) if s.is_empty()))
}

#[inline]
const fn flip_bin_op(op: BinOp) -> BinOp {
  match op {
    BinOp::Lt => BinOp::Gt,
    BinOp::Le => BinOp::Ge,
    BinOp::Gt => BinOp::Lt,
    BinOp::Ge => BinOp::Le,
    other => other,
  }
}

fn expr_has_subquery_or_col_cmp(expr: &BoundExpr<BoundStmt>) -> bool {
  match expr {
    Expr::Subquery(_) | Expr::Exists(_) => true,
    Expr::Neg(e) | Expr::Not(e) | Expr::Cast { expr: e, .. } | Expr::IsNull { expr: e, .. } => {
      expr_has_subquery_or_col_cmp(e)
    }
    Expr::Binary { lhs, rhs, .. } => {
      expr_has_subquery_or_col_cmp(lhs) || expr_has_subquery_or_col_cmp(rhs)
    }
    Expr::In { expr: e, list, .. } => {
      expr_has_subquery_or_col_cmp(e) || list.iter().any(expr_has_subquery_or_col_cmp)
    }
    Expr::Call { arg_li, .. } | Expr::Tuple(arg_li) => {
      arg_li.iter().any(expr_has_subquery_or_col_cmp)
    }
    Expr::CountDistinct(_) => true,
    _ => false,
  }
}

fn analyze_conjunction(
  input: &CountPlanInput<'_>,
  cs: &ColScope<'_>,
  conjunct_li: &[BoundExpr<BoundStmt>],
) -> Result<ConjunctionFacts> {
  let mut facts = ConjunctionFacts::default();
  let file = input.ctx.file;
  let span = input.sel.span;

  for expr in conjunct_li {
    if expr_has_subquery_or_col_cmp(expr) {
      return Err(Error::plan(
        file,
        span,
        "SELECT count(...) WHERE predicates do not support subqueries or EXISTS",
      ));
    }
    if !expr_mentions_table(expr, cs) {
      match expr {
        Expr::Bool(true) => continue,
        Expr::Bool(false) | Expr::Null => {
          facts.static_empty = true;
          return Ok(facts);
        }
        _ => {
          facts.guard_li.push(expr.clone());
          continue;
        }
      }
    }

    match expr {
      Expr::Col { .. } => {
        let Some(col_name) = matches_col_expr(expr, cs) else {
          return Err(Error::plan(
            file,
            span,
            "unsupported column predicate in count(...)",
          ));
        };
        let col = cs.tbl.col(col_name).expect("validated col");
        if col.ty != SqlType::Bool {
          return Err(Error::plan(
            file,
            span,
            format!("non-boolean column {col_name} cannot be used directly as predicate"),
          ));
        }
        facts
          .pred_li
          .push(CountPred::Eq(col_name.to_owned(), CountConst::Bool(true)));
      }
      Expr::Not(inner) => {
        if let Some(col_name) = matches_col_expr(inner, cs) {
          let col = cs.tbl.col(col_name).expect("validated col");
          if col.ty == SqlType::Bool {
            facts
              .pred_li
              .push(CountPred::Eq(col_name.to_owned(), CountConst::Bool(false)));
            continue;
          }
        }
        return Err(Error::plan(
          file,
          span,
          "unsupported NOT predicate in materialized count(...)",
        ));
      }
      Expr::IsNull {
        expr: target,
        negated,
      } => {
        let Some(col_name) = matches_col_expr(target, cs) else {
          return Err(Error::plan(
            file,
            span,
            "IS [NOT] NULL in count(...) must target a single table column",
          ));
        };
        let col = cs.tbl.col(col_name).expect("validated col");
        if *negated {
          if !col.not_null {
            facts
              .pred_li
              .push(CountPred::IsNotNull(col_name.to_owned()));
          }
        } else if col.not_null {
          facts.static_empty = true;
          return Ok(facts);
        } else {
          facts.pred_li.push(CountPred::IsNull(col_name.to_owned()));
        }
      }
      Expr::In {
        expr: target,
        list,
        negated,
      } => {
        let Some(col_name) = matches_col_expr(target, cs) else {
          return Err(Error::plan(
            file,
            span,
            "[NOT] IN in count(...) must target a single table column",
          ));
        };
        let col = cs.tbl.col(col_name).expect("validated col");
        if *negated && list.iter().any(|x| is_sql_null_lit(x, col.ty)) {
          facts.static_empty = true;
          return Ok(facts);
        }
        let filtered_li: Vec<&BoundExpr<BoundStmt>> = list
          .iter()
          .filter(|x| !is_sql_null_lit(x, col.ty))
          .collect();
        if filtered_li.is_empty() {
          if !*negated {
            facts.static_empty = true;
            return Ok(facts);
          }
          if !col.not_null {
            facts
              .pred_li
              .push(CountPred::IsNotNull(col_name.to_owned()));
          }
          continue;
        }
        if filtered_li.iter().any(|x| expr_mentions_table(x, cs)) {
          return Err(Error::plan(
            file,
            span,
            "count(...) IN list items cannot reference table columns",
          ));
        }

        let mut const_li = Vec::with_capacity(filtered_li.len());
        let mut all_const = true;
        for item in &filtered_li {
          if let Some(cv) = extract_const(item, col.ty, file, span)? {
            const_li.push(cv);
          } else {
            all_const = false;
            break;
          }
        }
        if all_const {
          const_li.sort();
          const_li.dedup();
          if *negated {
            facts
              .pred_li
              .push(CountPred::NotIn(col_name.to_owned(), const_li));
          } else if const_li.len() == 1 {
            facts.pred_li.push(CountPred::Eq(
              col_name.to_owned(),
              const_li.into_iter().next().expect("single item"),
            ));
          } else {
            facts
              .pred_li
              .push(CountPred::In(col_name.to_owned(), const_li));
          }
        } else if *negated {
          return Err(Error::plan(
            file,
            span,
            "parameterized NOT IN (...) is unsupported in materialized count(...)",
          ));
        } else if facts.in_cond.is_some() {
          return Err(Error::plan(
            file,
            span,
            "materialized count(...) supports at most one parameterized IN (...) column per branch",
          ));
        } else {
          facts.in_cond = Some((
            col_name.to_owned(),
            filtered_li.into_iter().cloned().collect(),
          ));
        }
      }
      Expr::Binary {
        op: op @ (BinOp::Eq | BinOp::Ne | BinOp::Lt | BinOp::Le | BinOp::Gt | BinOp::Ge),
        lhs,
        rhs,
      } => {
        let (col_name, eff_op, rhs_expr) = if let Some(c) = matches_col_expr(lhs, cs)
          && !expr_mentions_table(rhs, cs)
        {
          (c, *op, rhs.as_ref())
        } else if let Some(c) = matches_col_expr(rhs, cs)
          && !expr_mentions_table(lhs, cs)
        {
          (c, flip_bin_op(*op), lhs.as_ref())
        } else {
          return Err(Error::plan(
            file,
            span,
            "count(...) predicates must compare a table column against a parameter or literal",
          ));
        };
        let col = cs.tbl.col(col_name).expect("validated col");
        if is_sql_null_lit(rhs_expr, col.ty) {
          facts.static_empty = true;
          return Ok(facts);
        }
        if let Some(cv) = extract_const(rhs_expr, col.ty, file, span)? {
          let pred = match eff_op {
            BinOp::Eq => CountPred::Eq(col_name.to_owned(), cv),
            BinOp::Ne => CountPred::Ne(col_name.to_owned(), cv),
            BinOp::Lt => CountPred::Lt(col_name.to_owned(), cv),
            BinOp::Le => CountPred::Le(col_name.to_owned(), cv),
            BinOp::Gt => CountPred::Gt(col_name.to_owned(), cv),
            BinOp::Ge => CountPred::Ge(col_name.to_owned(), cv),
            _ => unreachable!(),
          };
          facts.pred_li.push(pred);
          continue;
        }
        match eff_op {
          BinOp::Eq => {
            if let Some(prev) = facts.eq_li.iter().find(|(c, _)| c == col_name) {
              return Err(Error::plan(
                file,
                span,
                format!(
                  "duplicate parameterized equality predicate on column {}",
                  prev.0
                ),
              ));
            }
            facts.eq_li.push((col_name.to_owned(), rhs_expr.clone()));
          }
          BinOp::Lt | BinOp::Le | BinOp::Gt | BinOp::Ge => {
            if col.ty == SqlType::Bool || col.ty == SqlType::Bytea || col.ty == SqlType::Inet {
              return Err(Error::plan(
                file,
                span,
                format!(
                  "parameterized range predicate on column {col_name} ({:?}) is unsupported",
                  col.ty
                ),
              ));
            }
            if let Some(prev) = &facts.range_col
              && prev != col_name
            {
              return Err(Error::plan(
                file,
                span,
                "materialized count(...) supports at most one parameterized range column per branch",
              ));
            }
            facts.range_col = Some(col_name.to_owned());
            let inclusive = matches!(eff_op, BinOp::Le | BinOp::Ge);
            let is_lower = matches!(eff_op, BinOp::Gt | BinOp::Ge);
            let slot = if is_lower {
              &mut facts.lower
            } else {
              &mut facts.upper
            };
            if slot.is_some() {
              return Err(Error::plan(
                file,
                span,
                format!(
                  "duplicate dynamic {} bound on column {col_name}",
                  if is_lower { "lower" } else { "upper" }
                ),
              ));
            }
            *slot = Some(RangeBound {
              expr: rhs_expr.clone(),
              inclusive,
            });
          }
          BinOp::Ne => {
            return Err(Error::plan(
              file,
              span,
              format!(
                "parameterized `<>` predicate on column {col_name} is unsupported in materialized count(...)"
              ),
            ));
          }
          _ => unreachable!(),
        }
      }
      _ => {
        return Err(Error::plan(
          file,
          span,
          "unsupported WHERE predicate form in materialized SELECT count(...)",
        ));
      }
    }
  }

  Ok(facts)
}

fn canonicalize_pred_li(tbl: &TableDef, pred_li: Vec<CountPred>) -> (Vec<CountPred>, bool) {
  let mut out = pred_li;
  out.retain(|p| !matches!(p, CountPred::IsNotNull(c) if tbl.col(c).is_some_and(|d| d.not_null)));
  out.sort();
  out.dedup();
  let empty = pred_li_is_empty(tbl, &out);
  (out, empty)
}

#[derive(Default)]
struct DomainState {
  is_null: bool,
  is_not_null: bool,
  eq: Option<CountConst>,
  ne_li: Vec<CountConst>,
  in_li: Option<Vec<CountConst>>,
  not_in_li: Vec<CountConst>,
  lower: Option<(CountConst, bool)>,
  upper: Option<(CountConst, bool)>,
}

fn const_satisfies_domain(v: &CountConst, st: &DomainState) -> bool {
  if let Some(ev) = &st.eq
    && ev != v
  {
    return false;
  }
  if st.ne_li.contains(v) || st.not_in_li.contains(v) {
    return false;
  }
  if let Some(in_li) = &st.in_li
    && !in_li.contains(v)
  {
    return false;
  }
  if let Some((lo, inc)) = &st.lower {
    let ok = if *inc { v >= lo } else { v > lo };
    if !ok {
      return false;
    }
  }
  if let Some((hi, inc)) = &st.upper {
    let ok = if *inc { v <= hi } else { v < hi };
    if !ok {
      return false;
    }
  }
  true
}

/// Static interval/domain satisfiability check across normalized predicates.
fn pred_li_is_empty(tbl: &TableDef, pred_li: &[CountPred]) -> bool {
  let mut map: HashMap<&str, DomainState> = HashMap::new();
  for p in pred_li {
    let st = map.entry(p.col()).or_default();
    match p {
      CountPred::IsNull(_) => st.is_null = true,
      CountPred::IsNotNull(_) => st.is_not_null = true,
      CountPred::Eq(_, v) => {
        if let Some(prev) = &st.eq {
          if prev != v {
            return true;
          }
        } else {
          st.eq = Some(v.clone());
        }
        st.is_not_null = true;
      }
      CountPred::Ne(_, v) => {
        st.ne_li.push(v.clone());
        st.is_not_null = true;
      }
      CountPred::In(_, v_li) => {
        st.is_not_null = true;
        if v_li.is_empty() {
          return true;
        }
        if let Some(prev) = &mut st.in_li {
          prev.retain(|x| v_li.contains(x));
          if prev.is_empty() {
            return true;
          }
        } else {
          st.in_li = Some(v_li.clone());
        }
      }
      CountPred::NotIn(_, v_li) => {
        st.not_in_li.extend(v_li.iter().cloned());
        st.is_not_null = true;
      }
      CountPred::Lt(_, v) => {
        st.is_not_null = true;
        tighten_upper(&mut st.upper, v, false);
      }
      CountPred::Le(_, v) => {
        st.is_not_null = true;
        tighten_upper(&mut st.upper, v, true);
      }
      CountPred::Gt(_, v) => {
        st.is_not_null = true;
        tighten_lower(&mut st.lower, v, false);
      }
      CountPred::Ge(_, v) => {
        st.is_not_null = true;
        tighten_lower(&mut st.lower, v, true);
      }
    }
  }

  for (col_name, st) in &map {
    if st.is_null && (st.is_not_null || tbl.col(col_name).is_some_and(|c| c.not_null)) {
      return true;
    }
    if let (Some((lo, lo_inc)), Some((hi, hi_inc))) = (&st.lower, &st.upper) {
      match lo.cmp(hi) {
        Ordering::Greater => return true,
        Ordering::Equal if !lo_inc || !hi_inc => return true,
        _ => {}
      }
    }
    if let Some(ev) = &st.eq
      && !const_satisfies_domain(ev, st)
    {
      return true;
    }
    if let Some(in_li) = &st.in_li
      && !in_li.iter().any(|v| const_satisfies_domain(v, st))
    {
      return true;
    }
    if tbl.col(col_name).is_some_and(|c| c.ty == SqlType::Bool)
      && st.is_not_null
      && !st.is_null
      && !const_satisfies_domain(&CountConst::Bool(false), st)
      && !const_satisfies_domain(&CountConst::Bool(true), st)
    {
      return true;
    }
  }
  false
}

fn tighten_lower(slot: &mut Option<(CountConst, bool)>, val: &CountConst, inc: bool) {
  match slot {
    None => *slot = Some((val.clone(), inc)),
    Some((prev_v, prev_inc)) => match val.cmp(prev_v) {
      Ordering::Greater => *slot = Some((val.clone(), inc)),
      Ordering::Equal if !inc => *prev_inc = false,
      _ => {}
    },
  }
}

fn tighten_upper(slot: &mut Option<(CountConst, bool)>, val: &CountConst, inc: bool) {
  match slot {
    None => *slot = Some((val.clone(), inc)),
    Some((prev_v, prev_inc)) => match val.cmp(prev_v) {
      Ordering::Less => *slot = Some((val.clone(), inc)),
      Ordering::Equal if !inc => *prev_inc = false,
      _ => {}
    },
  }
}

/// Check if an existing `UNIQUE` constraint (or PK) makes `distinct_col` guaranteed unique per row group.
fn can_downgrade_distinct(
  tbl: &TableDef,
  distinct_col: &str,
  group_cols: &[&str],
  eq_cols: &[&str],
  pred_li: &[CountPred],
) -> bool {
  if distinct_col == tbl.pk_col {
    return true;
  }
  let mut fixed_non_null: HashSet<&str> = HashSet::new();
  fixed_non_null.insert(distinct_col);
  for &c in eq_cols {
    fixed_non_null.insert(c);
  }
  for p in pred_li {
    if !matches!(p, CountPred::IsNull(_)) {
      fixed_non_null.insert(p.col());
    }
  }

  for idx in &tbl.index_li {
    if !idx.unique {
      continue;
    }
    let cols_covered = idx.key_li.iter().all(|k| {
      let kn = k.name.as_str();
      kn == distinct_col
        || eq_cols.contains(&kn)
        || (group_cols.contains(&kn)
          && (tbl.col(kn).is_some_and(|c| c.not_null) || fixed_non_null.contains(kn)))
    });
    if !cols_covered {
      continue;
    }
    if partial_implied_by_preds(tbl, idx.partial.as_ref(), pred_li, &fixed_non_null) {
      return true;
    }
  }
  false
}

fn partial_implied_by_preds(
  tbl: &TableDef,
  partial: Option<&PartialPred>,
  pred_li: &[CountPred],
  non_null_set: &HashSet<&str>,
) -> bool {
  let Some(pred) = partial else {
    return true;
  };
  match pred {
    PartialPred::NotNull(c) => {
      tbl.col(c).is_some_and(|col| col.not_null) || non_null_set.contains(c.as_str())
    }
    PartialPred::GtZero(c) => pred_li.iter().any(|p| {
      p.col() == c
        && match p {
          CountPred::Eq(_, v) | CountPred::Ge(_, v) | CountPred::Gt(_, v) => {
            if matches!(p, CountPred::Gt(_, _)) {
              const_is_ge_zero(v)
            } else {
              const_is_gt_zero(v)
            }
          }
          CountPred::In(_, v_li) => !v_li.is_empty() && v_li.iter().all(const_is_gt_zero),
          _ => false,
        }
    }),
    PartialPred::EqZero(c) => pred_li.iter().any(|p| {
      matches!(p, CountPred::Eq(col, v) if col == c && matches!(v, CountConst::Int(0) | CountConst::UInt(0)))
    }),
  }
}

#[inline]
fn const_is_gt_zero(v: &CountConst) -> bool {
  matches!(v, CountConst::Int(n) if *n > 0) || matches!(v, CountConst::UInt(n) if *n > 0)
}

#[inline]
fn const_is_ge_zero(v: &CountConst) -> bool {
  matches!(v, CountConst::Int(n) if *n >= 0) || matches!(v, CountConst::UInt(_))
}

fn plan_conjunction(
  input: &CountPlanInput<'_>,
  cs: &ColScope<'_>,
  conjunct_li: &[BoundExpr<BoundStmt>],
  target: CountTarget<'_>,
) -> Result<Option<CountLookup>> {
  let mut facts = analyze_conjunction(input, cs, conjunct_li)?;
  if facts.static_empty {
    return Ok(None);
  }
  // Check if any parameterized eq contradicts an explicit `IsNull(col)` in `pred_li`.
  for (eq_col, _) in &facts.eq_li {
    if facts
      .pred_li
      .iter()
      .any(|p| matches!(p, CountPred::IsNull(c) if c == eq_col))
    {
      return Ok(None);
    }
  }
  if let Some((in_col, _)) = &facts.in_cond
    && facts
      .pred_li
      .iter()
      .any(|p| matches!(p, CountPred::IsNull(c) if c == in_col))
  {
    return Ok(None);
  }

  let (eff_distinct, add_nn_col): (Option<&str>, Option<&str>) = match target {
    CountTarget::Star => (None, None),
    CountTarget::Col(col, nn) => (None, (!nn).then_some(col)),
    CountTarget::Distinct(col, nn) => {
      let eq_cols: Vec<&str> = facts.eq_li.iter().map(|(c, _)| c.as_str()).collect();
      let (chk_pred, chk_empty) = canonicalize_pred_li(input.tbl, facts.pred_li.clone());
      if chk_empty {
        return Ok(None);
      }
      if can_downgrade_distinct(input.tbl, col, &[], &eq_cols, &chk_pred) {
        (None, (!nn).then_some(col))
      } else {
        (Some(col), Some(col))
      }
    }
    CountTarget::Null => return Ok(None),
  };

  if let Some(nn_col) = add_nn_col {
    facts.pred_li.push(CountPred::IsNotNull(nn_col.to_owned()));
  }
  if let Some(rc) = &facts.range_col {
    facts.pred_li.push(CountPred::IsNotNull(rc.clone()));
  }
  let (pred_li, empty) = canonicalize_pred_li(input.tbl, facts.pred_li);
  if empty {
    return Ok(None);
  }

  if let Some(dc) = eff_distinct {
    if facts.range_col.is_some() || facts.in_cond.is_some() {
      return Err(Error::plan(
        input.ctx.file,
        input.sel.span,
        "COUNT(DISTINCT ...) does not support dynamic range or IN predicates",
      ));
    }
    facts.eq_li.sort_by(|a, b| a.0.cmp(&b.0));
    let key_col_li: Vec<String> = facts.eq_li.iter().map(|(c, _)| c.clone()).collect();
    let view_spec = CountViewSpec {
      table: input.tbl.name.clone(),
      kind: CountViewKind::Distinct {
        distinct_col: dc.to_owned(),
      },
      pred_li,
      key_col_li,
    };
    let kind = if facts.eq_li.is_empty() {
      CountLookupKind::Global
    } else {
      CountLookupKind::Eq(facts.eq_li)
    };
    return Ok(Some(CountLookup {
      view_spec,
      view_idx: usize::MAX,
      guard_li: facts.guard_li,
      kind,
    }));
  }

  if let Some(rc) = facts.range_col {
    if facts.in_cond.is_some() {
      return Err(Error::plan(
        input.ctx.file,
        input.sel.span,
        "materialized count(...) cannot combine dynamic range and IN predicates on the same branch",
      ));
    }
    if facts.eq_li.iter().any(|(c, _)| c == &rc) {
      return Err(Error::plan(
        input.ctx.file,
        input.sel.span,
        format!("cannot mix equality and dynamic range predicate on column {rc}"),
      ));
    }
    facts.eq_li.sort_by(|a, b| a.0.cmp(&b.0));
    let key_col_li: Vec<String> = facts.eq_li.iter().map(|(c, _)| c.clone()).collect();
    let view_spec = CountViewSpec {
      table: input.tbl.name.clone(),
      kind: CountViewKind::Range {
        range_col: rc.clone(),
      },
      pred_li,
      key_col_li,
    };
    return Ok(Some(CountLookup {
      view_spec,
      view_idx: usize::MAX,
      guard_li: facts.guard_li,
      kind: CountLookupKind::Range {
        eq_li: facts.eq_li,
        range_col: rc,
        lower: facts.lower,
        upper: facts.upper,
      },
    }));
  }

  if let Some((in_col, in_expr_li)) = facts.in_cond {
    if facts.eq_li.iter().any(|(c, _)| c == &in_col) {
      return Err(Error::plan(
        input.ctx.file,
        input.sel.span,
        format!("cannot mix equality and IN predicate on column {in_col}"),
      ));
    }
    let mut key_col_li: Vec<String> = facts.eq_li.iter().map(|(c, _)| c.clone()).collect();
    key_col_li.push(in_col.clone());
    key_col_li.sort();
    facts.eq_li.sort_by(|a, b| a.0.cmp(&b.0));
    let view_spec = CountViewSpec {
      table: input.tbl.name.clone(),
      kind: CountViewKind::GroupHash,
      pred_li,
      key_col_li,
    };
    return Ok(Some(CountLookup {
      view_spec,
      view_idx: usize::MAX,
      guard_li: facts.guard_li,
      kind: CountLookupKind::In {
        eq_li: facts.eq_li,
        in_col,
        in_expr_li,
      },
    }));
  }

  facts.eq_li.sort_by(|a, b| a.0.cmp(&b.0));
  if !facts.eq_li.is_empty() {
    let key_col_li: Vec<String> = facts.eq_li.iter().map(|(c, _)| c.clone()).collect();
    let view_spec = CountViewSpec {
      table: input.tbl.name.clone(),
      kind: CountViewKind::GroupHash,
      pred_li,
      key_col_li,
    };
    return Ok(Some(CountLookup {
      view_spec,
      view_idx: usize::MAX,
      guard_li: facts.guard_li,
      kind: CountLookupKind::Eq(facts.eq_li),
    }));
  }

  if pred_li.is_empty() {
    let view_spec = CountViewSpec {
      table: input.tbl.name.clone(),
      kind: CountViewKind::TableTotal,
      pred_li,
      key_col_li: Vec::new(),
    };
    return Ok(Some(CountLookup {
      view_spec,
      view_idx: usize::MAX,
      guard_li: facts.guard_li,
      kind: CountLookupKind::Total,
    }));
  }

  let view_spec = CountViewSpec {
    table: input.tbl.name.clone(),
    kind: CountViewKind::GlobalFiltered,
    pred_li,
    key_col_li: Vec::new(),
  };
  Ok(Some(CountLookup {
    view_spec,
    view_idx: usize::MAX,
    guard_li: facts.guard_li,
    kind: CountLookupKind::Global,
  }))
}

fn plan_grouped_count(
  input: &CountPlanInput<'_>,
  cs: &ColScope<'_>,
) -> Result<(CountQueryPlan, bool)> {
  let file = input.ctx.file;
  let span = input.sel.span;

  let mut group_col_li = Vec::with_capacity(input.group_by_li.len());
  let mut seen_group: HashSet<String> = HashSet::new();
  for g in input.group_by_li {
    let Some(col_name) = matches_col_expr(g, cs) else {
      return Err(Error::plan(
        file,
        span,
        "GROUP BY items in materialized count queries must be plain table columns",
      ));
    };
    if seen_group.insert(col_name.to_owned()) {
      group_col_li.push(col_name.to_owned());
    }
  }

  // Normalize WHERE predicates (supports `col = 1 OR col = 2` -> `IN`, rejects complex OR with GROUP BY).
  let mut norm_pred_li = Vec::with_capacity(input.pred_li.len());
  for p in input.pred_li {
    if matches!(p, Expr::Binary { op: BinOp::Or, .. }) {
      let Some(in_expr) = try_collapse_or_to_in(p, cs) else {
        return Err(Error::plan(
          file,
          span,
          "GROUP BY count(...) does not support multi-column OR predicates",
        ));
      };
      norm_pred_li.push(in_expr);
    } else {
      norm_pred_li.push(p.clone());
    }
  }
  let mut facts = analyze_conjunction(input, cs, &norm_pred_li)?;
  if !facts.guard_li.is_empty() {
    return Err(Error::plan(
      file,
      span,
      "GROUP BY count(...) does not support non-column WHERE conditions mixed with column filters (place standalone constant guards outside)",
    ));
  }
  if facts.range_col.is_some() || facts.in_cond.is_some() {
    return Err(Error::plan(
      file,
      span,
      "GROUP BY count(...) does not support dynamic range or parameterized IN predicates",
    ));
  }
  for (eq_col, _) in &facts.eq_li {
    if facts
      .pred_li
      .iter()
      .any(|p| matches!(p, CountPred::IsNull(c) if c == eq_col))
    {
      facts.static_empty = true;
    }
  }

  facts.eq_li.sort_by(|a, b| a.0.cmp(&b.0));
  let mut eq_set: HashSet<&str> = HashSet::with_capacity(facts.eq_li.len());
  let mut key_col_li: Vec<String> = Vec::with_capacity(group_col_li.len() + facts.eq_li.len());
  for (eq_c, _) in &facts.eq_li {
    if eq_set.insert(eq_c.as_str()) {
      key_col_li.push(eq_c.clone());
    }
  }
  let need_group_zset = !eq_set.is_empty()
    && eq_set.len()
      < group_col_li
        .iter()
        .filter(|g| !eq_set.contains(g.as_str()))
        .count()
        + eq_set.len();
  let mut rest_group: Vec<String> = group_col_li
    .iter()
    .filter(|g| !eq_set.contains(g.as_str()))
    .cloned()
    .collect();
  rest_group.sort();
  key_col_li.extend(rest_group);
  if !need_group_zset {
    key_col_li.sort();
  }

  let include_null_key = group_col_li
    .iter()
    .any(|g| input.tbl.col(g).is_some_and(|c| !c.not_null));

  let (base_pred_li, pred_empty) = canonicalize_pred_li(input.tbl, facts.pred_li);
  let static_empty = input.const_empty || facts.static_empty || pred_empty;
  let view_spec = CountViewSpec {
    table: input.tbl.name.clone(),
    kind: CountViewKind::GroupHash,
    pred_li: base_pred_li.clone(),
    key_col_li: key_col_li.clone(),
  };

  let eq_ref_li: Vec<&str> = facts.eq_li.iter().map(|(c, _)| c.as_str()).collect();
  let grp_ref_li: Vec<&str> = group_col_li.iter().map(String::as_str).collect();

  let mut proj_li = Vec::with_capacity(input.proj_li.len());
  for item in input.proj_li {
    if let Some((arg, is_distinct, cast_ty)) = unwrap_count_expr(&item.expr) {
      let target = resolve_count_target(input.ctx, input.tbl, cs, arg, is_distinct, span)?;
      match target {
        CountTarget::Null => proj_li.push(CountGroupProj::CountZero { cast_ty }),
        CountTarget::Star => proj_li.push(CountGroupProj::CountAll { cast_ty }),
        CountTarget::Col(col, nn) => {
          let bound_eq = eq_ref_li.contains(&col);
          if nn || bound_eq {
            proj_li.push(CountGroupProj::CountAll { cast_ty });
          } else {
            let mut sub_pred = base_pred_li.clone();
            sub_pred.push(CountPred::IsNotNull(col.to_owned()));
            let (sub_pred, _) = canonicalize_pred_li(input.tbl, sub_pred);
            proj_li.push(CountGroupProj::CountSubView {
              cast_ty,
              view_spec: CountViewSpec {
                table: input.tbl.name.clone(),
                kind: CountViewKind::GroupHash,
                pred_li: sub_pred,
                key_col_li: key_col_li.clone(),
              },
              view_idx: usize::MAX,
            });
          }
        }
        CountTarget::Distinct(col, nn) => {
          if can_downgrade_distinct(input.tbl, col, &grp_ref_li, &eq_ref_li, &base_pred_li) {
            let bound_eq = eq_ref_li.contains(&col);
            if nn || bound_eq {
              proj_li.push(CountGroupProj::CountAll { cast_ty });
            } else {
              let mut sub_pred = base_pred_li.clone();
              sub_pred.push(CountPred::IsNotNull(col.to_owned()));
              let (sub_pred, _) = canonicalize_pred_li(input.tbl, sub_pred);
              proj_li.push(CountGroupProj::CountSubView {
                cast_ty,
                view_spec: CountViewSpec {
                  table: input.tbl.name.clone(),
                  kind: CountViewKind::GroupHash,
                  pred_li: sub_pred,
                  key_col_li: key_col_li.clone(),
                },
                view_idx: usize::MAX,
              });
            }
          } else {
            let mut sub_pred = base_pred_li.clone();
            sub_pred.push(CountPred::IsNotNull(col.to_owned()));
            let (sub_pred, _) = canonicalize_pred_li(input.tbl, sub_pred);
            proj_li.push(CountGroupProj::CountSubView {
              cast_ty,
              view_spec: CountViewSpec {
                table: input.tbl.name.clone(),
                kind: CountViewKind::Distinct {
                  distinct_col: col.to_owned(),
                },
                pred_li: sub_pred,
                key_col_li: key_col_li.clone(),
              },
              view_idx: usize::MAX,
            });
          }
        }
      }
      continue;
    }

    let Some(col_name) = matches_col_expr(&item.expr, cs) else {
      return Err(Error::plan(
        file,
        span,
        "GROUP BY query projection only supports grouped columns and count(...)",
      ));
    };
    if !group_col_li.iter().any(|g| g == col_name) {
      return Err(Error::plan(
        file,
        span,
        format!("column {col_name} must appear in GROUP BY or count(...)"),
      ));
    }
    let col = input.tbl.col(col_name).expect("validated col");
    let key_pos = key_col_li
      .iter()
      .position(|k| k == col_name)
      .expect("key col");
    proj_li.push(CountGroupProj::KeyCol {
      col: col_name.to_owned(),
      key_pos,
      not_null: col.not_null,
    });
  }

  let mut resolved_order = Vec::with_capacity(input.order_li.len());
  for ord in input.order_li {
    if let Some(col_name) = matches_col_expr(&ord.expr, cs)
      && let Some(key_pos) = key_col_li.iter().position(|k| k == col_name)
      && group_col_li.iter().any(|g| g == col_name)
    {
      resolved_order.push(GroupOrderItem {
        target: GroupOrderTarget::KeyCol { key_pos },
        asc: ord.asc,
        nulls_first: ord.nulls_first,
      });
      continue;
    }
    if let Expr::Col {
      qualifier: None,
      name,
    } = &ord.expr
      && let Some(proj_idx) = input
        .proj_li
        .iter()
        .position(|p| p.alias.as_deref() == Some(name.as_str()))
    {
      resolved_order.push(GroupOrderItem {
        target: GroupOrderTarget::ProjCount { proj_idx },
        asc: ord.asc,
        nulls_first: ord.nulls_first,
      });
      continue;
    }
    if let Some((arg, is_dist, _)) = unwrap_count_expr(&ord.expr)
      && let Some(proj_idx) = find_matching_count_proj(input, cs, arg, is_dist, &proj_li)
    {
      resolved_order.push(GroupOrderItem {
        target: GroupOrderTarget::ProjCount { proj_idx },
        asc: ord.asc,
        nulls_first: ord.nulls_first,
      });
      continue;
    }
    return Err(Error::plan(
      file,
      span,
      "GROUP BY ORDER BY must reference a grouped column or projected count(...)",
    ));
  }

  Ok((
    CountQueryPlan::Grouped {
      view_spec,
      view_idx: usize::MAX,
      include_null_key,
      need_group_zset,
      eq_bind_li: facts.eq_li,
      proj_li,
      order_li: resolved_order,
    },
    static_empty,
  ))
}

fn find_matching_count_proj(
  input: &CountPlanInput<'_>,
  cs: &ColScope<'_>,
  arg: &BoundExpr<BoundStmt>,
  is_dist: bool,
  proj_li: &[CountGroupProj],
) -> Option<usize> {
  let target = resolve_count_target(input.ctx, input.tbl, cs, arg, is_dist, input.sel.span).ok()?;
  for (i, item) in input.proj_li.iter().enumerate() {
    let Some((p_arg, p_dist, _)) = unwrap_count_expr(&item.expr) else {
      continue;
    };
    let Ok(p_target) =
      resolve_count_target(input.ctx, input.tbl, cs, p_arg, p_dist, input.sel.span)
    else {
      continue;
    };
    let same = match (target, p_target) {
      (CountTarget::Star, CountTarget::Star) | (CountTarget::Null, CountTarget::Null) => true,
      (CountTarget::Col(a, _), CountTarget::Col(b, _))
      | (CountTarget::Distinct(a, _), CountTarget::Distinct(b, _)) => a == b,
      _ => false,
    };
    if same && i < proj_li.len() {
      return Some(i);
    }
  }
  None
}

struct ViewAccum {
  spec: CountViewSpec,
  include_null_key: bool,
  need_group_zset: bool,
}

/// Collect, deduplicate, and deterministically assign `catalog.count_view_li` across all functions.
pub(crate) fn materialize_count_views(
  catalog: &mut Catalog,
  fn_li: &mut [FnPlan],
  extra_view_li: &[CountViewDef],
) -> Result<()> {
  let mut view_map: HashMap<CountViewSpec, ViewAccum> = HashMap::new();

  for ev in extra_view_li {
    if catalog.table(&ev.table).is_none() {
      continue;
    }
    let spec = ev.spec();
    let ent = view_map.entry(spec.clone()).or_insert(ViewAccum {
      spec,
      include_null_key: false,
      need_group_zset: false,
    });
    ent.include_null_key |= ev.include_null_key;
    ent.need_group_zset |= ev.need_group_zset;
  }

  for f in fn_li.iter() {
    collect_stmt_views(&f.body, &mut view_map);
  }

  let mut list: Vec<CountViewDef> = view_map
    .into_values()
    .map(|acc| {
      let reuse_index_idx = catalog
        .table(&acc.spec.table)
        .and_then(|tbl| find_reusable_range_idx(tbl, &acc.spec));
      CountViewDef {
        name: acc.spec.view_name(),
        table: acc.spec.table,
        kind: acc.spec.kind,
        pred_li: acc.spec.pred_li,
        key_col_li: acc.spec.key_col_li,
        include_null_key: acc.include_null_key,
        need_group_zset: acc.need_group_zset,
        reuse_index_idx,
      }
    })
    .collect();

  list.sort_by(|a, b| a.table.cmp(&b.table).then_with(|| a.name.cmp(&b.name)));

  let mut idx_by_spec: HashMap<CountViewSpec, usize> = HashMap::with_capacity(list.len());
  let mut seen_names: HashSet<String> = HashSet::with_capacity(list.len());
  for (pos, def) in list.iter().enumerate() {
    if !seen_names.insert(def.name.clone()) {
      return Err(Error::Check(format!(
        "materialized count view name collision: {}",
        def.name
      )));
    }
    idx_by_spec.insert(def.spec(), pos);
  }

  catalog.count_view_li = list;
  for f in fn_li.iter_mut() {
    patch_stmt_view_idx(&mut f.body, &idx_by_spec);
  }
  Ok(())
}

fn find_reusable_range_idx(tbl: &TableDef, spec: &CountViewSpec) -> Option<usize> {
  let CountViewKind::Range { range_col } = &spec.kind else {
    return None;
  };
  let k = spec.key_col_li.len();
  for (pos, idx) in tbl.index_li.iter().enumerate() {
    if idx.key_li.len() <= k {
      continue;
    }
    let eq_match = idx.key_li[..k]
      .iter()
      .all(|ik| spec.key_col_li.iter().any(|eq| eq == &ik.name));
    if !eq_match || idx.key_li[k].name != *range_col {
      continue;
    }
    let mut non_null_ok = true;
    for ek in &idx.key_li[..=k] {
      if tbl.col(&ek.name).is_some_and(|c| !c.not_null) && !idx.asc_nulls_safe(ek.name.as_str()) {
        non_null_ok = false;
      }
    }
    if !non_null_ok {
      continue;
    }
    if index_partial_matches_preds(tbl, idx.partial.as_ref(), &spec.pred_li, range_col) {
      return Some(pos);
    }
  }
  None
}

trait AscNullSafe {
  fn asc_nulls_safe(&self, _col: &str) -> bool {
    // Both `zscan` and `zcount` enforce NULL exclusion on nullable DDL keys via `\000`/`\001` bounds.
    true
  }
}

impl AscNullSafe for IndexDef {}

fn index_partial_matches_preds(
  tbl: &TableDef,
  partial: Option<&PartialPred>,
  pred_li: &[CountPred],
  range_col: &str,
) -> bool {
  let effective_li: Vec<&CountPred> = pred_li
    .iter()
    .filter(|p| {
      !matches!(
        p,
        CountPred::IsNotNull(c) if c == range_col && tbl.col(c).is_some_and(|col| !col.not_null)
      )
    })
    .collect();
  match partial {
    None => effective_li.is_empty(),
    Some(PartialPred::NotNull(c)) => {
      if c == range_col && effective_li.is_empty() {
        return true;
      }
      effective_li.len() == 1 && matches!(effective_li[0], CountPred::IsNotNull(pc) if pc == c)
    }
    Some(PartialPred::GtZero(c)) => {
      effective_li.len() == 1
        && matches!(effective_li[0], CountPred::Gt(pc, CountConst::Int(0) | CountConst::UInt(0)) if pc == c)
    }
    Some(PartialPred::EqZero(c)) => {
      effective_li.len() == 1
        && matches!(effective_li[0], CountPred::Eq(pc, CountConst::Int(0) | CountConst::UInt(0)) if pc == c)
    }
  }
}

fn reg_spec(
  map: &mut HashMap<CountViewSpec, ViewAccum>,
  spec: &CountViewSpec,
  include_null_key: bool,
  need_group_zset: bool,
) {
  let ent = map.entry(spec.clone()).or_insert_with(|| ViewAccum {
    spec: spec.clone(),
    include_null_key: false,
    need_group_zset: false,
  });
  ent.include_null_key |= include_null_key;
  ent.need_group_zset |= need_group_zset;
}

fn collect_combine_views(combine: &CountCombine, map: &mut HashMap<CountViewSpec, ViewAccum>) {
  match combine {
    CountCombine::Zero => {}
    CountCombine::Single(lk) => collect_lookup_views(lk, map),
    CountCombine::Sum(li) => {
      for lk in li {
        collect_lookup_views(lk, map);
      }
    }
    CountCombine::InclExcl { a, b, ab } => {
      collect_lookup_views(a, map);
      collect_lookup_views(b, map);
      collect_lookup_views(ab, map);
    }
  }
}

fn collect_lookup_views(lk: &CountLookup, map: &mut HashMap<CountViewSpec, ViewAccum>) {
  reg_spec(map, &lk.view_spec, false, false);
  for g in &lk.guard_li {
    collect_expr_views(g, map);
  }
  match &lk.kind {
    CountLookupKind::Total | CountLookupKind::Global => {}
    CountLookupKind::Eq(eq_li) => {
      for (_, ex) in eq_li {
        collect_expr_views(ex, map);
      }
    }
    CountLookupKind::In {
      eq_li, in_expr_li, ..
    } => {
      for (_, ex) in eq_li {
        collect_expr_views(ex, map);
      }
      for ex in in_expr_li {
        collect_expr_views(ex, map);
      }
    }
    CountLookupKind::Range {
      eq_li,
      lower,
      upper,
      ..
    } => {
      for (_, ex) in eq_li {
        collect_expr_views(ex, map);
      }
      if let Some(b) = lower {
        collect_expr_views(&b.expr, map);
      }
      if let Some(b) = upper {
        collect_expr_views(&b.expr, map);
      }
    }
  }
}

fn collect_stmt_views(stmt: &BoundStmt, map: &mut HashMap<CountViewSpec, ViewAccum>) {
  match stmt {
    BoundStmt::With { cte_li, main } => {
      for c in cte_li {
        collect_stmt_views(&c.stmt, map);
      }
      collect_stmt_views(main, map);
    }
    BoundStmt::Select(sel) => {
      if let Some(cp) = &sel.count_plan {
        match cp.as_ref() {
          CountQueryPlan::Scalar { expr, .. } => collect_combine_views(expr, map),
          CountQueryPlan::Grouped {
            view_spec,
            include_null_key,
            need_group_zset,
            eq_bind_li,
            proj_li,
            ..
          } => {
            if !sel.always_empty {
              reg_spec(map, view_spec, *include_null_key, *need_group_zset);
              for item in proj_li {
                if let CountGroupProj::CountSubView { view_spec: sub, .. } = item {
                  reg_spec(map, sub, *include_null_key, false);
                }
              }
            }
            for (_, ex) in eq_bind_li {
              collect_expr_views(ex, map);
            }
          }
        }
      }
      for p in &sel.proj_li {
        collect_expr_views(&p.expr, map);
      }
      for p in &sel.const_filter_li {
        collect_expr_views(p, map);
      }
      for s in &sel.step_li {
        for pf in &s.post_filter_li {
          collect_expr_views(pf, map);
        }
      }
      for o in &sel.order_li {
        collect_expr_views(&o.expr, map);
      }
      if let Some(l) = &sel.limit {
        collect_expr_views(l, map);
      }
      if let Some(o) = &sel.offset {
        collect_expr_views(o, map);
      }
    }
    BoundStmt::Insert(ins) => {
      match &ins.source {
        super::BoundInsertSource::Values(li)
        | super::BoundInsertSource::CteSelect { proj_li: li, .. } => {
          for e in li {
            collect_expr_views(e, map);
          }
        }
      }
      if let Some(super::BoundConflict {
        action: ConflictAction::Update { set_li, where_pred },
        ..
      }) = &ins.conflict
      {
        for a in set_li {
          collect_expr_views(&a.val, map);
        }
        if let Some(wp) = where_pred {
          collect_expr_views(wp, map);
        }
      }
      for p in &ins.returning_li {
        collect_expr_views(&p.expr, map);
      }
    }
    BoundStmt::Update(upd) => {
      for (_, e) in &upd.set_li {
        collect_expr_views(e, map);
      }
      for s in &upd.step_li {
        for pf in &s.post_filter_li {
          collect_expr_views(pf, map);
        }
      }
    }
    BoundStmt::Delete(del) => {
      for s in &del.step_li {
        for pf in &s.post_filter_li {
          collect_expr_views(pf, map);
        }
      }
      if let Some(l) = &del.limit {
        collect_expr_views(l, map);
      }
    }
  }
}

fn collect_expr_views(expr: &BoundExpr<BoundStmt>, map: &mut HashMap<CountViewSpec, ViewAccum>) {
  match expr {
    Expr::Neg(e)
    | Expr::Not(e)
    | Expr::Cast { expr: e, .. }
    | Expr::IsNull { expr: e, .. }
    | Expr::CountDistinct(e) => collect_expr_views(e, map),
    Expr::Binary { lhs, rhs, .. } => {
      collect_expr_views(lhs, map);
      collect_expr_views(rhs, map);
    }
    Expr::In { expr: e, list, .. } => {
      collect_expr_views(e, map);
      for x in list {
        collect_expr_views(x, map);
      }
    }
    Expr::Call { arg_li, .. } | Expr::Tuple(arg_li) => {
      for x in arg_li {
        collect_expr_views(x, map);
      }
    }
    Expr::Subquery(s) | Expr::Exists(s) => collect_stmt_views(s, map),
    _ => {}
  }
}

fn patch_lookup(lk: &mut CountLookup, idx_by_spec: &HashMap<CountViewSpec, usize>) {
  lk.view_idx = idx_by_spec[&lk.view_spec];
  for g in &mut lk.guard_li {
    patch_expr_view_idx(g, idx_by_spec);
  }
  match &mut lk.kind {
    CountLookupKind::Total | CountLookupKind::Global => {}
    CountLookupKind::Eq(eq_li) => {
      for (_, ex) in eq_li {
        patch_expr_view_idx(ex, idx_by_spec);
      }
    }
    CountLookupKind::In {
      eq_li, in_expr_li, ..
    } => {
      for (_, ex) in eq_li {
        patch_expr_view_idx(ex, idx_by_spec);
      }
      for ex in in_expr_li {
        patch_expr_view_idx(ex, idx_by_spec);
      }
    }
    CountLookupKind::Range {
      eq_li,
      lower,
      upper,
      ..
    } => {
      for (_, ex) in eq_li {
        patch_expr_view_idx(ex, idx_by_spec);
      }
      if let Some(b) = lower {
        patch_expr_view_idx(&mut b.expr, idx_by_spec);
      }
      if let Some(b) = upper {
        patch_expr_view_idx(&mut b.expr, idx_by_spec);
      }
    }
  }
}

fn patch_stmt_view_idx(stmt: &mut BoundStmt, idx_by_spec: &HashMap<CountViewSpec, usize>) {
  match stmt {
    BoundStmt::With { cte_li, main } => {
      for c in cte_li {
        patch_stmt_view_idx(&mut c.stmt, idx_by_spec);
      }
      patch_stmt_view_idx(main, idx_by_spec);
    }
    BoundStmt::Select(sel) => {
      if let Some(cp) = &mut sel.count_plan {
        match cp.as_mut() {
          CountQueryPlan::Scalar { expr, .. } => match expr.as_mut() {
            CountCombine::Zero => {}
            CountCombine::Single(lk) => patch_lookup(lk, idx_by_spec),
            CountCombine::Sum(li) => {
              for lk in li {
                patch_lookup(lk, idx_by_spec);
              }
            }
            CountCombine::InclExcl { a, b, ab } => {
              patch_lookup(a, idx_by_spec);
              patch_lookup(b, idx_by_spec);
              patch_lookup(ab, idx_by_spec);
            }
          },
          CountQueryPlan::Grouped {
            view_spec,
            view_idx,
            eq_bind_li,
            proj_li,
            ..
          } => {
            if let Some(&idx) = idx_by_spec.get(view_spec) {
              *view_idx = idx;
            }
            for item in proj_li {
              if let CountGroupProj::CountSubView {
                view_spec: sub,
                view_idx: sub_idx,
                ..
              } = item
                && let Some(&idx) = idx_by_spec.get(sub)
              {
                *sub_idx = idx;
              }
            }
            for (_, ex) in eq_bind_li {
              patch_expr_view_idx(ex, idx_by_spec);
            }
          }
        }
      }
      for p in &mut sel.proj_li {
        patch_expr_view_idx(&mut p.expr, idx_by_spec);
      }
      for p in &mut sel.const_filter_li {
        patch_expr_view_idx(p, idx_by_spec);
      }
      for s in &mut sel.step_li {
        for pf in &mut s.post_filter_li {
          patch_expr_view_idx(pf, idx_by_spec);
        }
      }
      for o in &mut sel.order_li {
        patch_expr_view_idx(&mut o.expr, idx_by_spec);
      }
      if let Some(l) = &mut sel.limit {
        patch_expr_view_idx(l, idx_by_spec);
      }
      if let Some(o) = &mut sel.offset {
        patch_expr_view_idx(o, idx_by_spec);
      }
    }
    BoundStmt::Insert(ins) => {
      match &mut ins.source {
        super::BoundInsertSource::Values(li)
        | super::BoundInsertSource::CteSelect { proj_li: li, .. } => {
          for e in li {
            patch_expr_view_idx(e, idx_by_spec);
          }
        }
      }
      if let Some(super::BoundConflict {
        action: ConflictAction::Update { set_li, where_pred },
        ..
      }) = &mut ins.conflict
      {
        for a in set_li {
          patch_expr_view_idx(&mut a.val, idx_by_spec);
        }
        if let Some(wp) = where_pred {
          patch_expr_view_idx(wp, idx_by_spec);
        }
      }
      for p in &mut ins.returning_li {
        patch_expr_view_idx(&mut p.expr, idx_by_spec);
      }
    }
    BoundStmt::Update(upd) => {
      for (_, e) in &mut upd.set_li {
        patch_expr_view_idx(e, idx_by_spec);
      }
      for s in &mut upd.step_li {
        for pf in &mut s.post_filter_li {
          patch_expr_view_idx(pf, idx_by_spec);
        }
      }
    }
    BoundStmt::Delete(del) => {
      for s in &mut del.step_li {
        for pf in &mut s.post_filter_li {
          patch_expr_view_idx(pf, idx_by_spec);
        }
      }
      if let Some(l) = &mut del.limit {
        patch_expr_view_idx(l, idx_by_spec);
      }
    }
  }
}

fn patch_expr_view_idx(
  expr: &mut BoundExpr<BoundStmt>,
  idx_by_spec: &HashMap<CountViewSpec, usize>,
) {
  match expr {
    Expr::Neg(e)
    | Expr::Not(e)
    | Expr::Cast { expr: e, .. }
    | Expr::IsNull { expr: e, .. }
    | Expr::CountDistinct(e) => patch_expr_view_idx(e, idx_by_spec),
    Expr::Binary { lhs, rhs, .. } => {
      patch_expr_view_idx(lhs, idx_by_spec);
      patch_expr_view_idx(rhs, idx_by_spec);
    }
    Expr::In { expr: e, list, .. } => {
      patch_expr_view_idx(e, idx_by_spec);
      for x in list {
        patch_expr_view_idx(x, idx_by_spec);
      }
    }
    Expr::Call { arg_li, .. } | Expr::Tuple(arg_li) => {
      for x in arg_li {
        patch_expr_view_idx(x, idx_by_spec);
      }
    }
    Expr::Subquery(s) | Expr::Exists(s) => patch_stmt_view_idx(s, idx_by_spec),
    _ => {}
  }
}

/// Walk every expression inside a [`CountQueryPlan`] (used by scope, rewrite, and bound walkers).
pub(in crate::kv) fn for_each_count_plan_expr(
  plan: &CountQueryPlan,
  f: &mut impl FnMut(&BoundExpr<BoundStmt>),
) {
  let walk_lk = |lk: &CountLookup, f: &mut dyn FnMut(&BoundExpr<BoundStmt>)| {
    for g in &lk.guard_li {
      f(g);
    }
    match &lk.kind {
      CountLookupKind::Total | CountLookupKind::Global => {}
      CountLookupKind::Eq(li) => {
        for (_, e) in li {
          f(e);
        }
      }
      CountLookupKind::In {
        eq_li, in_expr_li, ..
      } => {
        for (_, e) in eq_li {
          f(e);
        }
        for e in in_expr_li {
          f(e);
        }
      }
      CountLookupKind::Range {
        eq_li,
        lower,
        upper,
        ..
      } => {
        for (_, e) in eq_li {
          f(e);
        }
        if let Some(b) = lower {
          f(&b.expr);
        }
        if let Some(b) = upper {
          f(&b.expr);
        }
      }
    }
  };
  match plan {
    CountQueryPlan::Scalar { expr, .. } => match expr.as_ref() {
      CountCombine::Zero => {}
      CountCombine::Single(lk) => walk_lk(lk, f),
      CountCombine::Sum(li) => {
        for lk in li {
          walk_lk(lk, f);
        }
      }
      CountCombine::InclExcl { a, b, ab } => {
        walk_lk(a, f);
        walk_lk(b, f);
        walk_lk(ab, f);
      }
    },
    CountQueryPlan::Grouped { eq_bind_li, .. } => {
      for (_, e) in eq_bind_li {
        f(e);
      }
    }
  }
}

/// Mutable counterpart to [`for_each_count_plan_expr`] for alias rewriters.
pub(super) fn try_for_each_count_plan_expr_mut(
  plan: &mut CountQueryPlan,
  f: &mut impl FnMut(&mut BoundExpr<BoundStmt>) -> Result<()>,
) -> Result<()> {
  let mut walk_lk = |lk: &mut CountLookup| -> Result<()> {
    for g in &mut lk.guard_li {
      f(g)?;
    }
    match &mut lk.kind {
      CountLookupKind::Total | CountLookupKind::Global => {}
      CountLookupKind::Eq(li) => {
        for (_, e) in li {
          f(e)?;
        }
      }
      CountLookupKind::In {
        eq_li, in_expr_li, ..
      } => {
        for (_, e) in eq_li {
          f(e)?;
        }
        for e in in_expr_li {
          f(e)?;
        }
      }
      CountLookupKind::Range {
        eq_li,
        lower,
        upper,
        ..
      } => {
        for (_, e) in eq_li {
          f(e)?;
        }
        if let Some(b) = lower {
          f(&mut b.expr)?;
        }
        if let Some(b) = upper {
          f(&mut b.expr)?;
        }
      }
    }
    Ok(())
  };
  match plan {
    CountQueryPlan::Scalar { expr, .. } => match expr.as_mut() {
      CountCombine::Zero => Ok(()),
      CountCombine::Single(lk) => walk_lk(lk),
      CountCombine::Sum(li) => {
        for lk in li {
          walk_lk(lk)?;
        }
        Ok(())
      }
      CountCombine::InclExcl { a, b, ab } => {
        walk_lk(a)?;
        walk_lk(b)?;
        walk_lk(ab)
      }
    },
    CountQueryPlan::Grouped { eq_bind_li, .. } => {
      for (_, e) in eq_bind_li {
        f(e)?;
      }
      Ok(())
    }
  }
}
