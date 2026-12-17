use std::{cmp::Ordering, ops::ControlFlow, slice};

use ihash::{HashMap, HashMapExt, HashSet};

use super::{
  BoundExpr, BoundStmt, IndexRange,
  fold::{ConstInt, as_const_int},
  ir::IndexBound,
  param::matches_col_expr,
  scope::{ColScope, Scope, expr_any_free_col, walk_expr_free_col},
};
use crate::{
  kv::schema::{IndexKey, PartialPred, TableDef},
  sql::ast::{BinOp, Expr, SqlType, TableRef},
};

/// Borrow predicate trees until an index wins the scan selection.
#[derive(Clone, Copy)]
pub(super) struct RangeBound<'a> {
  pub op: BinOp,
  pub expr_li: &'a [BoundExpr<BoundStmt>],
  // An approximate bound must retain the original predicate for row filtering.
  pub pred_idx: Option<usize>,
}

impl IndexRange<RangeBound<'_>> {
  pub fn coverage(&self) -> (usize, usize) {
    self
      .lower
      .iter()
      .chain(&self.upper)
      .fold((0, 0), |(n, exact), b| {
        (n + 1, exact + usize::from(b.pred_idx.is_some()))
      })
  }

  /// Return true when constant integer bounds prove the interval is empty (`lower > upper`).
  pub fn is_const_empty(&self) -> bool {
    let (Some(lo), Some(hi)) = (&self.lower, &self.upper) else {
      return false;
    };
    if lo.expr_li.len() != 1 || hi.expr_li.len() != 1 {
      return false;
    }
    let (Some((lv, _)), Some((hv, _))) =
      (as_const_int(&lo.expr_li[0]), as_const_int(&hi.expr_li[0]))
    else {
      return false;
    };
    let lo_inc = lo.pred_idx.is_none() || matches!(lo.op, BinOp::Ge);
    let hi_inc = hi.pred_idx.is_none() || matches!(hi.op, BinOp::Le);
    match lv.cmp(&hv) {
      Ordering::Greater => true,
      Ordering::Equal => !lo_inc || !hi_inc,
      Ordering::Less => false,
    }
  }

  pub fn finish(self, consumed: &mut Vec<usize>) -> IndexRange {
    let mut bind = |b: RangeBound<'_>| {
      consumed.extend(b.pred_idx);
      IndexBound {
        inclusive: b.pred_idx.is_none() || matches!(b.op, BinOp::Le | BinOp::Ge),
        expr_li: b.expr_li.to_vec(),
      }
    };
    IndexRange {
      lower: self.lower.map(&mut bind),
      upper: self.upper.map(bind),
    }
  }
}

#[derive(Default)]
pub(super) struct PredFact<'a> {
  /// `(pred_idx, expr, is_derived)`
  pub eq_map: HashMap<&'a str, (usize, &'a BoundExpr<BoundStmt>, bool)>,
  pub in_map: HashMap<&'a str, (usize, &'a [BoundExpr<BoundStmt>])>,
  gt_zero: HashMap<&'a str, usize>,
  eq_zero: HashMap<&'a str, usize>,
  ne_zero: HashMap<&'a str, usize>,
  ne_non_null: HashSet<&'a str>,
  not_null: HashMap<&'a str, usize>,
  pub single_range: Vec<(&'a str, RangeBound<'a>)>,
  pub tuple_range: Vec<(Vec<&'a str>, RangeBound<'a>)>,
}

fn non_null_arg(expr: &BoundExpr<BoundStmt>) -> bool {
  match expr {
    Expr::Param(_)
    | Expr::Int(_)
    | Expr::Neg(_)
    | Expr::Bool(_)
    | Expr::Str(_)
    | Expr::NowEpoch => true,
    Expr::Cast { expr, ty } => *ty != SqlType::Inet && non_null_arg(expr),
    _ => false,
  }
}

#[inline]
const fn flip_cmp(op: BinOp) -> BinOp {
  match op {
    BinOp::Lt => BinOp::Gt,
    BinOp::Le => BinOp::Ge,
    BinOp::Gt => BinOp::Lt,
    BinOp::Ge => BinOp::Le,
    other => other,
  }
}

impl<'a> PredFact<'a> {
  pub fn collect(
    &mut self,
    pred_idx: usize,
    pred: &'a BoundExpr<BoundStmt>,
    is_derived: bool,
    cs: &ColScope<'_>,
    bound_alias_set: &HashSet<String>,
  ) {
    match pred {
      Expr::IsNull {
        expr,
        negated: true,
      } => {
        if let Some(col) = matches_col_expr(expr, cs)
          && cs.tbl.col(col).is_some()
        {
          self.not_null.entry(col).or_insert(pred_idx);
        }
      }
      Expr::In {
        expr,
        list,
        negated: false,
      } if !list.is_empty() => {
        if let Some(col) = matches_col_expr(expr, cs)
          && cs.tbl.col(col).is_some()
          && list
            .iter()
            .all(|e| expr_ready(e, cs, bound_alias_set, false))
        {
          self
            .in_map
            .entry(col)
            .or_insert((pred_idx, list.as_slice()));
        }
      }
      Expr::Binary {
        op: BinOp::Ne,
        lhs,
        rhs,
      } => {
        let pair = if let Some(col) = matches_col_expr(lhs, cs)
          && cs.tbl.col(col).is_some()
          && expr_ready(rhs, cs, bound_alias_set, false)
        {
          Some((col, rhs.as_ref()))
        } else if let Some(col) = matches_col_expr(rhs, cs)
          && cs.tbl.col(col).is_some()
          && expr_ready(lhs, cs, bound_alias_set, false)
        {
          Some((col, lhs.as_ref()))
        } else {
          None
        };
        if let Some((col, arg)) = pair {
          if arg.is_zero() {
            self.ne_zero.entry(col).or_insert(pred_idx);
          }
          if non_null_arg(arg) {
            self.ne_non_null.insert(col);
          }
        }
      }
      Expr::Binary { op, lhs, rhs }
        if matches!(
          op,
          BinOp::Eq | BinOp::Lt | BinOp::Le | BinOp::Gt | BinOp::Ge
        ) =>
      {
        if let (Expr::Tuple(l_li), Expr::Tuple(r_li)) = (lhs.as_ref(), rhs.as_ref()) {
          if *op == BinOp::Eq || l_li.is_empty() || l_li.len() != r_li.len() {
            return;
          }
          let (key, arg, op) = if matches_col_expr(&l_li[0], cs).is_some() {
            (l_li, r_li, *op)
          } else {
            (r_li, l_li, flip_cmp(*op))
          };
          let mut col_li = Vec::with_capacity(key.len());
          for (lhs, rhs) in key.iter().zip(arg) {
            let Some(name) = matches_col_expr(lhs, cs) else {
              break;
            };
            let Some(col) = cs.tbl.col(name) else { break };
            if !expr_ready(rhs, cs, bound_alias_set, false)
              || (!col_li.is_empty()
                && (!col.not_null || col.ty == SqlType::Inet || !non_null_arg(rhs)))
            {
              break;
            }
            col_li.push(name);
          }
          if col_li.is_empty() {
            return;
          }
          let bound = RangeBound {
            op,
            expr_li: &arg[..col_li.len()],
            pred_idx: (col_li.len() == key.len()).then_some(pred_idx),
          };
          self.tuple_range.push((col_li, bound));
          return;
        }

        let (col, op, arg) = if let Some(col) = matches_col_expr(lhs, cs)
          && cs.tbl.col(col).is_some()
          && expr_ready(rhs, cs, bound_alias_set, false)
        {
          (col, *op, rhs.as_ref())
        } else if let Some(col) = matches_col_expr(rhs, cs)
          && cs.tbl.col(col).is_some()
          && expr_ready(lhs, cs, bound_alias_set, false)
        {
          (col, flip_cmp(*op), lhs.as_ref())
        } else {
          return;
        };
        if op == BinOp::Eq {
          if !is_derived && arg.is_zero() {
            self.eq_zero.entry(col).or_insert(pred_idx);
          }
          self
            .eq_map
            .entry(col)
            .and_modify(|prev| {
              if prev.2 && !is_derived {
                *prev = (pred_idx, arg, false);
              }
            })
            .or_insert((pred_idx, arg, is_derived));
        } else if !is_derived {
          if op == BinOp::Gt && arg.is_zero() {
            self.gt_zero.entry(col).or_insert(pred_idx);
          }
          self.single_range.push((
            col,
            RangeBound {
              op,
              expr_li: slice::from_ref(arg),
              pred_idx: Some(pred_idx),
            },
          ));
        }
      }
      _ => {}
    }
  }
}

pub(super) fn partial_consumed_idx(
  tbl: &TableDef,
  partial: Option<&PartialPred>,
  fact: &PredFact<'_>,
) -> Option<usize> {
  match partial {
    None => None,
    Some(PartialPred::GtZero(col)) => fact.gt_zero.get(col.as_str()).copied().or_else(|| {
      tbl
        .col(col)
        .filter(|c| !c.ty.signed())
        .and_then(|_| fact.ne_zero.get(col.as_str()).copied())
    }),
    Some(PartialPred::EqZero(col)) => fact.eq_zero.get(col.as_str()).copied(),
    Some(PartialPred::NotNull(col)) => fact.not_null.get(col.as_str()).copied(),
  }
}

#[inline]
fn gt_zero_bound_implied(op: BinOp, arg: &BoundExpr<BoundStmt>) -> bool {
  let Some((v, _)) = as_const_int(arg) else {
    return false;
  };
  match op {
    BinOp::Gt => v >= ConstInt::ZERO,
    BinOp::Ge | BinOp::Eq => v >= ConstInt::ONE,
    _ => false,
  }
}

#[inline]
pub(super) fn partial_implied(
  tbl: &TableDef,
  partial: Option<&PartialPred>,
  fact: &PredFact<'_>,
) -> bool {
  let Some(p) = partial else {
    return true;
  };
  if partial_consumed_idx(tbl, partial, fact).is_some() {
    return true;
  }
  match p {
    PartialPred::GtZero(col) => {
      fact
        .eq_map
        .get(col.as_str())
        .is_some_and(|(_, ex, _)| gt_zero_bound_implied(BinOp::Eq, ex))
        || fact
          .in_map
          .get(col.as_str())
          .is_some_and(|(_, list)| list.iter().all(|ex| gt_zero_bound_implied(BinOp::Eq, ex)))
        || fact
          .single_range
          .iter()
          .any(|(c, b)| *c == col && gt_zero_bound_implied(b.op, &b.expr_li[0]))
        || fact.tuple_range.iter().any(|(key, b)| {
          let tuple_op = if key.len() > 1 && b.op == BinOp::Gt {
            BinOp::Ge
          } else {
            b.op
          };
          key.first() == Some(&col.as_str()) && gt_zero_bound_implied(tuple_op, &b.expr_li[0])
        })
    }
    PartialPred::EqZero(_) => false,
    PartialPred::NotNull(col) => {
      fact.eq_map.contains_key(col.as_str())
        || fact.in_map.contains_key(col.as_str())
        || fact.ne_non_null.contains(col.as_str())
        || fact.single_range.iter().any(|(c, _)| *c == col)
        || fact
          .tuple_range
          .iter()
          .any(|(key, _)| key.first() == Some(&col.as_str()))
    }
  }
}

pub(super) fn filter_remaining_by_idx(
  table_pred_li: &[(usize, &BoundExpr<BoundStmt>, bool)],
  consumed_idx_li: &[usize],
) -> Vec<BoundExpr<BoundStmt>> {
  let mut post = Vec::new();
  for &(pred_idx, pred, ready) in table_pred_li {
    if consumed_idx_li.contains(&pred_idx) || !ready {
      continue;
    }
    post.push(pred.clone());
  }
  post
}

/// Compare two constant single-column bounds on the same side (`lower` or `upper`).
/// Returns `true` if `cand` is strictly tighter than `prev` (or replaces an approximate bound on tie).
fn const_bound_tighter(is_upper: bool, prev: RangeBound<'_>, cand: RangeBound<'_>) -> Option<bool> {
  if prev.expr_li.len() != 1 || cand.expr_li.len() != 1 {
    return None;
  }
  let (pv, _) = as_const_int(&prev.expr_li[0])?;
  let (cv, _) = as_const_int(&cand.expr_li[0])?;
  let prev_inc = prev.pred_idx.is_none() || matches!(prev.op, BinOp::Ge | BinOp::Le);
  let cand_inc = cand.pred_idx.is_none() || matches!(cand.op, BinOp::Ge | BinOp::Le);
  let ord = pv.cmp(&cv);
  Some(match (is_upper, ord) {
    (true, Ordering::Greater) | (false, Ordering::Less) => true,
    (true, Ordering::Less) | (false, Ordering::Greater) => false,
    (_, Ordering::Equal) => {
      (prev_inc && !cand_inc)
        || (prev_inc == cand_inc && prev.pred_idx.is_none() && cand.pred_idx.is_some())
    }
  })
}

pub(super) fn collect_range_bound<'a>(
  fact: &PredFact<'a>,
  rem_key_li: &[IndexKey],
  partial: Option<&PartialPred>,
  superseded_consumed: &mut Vec<usize>,
) -> Option<IndexRange<RangeBound<'a>>> {
  let lead = rem_key_li.first()?;
  let lead_col = lead.name.as_str();
  let first_asc = lead.asc;
  let mut range = IndexRange {
    lower: None,
    upper: None,
  };
  let mut add = |bound: RangeBound<'a>| {
    let is_upper = matches!(bound.op, BinOp::Lt | BinOp::Le);
    let side: &mut Option<RangeBound<'a>> = if is_upper {
      &mut range.upper
    } else {
      &mut range.lower
    };
    match *side {
      None => *side = Some(bound),
      Some(prev) => match const_bound_tighter(is_upper, prev, bound) {
        Some(true) => {
          if let Some(p_idx) = prev.pred_idx {
            superseded_consumed.push(p_idx);
          }
          *side = Some(bound);
        }
        Some(false) => {
          if let Some(b_idx) = bound.pred_idx {
            superseded_consumed.push(b_idx);
          }
        }
        None => {
          if prev.pred_idx.is_none() && bound.pred_idx.is_some() {
            *side = Some(bound);
          }
        }
      },
    }
  };
  for (col_li, bound) in &fact.tuple_range {
    // A mixed direction or non-indexed suffix needs a residual test on ties.
    let n = col_li
      .iter()
      .zip(rem_key_li)
      .take_while(|(tc, k)| **tc == k.name && k.asc == first_asc)
      .count();
    if n == col_li.len() {
      add(*bound);
    } else if n != 0 {
      add(RangeBound {
        op: bound.op,
        expr_li: &bound.expr_li[..n],
        pred_idx: None,
      });
    }
  }
  for (col, bound) in &fact.single_range {
    if *col != lead_col
      || (matches!(partial, Some(PartialPred::GtZero(pc)) if pc == *col)
        && bound.op == BinOp::Gt
        && bound.expr_li[0].is_zero())
    {
      continue;
    }
    add(*bound);
  }
  (range.lower.is_some() || range.upper.is_some()).then_some(range)
}

/// Propagate column-to-column equalities (`a.x = b.y` & `a.x = expr` -> derived `b.y = expr`)
/// across top-level predicates when both columns share the exact same `SqlType`.
pub(super) fn propagate_eq_pred_li(
  ref_li: &[(&TableRef, &TableDef)],
  pred_li: &[BoundExpr<BoundStmt>],
  unique_col_owner: &HashMap<String, String>,
) -> Vec<(BoundExpr<BoundStmt>, bool)> {
  let is_only_ref = ref_li.len() == 1;
  let resolve_col = |expr: &BoundExpr<BoundStmt>| -> Option<(&str, &str, SqlType)> {
    let inner = match expr {
      Expr::Cast { expr, .. } => expr.as_ref(),
      other => other,
    };
    let Expr::Col { qualifier, name } = inner else {
      return None;
    };
    let alias = match qualifier.as_deref() {
      Some(q) => q,
      None if is_only_ref => ref_li[0].0.alias.as_deref().unwrap_or(&ref_li[0].0.name),
      None => unique_col_owner.get(name)?.as_str(),
    };
    let &(t_ref, tbl) = ref_li
      .iter()
      .find(|(r, _)| r.alias.as_deref().unwrap_or(&r.name) == alias)?;
    let col = tbl.col(name)?;
    if matches!(expr, Expr::Cast { ty, .. } if *ty != col.ty) {
      return None;
    }
    let canonical_alias = t_ref.alias.as_deref().unwrap_or(&t_ref.name);
    Some((canonical_alias, col.name.as_str(), col.ty))
  };

  type EqColKey<'a> = (&'a str, &'a str, SqlType);
  let mut edge_li: Vec<(EqColKey<'_>, EqColKey<'_>)> = Vec::new();
  let mut const_eq: Vec<(EqColKey<'_>, &BoundExpr<BoundStmt>)> = Vec::new();

  for p in pred_li {
    let Expr::Binary {
      op: BinOp::Eq,
      lhs,
      rhs,
    } = p
    else {
      continue;
    };
    match (resolve_col(lhs), resolve_col(rhs)) {
      (Some(a), Some(b)) if a != b && a.2 == b.2 => {
        edge_li.push((a, b));
      }
      (Some(a), None) if !super::scope::pred_mentions_any_col(rhs) => {
        const_eq.push((a, rhs.as_ref()));
      }
      (None, Some(b)) if !super::scope::pred_mentions_any_col(lhs) => {
        const_eq.push((b, lhs.as_ref()));
      }
      _ => {}
    }
  }
  let mut out: Vec<(BoundExpr<BoundStmt>, bool)> =
    pred_li.iter().map(|p| (p.clone(), false)).collect();
  if edge_li.is_empty() || const_eq.is_empty() {
    return out;
  }

  let mut assigned: HashMap<(&str, &str), &BoundExpr<BoundStmt>> = HashMap::new();
  for &(col, val) in &const_eq {
    assigned.entry((col.0, col.1)).or_insert(val);
  }
  // Fixed-point propagation across connected column equality components.
  loop {
    let mut changed = false;
    for &(a, b) in &edge_li {
      let ak = (a.0, a.1);
      let bk = (b.0, b.1);
      if let Some(&val) = assigned.get(&ak)
        && !assigned.contains_key(&bk)
      {
        assigned.insert(bk, val);
        out.push((
          Expr::Binary {
            op: BinOp::Eq,
            lhs: Box::new(Expr::Col {
              qualifier: Some(b.0.to_owned()),
              name: b.1.to_owned(),
            }),
            rhs: Box::new(val.clone()),
          },
          true,
        ));
        changed = true;
      } else if let Some(&val) = assigned.get(&bk)
        && !assigned.contains_key(&ak)
      {
        assigned.insert(ak, val);
        out.push((
          Expr::Binary {
            op: BinOp::Eq,
            lhs: Box::new(Expr::Col {
              qualifier: Some(a.0.to_owned()),
              name: a.1.to_owned(),
            }),
            rhs: Box::new(val.clone()),
          },
          true,
        ));
        changed = true;
      }
    }
    if !changed {
      break;
    }
  }
  out
}

#[inline]
fn col_ready(
  qualifier: Option<&str>,
  name: &str,
  allow_unqual: bool,
  cs: &ColScope<'_>,
  bound_alias_set: &HashSet<String>,
  allow_self: bool,
) -> bool {
  match qualifier {
    Some(q) => {
      (allow_self && q == cs.alias)
        || (!allow_self && q != cs.alias && bound_alias_set.contains(q))
        || (allow_self && bound_alias_set.contains(q))
    }
    None => {
      if !allow_unqual {
        true
      } else if cs.owns_unqual(name) {
        allow_self
      } else if let Some(owner) = cs.unique_col_owner.get(name) {
        bound_alias_set.contains(owner)
      } else {
        (!bound_alias_set.is_empty() || cs.outer_col_set.contains(name))
          && !cs.ambiguous_col_set.contains(name)
      }
    }
  }
}

/// Single-pass free-column walk returning `(mentions_cur_alias, ready_in_cur_step)`.
pub(super) fn pred_scope_check(
  expr: &BoundExpr<BoundStmt>,
  scope: &Scope<'_>,
  cs: &ColScope<'_>,
  bound_alias_set: &HashSet<String>,
) -> (bool, bool) {
  let mut mentions_cur = false;
  let mut all_ready = true;
  let _ = walk_expr_free_col(expr, scope, &mut |_, q, name, allow_unqual| {
    if match q {
      Some(q) => q == cs.alias,
      None => allow_unqual && cs.owns_unqual(name),
    } {
      mentions_cur = true;
    }
    if all_ready && !col_ready(q, name, allow_unqual, cs, bound_alias_set, true) {
      all_ready = false;
    }
    if mentions_cur && !all_ready {
      ControlFlow::Break(())
    } else {
      ControlFlow::Continue(())
    }
  });
  (mentions_cur, all_ready)
}

#[inline]
pub(super) fn expr_ready_in(
  expr: &BoundExpr<BoundStmt>,
  scope: &Scope<'_>,
  cs: &ColScope<'_>,
  bound_alias_set: &HashSet<String>,
  allow_self: bool,
) -> bool {
  !expr_any_free_col(expr, scope, &mut |q, name, allow_unqual| {
    !col_ready(q, name, allow_unqual, cs, bound_alias_set, allow_self)
  })
}

pub(super) fn expr_ready(
  expr: &BoundExpr<BoundStmt>,
  cs: &ColScope<'_>,
  bound_alias_set: &HashSet<String>,
  allow_self: bool,
) -> bool {
  let scope = Scope::new(cs.catalog);
  expr_ready_in(expr, &scope, cs, bound_alias_set, allow_self)
}
