use ihash::{HashMap, HashMapExt, HashSet, HashSetExt};

use super::{
  AdaptiveCand, BoundExpr, BoundOrderItem, BoundStmt, IndexRange, PlanCtx, ScanOrder, TableAccess,
  TableStep,
  param::{matches_col_expr, split_or},
  pred::{
    PredFact, RangeBound, collect_range_bound, filter_remaining_by_idx, partial_consumed_idx,
    partial_implied, pred_scope_check, propagate_eq_pred_li,
  },
  scope::{ColScope, Scope, validate_plan_expr_col},
};
use crate::{
  Error, Result,
  kv::schema::{IndexDef, TableDef},
  span::Span,
  sql::ast::{BinOp, Expr, TableRef},
};

pub(super) fn plan_table_ref(
  ctx: &PlanCtx<'_>,
  ref_li: &[TableRef],
  pred_li: &[BoundExpr<BoundStmt>],
  order_li: &[BoundOrderItem<BoundStmt>],
  used_col_map: &HashMap<String, HashSet<String>>,
  span: Span,
) -> Result<(Vec<TableStep>, bool)> {
  let mut remaining: Vec<(&TableRef, &TableDef)> = Vec::with_capacity(ref_li.len());
  for r in ref_li {
    let Some(tbl) = ctx.catalog.table(&r.name) else {
      return Err(Error::plan(
        ctx.file,
        span,
        format!("unknown table {}", r.name),
      ));
    };
    remaining.push((r, tbl));
  }

  let is_only_ref = remaining.len() == 1;
  let mut unique_col_owner: HashMap<String, String> = HashMap::new();
  let mut ambiguous_col_set: HashSet<String> = HashSet::new();
  if !is_only_ref {
    let mut col_cnt: HashMap<&str, usize> = HashMap::new();
    for (_, tbl) in &remaining {
      for col in &tbl.col_li {
        *col_cnt.entry(col.name.as_str()).or_insert(0) += 1;
      }
    }
    for (t_ref, tbl) in &remaining {
      let alias = t_ref.alias.as_deref().unwrap_or(&t_ref.name);
      for col in &tbl.col_li {
        if col_cnt.get(col.name.as_str()).copied().unwrap_or(0) == 1 {
          unique_col_owner.insert(col.name.clone(), alias.to_owned());
        } else {
          ambiguous_col_set.insert(col.name.clone());
        }
      }
    }
  }
  let mut bound_alias_set: HashSet<String> = ctx.cte_set.clone();
  bound_alias_set.extend(ctx.outer_alias_set.iter().cloned());
  let top_scope = Scope::new(ctx.catalog);
  for p in pred_li {
    validate_plan_expr_col(
      p,
      &top_scope,
      &remaining,
      &ambiguous_col_set,
      &bound_alias_set,
      ctx.outer_col_set,
    )
    .map_err(|msg| Error::plan(ctx.file, span, msg))?;
  }
  for ord in order_li {
    validate_plan_expr_col(
      &ord.expr,
      &top_scope,
      &remaining,
      &ambiguous_col_set,
      &bound_alias_set,
      ctx.outer_col_set,
    )
    .map_err(|msg| Error::plan(ctx.file, span, msg))?;
  }

  let ext_pred_li = propagate_eq_pred_li(&remaining, pred_li, &unique_col_owner);
  let mut step_li: Vec<TableStep> = Vec::with_capacity(ref_li.len());
  let mut consumed_global = vec![false; ext_pred_li.len()];
  let mut all_prev_singleton = true;
  let mut always_empty = false;

  struct BestCandidate {
    rank: u8,
    pos: usize,
    access: TableAccess,
    consumed_li: Vec<usize>,
    post_filter_li: Vec<BoundExpr<BoundStmt>>,
    cand_empty: bool,
  }

  while !remaining.is_empty() {
    let mut best: Option<BestCandidate> = None;

    let order_for_table = if all_prev_singleton { order_li } else { &[] };
    for (pos, (t_ref, tbl)) in remaining.iter().enumerate() {
      let alias = t_ref.alias.as_deref().unwrap_or(&t_ref.name);
      let used = used_col_map.get(alias);
      let cs = ColScope {
        catalog: ctx.catalog,
        tbl,
        alias,
        is_only_ref,
        unique_col_owner: &unique_col_owner,
        ambiguous_col_set: &ambiguous_col_set,
        outer_col_set: ctx.outer_col_set,
      };

      let mctx = AccessMatchCtx {
        is_first_step: step_li.is_empty(),
        ext_pred_li: &ext_pred_li,
        consumed_global: &consumed_global,
        order_li: order_for_table,
        bound_alias_set: &bound_alias_set,
        used_col_set: used,
      };
      let matched = {
        let base = match_table_access(&cs, &mctx);
        let union = is_only_ref
          .then(|| try_match_or_union(&cs, &mctx))
          .flatten();
        match (base, union) {
          (Some(b), Some(u)) if access_rank(&u.access) < access_rank(&b.access) => Some(u),
          (Some(b), _) => Some(b),
          (None, u) => u,
        }
      };

      if let Some(m) = matched {
        let rank = access_rank(&m.access);
        let replace = best
          .as_ref()
          .is_none_or(|b| rank < b.rank || (rank == b.rank && pos < b.pos));
        if replace {
          best = Some(BestCandidate {
            rank,
            pos,
            access: m.access,
            consumed_li: m.consumed_li,
            post_filter_li: m.post_filter_li,
            cand_empty: m.always_empty,
          });
        }
      }
    }

    let Some(BestCandidate {
      pos,
      access,
      consumed_li,
      post_filter_li,
      cand_empty,
      ..
    }) = best
    else {
      let name_li: Vec<_> = remaining.iter().map(|(r, _)| r.name.as_str()).collect();
      return Err(Error::plan(
        ctx.file,
        span,
        format!(
          "full table scan rejected: no matching primary key or index for table(s) [{}]",
          name_li.join(", ")
        ),
      ));
    };

    always_empty |= cand_empty;
    for idx in consumed_li {
      consumed_global[idx] = true;
    }
    all_prev_singleton &= matches!(
      access,
      TableAccess::PkGet { .. } | TableAccess::UniqueGet { .. }
    );
    let (t_ref, _) = remaining.remove(pos);
    let alias = t_ref.alias.as_deref().unwrap_or(&t_ref.name).to_owned();
    bound_alias_set.insert(alias.clone());
    step_li.push(TableStep {
      table: t_ref.name.clone(),
      alias,
      access,
      post_filter_li,
    });
  }

  Ok((step_li, always_empty))
}

#[inline]
fn access_rank(access: &TableAccess) -> u8 {
  match access {
    TableAccess::PkGet { .. } => 0,
    TableAccess::UniqueGet { .. } => 1,
    TableAccess::PkIn { .. } | TableAccess::UniqueIn { .. } => 2,
    TableAccess::IndexScan {
      eq_expr_li,
      range: Some(_),
      order: ScanOrder::Forward | ScanOrder::Reverse,
      ..
    } if !eq_expr_li.is_empty() => 3,
    TableAccess::AdaptiveScan { .. } => 3,
    TableAccess::IndexScan {
      eq_expr_li,
      order: ScanOrder::Forward | ScanOrder::Reverse,
      ..
    } if !eq_expr_li.is_empty() => 4,
    TableAccess::IndexIn { .. } => 4,
    TableAccess::IndexScan {
      range: Some(_),
      order: ScanOrder::Forward | ScanOrder::Reverse,
      ..
    } => 5,
    TableAccess::IndexScan {
      eq_expr_li,
      range,
      order: ScanOrder::Sort,
      ..
    } if !eq_expr_li.is_empty() || range.is_some() => 6,
    TableAccess::Union { .. } => 6,
    TableAccess::IndexScan { .. } => 7,
    TableAccess::PkScan { .. } => 8,
    TableAccess::PartitionUnion { .. } => 9,
  }
}

struct AccessMatchCtx<'a> {
  is_first_step: bool,
  ext_pred_li: &'a [(BoundExpr<BoundStmt>, bool)],
  consumed_global: &'a [bool],
  order_li: &'a [BoundOrderItem<BoundStmt>],
  bound_alias_set: &'a HashSet<String>,
  used_col_set: Option<&'a HashSet<String>>,
}

struct MatchOut {
  access: TableAccess,
  consumed_li: Vec<usize>,
  post_filter_li: Vec<BoundExpr<BoundStmt>>,
  always_empty: bool,
}

fn match_table_access(cs: &ColScope<'_>, mctx: &AccessMatchCtx<'_>) -> Option<MatchOut> {
  let AccessMatchCtx {
    is_first_step,
    ext_pred_li,
    consumed_global,
    order_li,
    bound_alias_set,
    used_col_set,
  } = *mctx;
  let tbl = cs.tbl;
  let mut fact = PredFact::default();
  let mut table_pred_li: Vec<(usize, &BoundExpr<BoundStmt>, bool)> = Vec::new();
  let scope = Scope::new(cs.catalog);

  for (pred_idx, (p, is_derived)) in ext_pred_li.iter().enumerate() {
    if consumed_global[pred_idx] {
      continue;
    }
    if !*is_derived {
      let (mentions_cur, all_ready) = pred_scope_check(p, &scope, cs, bound_alias_set);
      if mentions_cur || (is_first_step && all_ready) {
        table_pred_li.push((pred_idx, p, all_ready));
      }
    }
    fact.collect(pred_idx, p, *is_derived, cs, bound_alias_set);
  }

  // 1. Primary key exact lookup (`id = expr`).
  if let Some(&(pk_pred_idx, pk_expr, is_derived)) = fact.eq_map.get(tbl.pk_col.as_str()) {
    let consumed = if is_derived {
      Vec::new()
    } else {
      vec![pk_pred_idx]
    };
    let post = filter_remaining_by_idx(&table_pred_li, &consumed);
    return Some(MatchOut {
      access: TableAccess::PkGet {
        key_expr: pk_expr.clone(),
      },
      consumed_li: consumed,
      post_filter_li: post,
      always_empty: false,
    });
  }

  // 2. Exact UNIQUE index lookup.
  for (idx_pos, idx) in tbl.index_li.iter().enumerate() {
    if !idx.unique || !partial_implied(tbl, idx.partial.as_ref(), &fact) {
      continue;
    }
    if idx
      .key_li
      .iter()
      .all(|k| fact.eq_map.contains_key(k.name.as_str()))
    {
      let mut key_expr_li = Vec::with_capacity(idx.key_li.len());
      let mut consumed = Vec::with_capacity(idx.key_li.len() + 1);
      for k in &idx.key_li {
        let (p_idx, ex, is_derived) = fact.eq_map[k.name.as_str()];
        key_expr_li.push(ex.clone());
        if !is_derived {
          consumed.push(p_idx);
        }
      }
      if let Some(p_idx) = partial_consumed_idx(tbl, idx.partial.as_ref(), &fact) {
        consumed.push(p_idx);
      }
      let post = filter_remaining_by_idx(&table_pred_li, &consumed);
      return Some(MatchOut {
        access: TableAccess::UniqueGet {
          index_idx: idx_pos,
          key_expr_li,
        },
        consumed_li: consumed,
        post_filter_li: post,
        always_empty: false,
      });
    }
  }

  // 3. Primary key or single-column UNIQUE `IN (...)` lookup.
  if let Some(&(pk_pred_idx, pk_li)) = fact.in_map.get(tbl.pk_col.as_str()) {
    let consumed = vec![pk_pred_idx];
    let post = filter_remaining_by_idx(&table_pred_li, &consumed);
    return Some(MatchOut {
      access: TableAccess::PkIn {
        key_expr_li: pk_li.to_vec(),
      },
      consumed_li: consumed,
      post_filter_li: post,
      always_empty: false,
    });
  }
  for (idx_pos, idx) in tbl.index_li.iter().enumerate() {
    if idx.unique
      && idx.key_li.len() == 1
      && partial_implied(tbl, idx.partial.as_ref(), &fact)
      && let Some(&(in_pred_idx, key_li)) = fact.in_map.get(idx.key_li[0].name.as_str())
    {
      let mut consumed = vec![in_pred_idx];
      if let Some(p_idx) = partial_consumed_idx(tbl, idx.partial.as_ref(), &fact) {
        consumed.push(p_idx);
      }
      let post = filter_remaining_by_idx(&table_pred_li, &consumed);
      return Some(MatchOut {
        access: TableAccess::UniqueIn {
          index_idx: idx_pos,
          key_expr_li: key_li.to_vec(),
        },
        consumed_li: consumed,
        post_filter_li: post,
        always_empty: false,
      });
    }
  }

  // 4. Composite / partial / ordered ZSet index scan (and `IN` on suffix).
  #[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
  struct ScanRank {
    eq_len: usize,
    bound_count: usize,
    order_matches: bool,
    exact_count: usize,
    partial: bool,
    index_only: bool,
    reuse_zset: bool,
  }
  struct Cand<'a> {
    rank: ScanRank,
    index_idx: usize,
    eq_len: usize,
    range: Option<IndexRange<RangeBound<'a>>>,
    in_col_pred: Option<(usize, &'a [BoundExpr<BoundStmt>])>,
    order: ScanOrder,
    superseded_consumed: Vec<usize>,
  }
  let mut cand_li: Vec<Cand<'_>> = Vec::new();

  for (idx_pos, idx) in tbl.index_li.iter().enumerate() {
    if !partial_implied(tbl, idx.partial.as_ref(), &fact) {
      continue;
    }

    let eq_len = idx
      .key_li
      .iter()
      .take_while(|k| fact.eq_map.contains_key(k.name.as_str()))
      .count();
    let mut superseded_consumed = Vec::new();
    let range = collect_range_bound(
      &fact,
      &idx.key_li[eq_len..],
      idx.partial.as_ref(),
      &mut superseded_consumed,
    );
    let in_col_pred = if range.is_none() && eq_len < idx.key_li.len() {
      fact.in_map.get(idx.key_li[eq_len].name.as_str()).copied()
    } else {
      None
    };

    let order = if in_col_pred.is_some() {
      // Multi-prefix IN preserves order only if ORDER BY is empty or covered by eq prefix.
      if order_li.is_empty()
        || order_li
          .iter()
          .all(|o| matches_col_expr(&o.expr, cs).is_some_and(|c| fact.eq_map.contains_key(c)))
      {
        ScanOrder::Forward
      } else {
        ScanOrder::Sort
      }
    } else {
      scan_order(idx, &fact, order_li, cs)
    };
    let order_matches = order != ScanOrder::Sort;
    if eq_len == 0
      && range.is_none()
      && in_col_pred.is_none()
      && (order_li.is_empty() || !order_matches)
    {
      continue;
    }

    let index_only = order_matches
      && used_col_set.is_some_and(|col_set| col_set.iter().all(|c| idx.member(tbl, c).is_some()));

    let (bound_count, exact_count) = if let Some(r) = &range {
      r.coverage()
    } else if in_col_pred.is_some() {
      (1, 1)
    } else {
      (0, 0)
    };
    let rank = ScanRank {
      eq_len,
      bound_count,
      order_matches,
      exact_count,
      partial: idx.partial.is_some(),
      index_only,
      reuse_zset: !idx.unique,
    };

    cand_li.push(Cand {
      rank,
      index_idx: idx_pos,
      eq_len,
      range,
      in_col_pred,
      order,
      superseded_consumed,
    });
  }

  if !cand_li.is_empty() {
    let best_pos = cand_li
      .iter()
      .enumerate()
      .max_by(|(_, a), (_, b)| a.rank.cmp(&b.rank))
      .map(|(i, _)| i)
      .expect("non-empty candidates");
    let best = &cand_li[best_pos];

    // Check for incomparable disjoint-column IndexScan tie -> AdaptiveScan (`ZLEXCOUNT`).
    if cs.is_only_ref
      && order_li.is_empty()
      && best.in_col_pred.is_none()
      && (best.rank.eq_len > 0 || best.rank.bound_count > 0)
    {
      let best_idx = &tbl.index_li[best.index_idx];
      let best_lead = best_idx.key_li[0].name.as_str();
      if let Some((alt_pos, _)) = cand_li.iter().enumerate().find(|(i, c)| {
        *i != best_pos
          && c.in_col_pred.is_none()
          && c.rank.eq_len == best.rank.eq_len
          && c.rank.bound_count == best.rank.bound_count
          && tbl.index_li[c.index_idx].key_li[0].name != best_lead
      }) {
        let mut adaptive = Vec::with_capacity(2);
        let mut any_empty = false;
        for pos in [best_pos, alt_pos] {
          let c = &cand_li[pos];
          let idx = &tbl.index_li[c.index_idx];
          let mut eq_expr_li = Vec::with_capacity(c.eq_len);
          let mut consumed = Vec::with_capacity(c.eq_len + 3);
          for k in &idx.key_li[..c.eq_len] {
            let (p_idx, ex, is_derived) = fact.eq_map[k.name.as_str()];
            eq_expr_li.push(ex.clone());
            if !is_derived {
              consumed.push(p_idx);
            }
          }
          consumed.extend(partial_consumed_idx(tbl, idx.partial.as_ref(), &fact));
          consumed.extend(&c.superseded_consumed);
          let cand_empty = c.range.as_ref().is_some_and(IndexRange::is_const_empty);
          any_empty |= cand_empty;
          let range = c.range.clone().map(|r| r.finish(&mut consumed));
          let post = filter_remaining_by_idx(&table_pred_li, &consumed);
          adaptive.push(AdaptiveCand {
            index_idx: c.index_idx,
            eq_expr_li,
            range,
            order: c.order,
            post_filter_li: post,
          });
        }
        let all_consumed: Vec<usize> = table_pred_li
          .iter()
          .filter(|(_, _, ready)| *ready)
          .map(|(i, ..)| *i)
          .collect();
        return Some(MatchOut {
          access: TableAccess::AdaptiveScan { cand_li: adaptive },
          consumed_li: all_consumed,
          post_filter_li: Vec::new(),
          always_empty: any_empty,
        });
      }
    }

    let b = cand_li.swap_remove(best_pos);
    let idx = &tbl.index_li[b.index_idx];
    let mut eq_expr_li = Vec::with_capacity(b.eq_len);
    let mut consumed = Vec::with_capacity(b.eq_len + 4);
    for k in &idx.key_li[..b.eq_len] {
      let (p_idx, ex, is_derived) = fact.eq_map[k.name.as_str()];
      eq_expr_li.push(ex.clone());
      if !is_derived {
        consumed.push(p_idx);
      }
    }
    consumed.extend(partial_consumed_idx(tbl, idx.partial.as_ref(), &fact));
    consumed.extend(b.superseded_consumed);

    if let Some((in_pred_idx, in_li)) = b.in_col_pred {
      consumed.push(in_pred_idx);
      let post = filter_remaining_by_idx(&table_pred_li, &consumed);
      return Some(MatchOut {
        access: TableAccess::IndexIn {
          index_idx: b.index_idx,
          eq_expr_li,
          in_expr_li: in_li.to_vec(),
          order: b.order,
        },
        consumed_li: consumed,
        post_filter_li: post,
        always_empty: false,
      });
    }

    let cand_empty = b.range.as_ref().is_some_and(IndexRange::is_const_empty);
    let access = TableAccess::IndexScan {
      index_idx: b.index_idx,
      eq_expr_li,
      range: b.range.map(|r| r.finish(&mut consumed)),
      order: b.order,
    };
    let post = filter_remaining_by_idx(&table_pred_li, &consumed);
    return Some(MatchOut {
      access,
      consumed_li: consumed,
      post_filter_li: post,
      always_empty: cand_empty,
    });
  }

  // 5. Primary-key ordered scan (`ORDER BY pk ASC|DESC`) without extra WHERE filters.
  if fact.eq_map.is_empty()
    && fact.in_map.is_empty()
    && fact.single_range.is_empty()
    && fact.tuple_range.is_empty()
    && order_li.len() == 1
    && matches_col_expr(&order_li[0].expr, cs) == Some(tbl.pk_col.as_str())
  {
    let post = filter_remaining_by_idx(&table_pred_li, &[]);
    return Some(MatchOut {
      access: TableAccess::PkScan {
        asc: order_li[0].asc,
      },
      consumed_li: Vec::new(),
      post_filter_li: post,
      always_empty: false,
    });
  }

  None
}

/// Attempt single-table `OR` index union when a top-level predicate is `a OR b ...`.
fn try_match_or_union(cs: &ColScope<'_>, mctx: &AccessMatchCtx<'_>) -> Option<MatchOut> {
  let (or_idx, or_pred) = mctx
    .ext_pred_li
    .iter()
    .enumerate()
    .find(|(idx, (p, derived))| {
      !*derived && !mctx.consumed_global[*idx] && matches!(p, Expr::Binary { op: BinOp::Or, .. })
    })?;
  let mut disjunct_li = Vec::new();
  split_or(&or_pred.0, &mut disjunct_li);
  if disjunct_li.len() < 2 {
    return None;
  }

  let mut base_pred_li: Vec<(BoundExpr<BoundStmt>, bool)> = Vec::new();
  let mut consumed_li = Vec::new();
  for (i, (p, derived)) in mctx.ext_pred_li.iter().enumerate() {
    if i != or_idx && !mctx.consumed_global[i] {
      base_pred_li.push((p.clone(), *derived));
      if !*derived {
        consumed_li.push(i);
      }
    }
  }
  consumed_li.push(or_idx);

  let mut branch_li = Vec::with_capacity(disjunct_li.len());
  let mut all_empty = true;
  for disj in disjunct_li {
    let mut sub_pred_li = base_pred_li.clone();
    let mut split_li = Vec::new();
    super::param::split_and(disj.clone(), &mut split_li);
    for sp in split_li {
      sub_pred_li.push((sp, false));
    }
    let sub_consumed = vec![false; sub_pred_li.len()];
    let sub_mctx = AccessMatchCtx {
      is_first_step: mctx.is_first_step,
      ext_pred_li: &sub_pred_li,
      consumed_global: &sub_consumed,
      order_li: &[],
      bound_alias_set: mctx.bound_alias_set,
      used_col_set: mctx.used_col_set,
    };
    let out = match_table_access(cs, &sub_mctx)?;
    all_empty &= out.always_empty;
    branch_li.push(TableStep {
      table: cs.tbl.name.clone(),
      alias: cs.alias.to_owned(),
      access: out.access,
      post_filter_li: out.post_filter_li,
    });
  }

  Some(MatchOut {
    access: TableAccess::Union { branch_li },
    consumed_li,
    post_filter_li: Vec::new(),
    always_empty: all_empty,
  })
}

fn scan_order(
  idx: &IndexDef,
  fact: &PredFact<'_>,
  order_li: &[BoundOrderItem<BoundStmt>],
  cs: &ColScope<'_>,
) -> ScanOrder {
  // Secondary members append an ascending PK when `idx.append_pk` is set.
  let pk_tail = idx
    .append_pk
    .then_some((cs.tbl.pk_col.as_str(), true, false));
  let mut key = idx
    .key_li
    .iter()
    .map(|k| (k.name.as_str(), k.asc, k.nulls_first))
    .chain(pk_tail)
    .filter(|(name, ..)| !fact.eq_map.contains_key(*name));
  let mut reverse = None;
  for ord in order_li {
    let Some(col) = matches_col_expr(&ord.expr, cs) else {
      return ScanOrder::Sort;
    };
    if fact.eq_map.contains_key(col) {
      continue;
    }
    let Some((name, asc, nulls_first)) = key.next() else {
      return ScanOrder::Sort;
    };
    let rev = ord.asc != asc;
    if name != col || reverse.is_some_and(|prev| prev != rev) {
      return ScanOrder::Sort;
    }
    if cs.tbl.col(name).is_some_and(|c| !c.not_null) && (ord.nulls_first != nulls_first) != rev {
      return ScanOrder::Sort;
    }
    reverse = Some(rev);
  }
  if reverse == Some(true) {
    ScanOrder::Reverse
  } else {
    ScanOrder::Forward
  }
}
