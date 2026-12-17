use crate::sql::ast::SqlType;
mod access;
mod batch;
pub(crate) mod count;
mod dml;
pub(in crate::kv) mod fold;
mod ir;
mod opt;
pub(crate) mod param;
mod pred;
mod rewrite;
pub(crate) mod scope;

use access::plan_table_ref;
use batch::{BatchPkCte, is_consumed_only_by_delete_using, try_extract_batch_pk_cte};
pub use count::{
  CountCombine, CountConst, CountGroupProj, CountLookup, CountLookupKind, CountPred,
  CountQueryPlan, CountViewDef, CountViewKind, GroupOrderItem, GroupOrderTarget, RangeBound,
};
use count::{for_each_count_plan_expr, try_plan_count_select};
use dml::{
  DeletePlanSpec, InsertPlanSpec, UpdatePlanSpec, plan_delete, plan_insert, plan_update,
  validate_dml_returning,
};
use fold::fold_expr;
use ihash::{HashMap, HashMapExt, HashSet, HashSetExt};
use ir::PlanCtx;
pub use ir::{
  AdaptiveCand, BoundConflict, BoundCte, BoundDelete, BoundInsert, BoundInsertSource, BoundSelect,
  BoundStmt, BoundUpdate, FnPlan, IndexBound, IndexRange, ScanOrder, StreamKeyCol, StreamPlan,
  TableAccess, TableStep,
};
pub(crate) use opt::optimize_bundle;
use param::split_and;
pub use param::{BoundAssign, BoundExpr, BoundOrderItem, BoundSelectItem};
use rewrite::{AliasRewriteCtx, rewrite_bound_expr};
use scope::{collect_used_col, pred_mentions_any_col};

use crate::{
  Error, Result,
  kv::{QueryCfg, UnboundedPolicy, schema::Catalog},
  span::Span,
  sql::ast::{
    Cte, Expr, FnDecl, FnRet, InsertSource, OrderItem, SelectItem, SelectStmt, Stmt, TableRef,
    Volatility,
  },
};

fn collect_outer_ref(ctx: &PlanCtx<'_>, ref_li: &[TableRef]) -> (HashSet<String>, HashSet<String>) {
  let mut outer_alias_set = ctx.outer_alias_set.clone();
  let mut outer_col_set = ctx.outer_col_set.clone();
  for r in ref_li {
    outer_alias_set.insert(r.alias.as_deref().unwrap_or(&r.name).to_owned());
    if let Some(tbl) = ctx.catalog.table(&r.name) {
      for c in &tbl.col_li {
        outer_col_set.insert(c.name.clone());
      }
    }
  }
  (outer_alias_set, outer_col_set)
}

/// Validate and bind a parsed [`FnDecl`] against `catalog`, enforcing query guardrails.
pub fn plan_fn(catalog: &Catalog, decl: &FnDecl, query: QueryCfg) -> Result<FnPlan> {
  let mutates = stmt_mutates(&decl.body);
  if decl.volatility != Volatility::Volatile && mutates {
    return Err(Error::plan(
      &decl.file,
      decl.span,
      format!(
        "function {} is declared STABLE/IMMUTABLE but contains mutating SQL",
        decl.name
      ),
    ));
  }
  let read_only = !mutates;
  let mut param_map = HashMap::with_capacity(decl.param_li.len());
  for (idx, p) in decl.param_li.iter().enumerate() {
    param_map.insert(p.name.as_str(), (idx as u32) + 1);
  }

  let empty_set = HashSet::new();
  let ctx = PlanCtx {
    catalog,
    file: &decl.file,
    param_map: &param_map,
    cte_set: &empty_set,
    outer_alias_set: &empty_set,
    outer_col_set: &empty_set,
  };
  let mut bound = plan_stmt(&ctx, &decl.body)?;

  let max_limit = decl.directive.max_limit.unwrap_or(query.max_limit);
  let mut limit_param_li = Vec::new();
  check_stmt_bounds(
    &decl.file,
    decl.span,
    &bound,
    max_limit,
    &mut limit_param_li,
  )?;

  let stream = if decl.directive.stream {
    let stream = plan_stream(catalog, decl, &bound)?;
    if let BoundStmt::Select(sel) = &mut bound {
      // An uncorrelated permission predicate guards the page, not each index entry.
      // Only lift top-level stream filters. Nested statements can have outer bindings.
      let scope = scope::Scope::new(catalog);
      for step in &mut sel.step_li {
        sel
          .const_filter_li
          .extend(step.post_filter_li.extract_if(.., |expr| {
            !scope::expr_any_free_col(expr, &scope, &mut |q, _, unshadowed| {
              q.is_some() || unshadowed
            })
          }));
      }
    }
    Some(stream)
  } else {
    check_unbounded_multi(catalog, decl, &bound, query.unbounded)?;
    None
  };

  Ok(FnPlan {
    trigger: decl.trigger,
    name: decl.name.clone(),
    file: decl.file.clone(),
    span: decl.span,
    param_li: decl.param_li.clone(),
    ret: decl.ret.clone(),
    read_only,
    strict: decl.strict,
    bounded: decl.directive.bounded,
    max_limit,
    limit_param_li,
    stream,
    body: bound,
  })
}

// A false head predicate may skip writes only along a single dependency chain.
// A final EXISTS observes exactly the last INSERT and yields false for an empty chain.
fn guarded_insert_chain(cte_li: &[Cte], main: &Stmt) -> bool {
  let from = |stmt: &Stmt, name: &str| {
    matches!(stmt,
    Stmt::Insert {source:InsertSource::Select(src),..}
    if matches!(src.from_li.as_slice(),[t] if t.name==name))
  };
  let Some(last) = cte_li.last() else {
    return false;
  };
  if !cte_li
    .windows(2)
    .all(|pair| from(&pair[1].stmt, &pair[0].name))
  {
    return false;
  }
  if from(main, &last.name) {
    return true;
  }
  cte_li.len() > 1 && selects_exists(main, &last.name)
}

pub(crate) fn selects_exists(main: &Stmt, source: &str) -> bool {
  let Stmt::Select(outer) = main else {
    return false;
  };
  let [
    SelectItem {
      expr: Expr::Exists(sub),
      ..
    },
  ] = outer.proj_li.as_slice()
  else {
    return false;
  };
  let plain = |s: &SelectStmt| {
    !s.distinct
      && s.where_pred.is_none()
      && s.group_by_li.is_empty()
      && s.order_li.is_empty()
      && s.limit.is_none()
      && s.offset.is_none()
  };
  plain(outer)
    && outer.from_li.is_empty()
    && matches!(sub.as_ref(),Stmt::Select(inner) if plain(inner) &&
      matches!(inner.from_li.as_slice(),[t] if t.name==source) &&
      matches!(inner.proj_li.as_slice(),[SelectItem{expr:Expr::Int(1),..}]))
}

fn plan_stmt(ctx: &PlanCtx<'_>, stmt: &Stmt) -> Result<BoundStmt> {
  match stmt {
    Stmt::With { cte_li, main } => {
      let mut bound_cte_li = Vec::with_capacity(cte_li.len());
      let mut local_cte_set = ctx.cte_set.clone();
      let mut batch_cte_map: HashMap<String, BatchPkCte> = HashMap::new();
      let mut dml_cte_set: HashSet<String> = HashSet::new();

      for (pos, cte) in cte_li.iter().enumerate() {
        // The parser normalizes public.t to t. Never let that alias a CTE.
        if ctx.catalog.table(&cte.name).is_some() || local_cte_set.contains(&cte.name) {
          return Err(Error::plan(
            ctx.file,
            Span { line: 1, col: 1 },
            format!("ambiguous CTE name {}", cte.name),
          ));
        }
        if matches!(cte.stmt.as_ref(), Stmt::With { .. }) {
          return Err(Error::plan(
            ctx.file,
            Span { line: 1, col: 1 },
            format!("nested WITH inside CTE {} is unsupported", cte.name),
          ));
        }
        let sub_ctx = PlanCtx {
          catalog: ctx.catalog,
          file: ctx.file,
          param_map: ctx.param_map,
          cte_set: &local_cte_set,
          outer_alias_set: ctx.outer_alias_set,
          outer_col_set: ctx.outer_col_set,
        };
        let planned = plan_stmt_with_batch(&sub_ctx, &cte.stmt, &batch_cte_map, &dml_cte_set)?;
        local_cte_set.insert(cte.name.clone());
        if matches!(planned, BoundStmt::Update(_) | BoundStmt::Delete(_)) {
          dml_cte_set.insert(cte.name.clone());
        }

        if let Some(batch) = try_extract_batch_pk_cte(ctx.catalog, &planned)
          && is_consumed_only_by_delete_using(&cte.name, &cte_li[pos + 1..], main)
        {
          batch_cte_map.insert(cte.name.clone(), batch);
          continue;
        }
        if let BoundStmt::Select(sel) = &planned
          && (!sel.step_li.is_empty()
            || sel.cte_source.is_some()
            || sel.distinct
            || sel.count_plan.is_some()
            || !sel.group_by_li.is_empty()
            || (!sel.const_filter_li.is_empty()
              && (pos != 0 || !guarded_insert_chain(cte_li, main)))
            || !sel.order_li.is_empty()
            || sel.limit.is_some()
            || sel.offset.is_some())
        {
          return Err(Error::plan(
            ctx.file,
            Span { line: 1, col: 1 },
            format!(
              "SELECT CTE {} only supports scalar/tuple projections without FROM/WHERE/ORDER/LIMIT",
              cte.name
            ),
          ));
        }
        bound_cte_li.push(BoundCte {
          name: cte.name.clone(),
          stmt: Box::new(planned),
        });
      }

      let main_ctx = PlanCtx {
        catalog: ctx.catalog,
        file: ctx.file,
        param_map: ctx.param_map,
        cte_set: &local_cte_set,
        outer_alias_set: ctx.outer_alias_set,
        outer_col_set: ctx.outer_col_set,
      };
      let bound_main = plan_stmt_with_batch(&main_ctx, main, &batch_cte_map, &dml_cte_set)?;
      Ok(BoundStmt::With {
        cte_li: bound_cte_li,
        main: Box::new(bound_main),
      })
    }
    _ => plan_stmt_with_batch(ctx, stmt, &HashMap::new(), &HashSet::new()),
  }
}

fn plan_stmt_with_batch(
  ctx: &PlanCtx<'_>,
  stmt: &Stmt,
  batch_cte_map: &HashMap<String, BatchPkCte>,
  dml_cte_set: &HashSet<String>,
) -> Result<BoundStmt> {
  match stmt {
    Stmt::With { .. } => plan_stmt(ctx, stmt),
    Stmt::Select(sel) => Ok(BoundStmt::Select(plan_select(ctx, sel)?)),
    Stmt::Insert {
      table,
      col_li,
      source,
      on_conflict,
      returning_li,
      span,
    } => plan_insert(
      ctx,
      dml_cte_set,
      InsertPlanSpec {
        table,
        col_li,
        source,
        on_conflict: on_conflict.as_ref(),
        returning_li,
        span: *span,
      },
    ),
    Stmt::Update {
      table,
      alias,
      set_li,
      from_li,
      where_pred,
      returning_li,
      span,
    } => {
      validate_dml_returning(ctx, returning_li, *span, "UPDATE")?;
      plan_update(
        ctx,
        UpdatePlanSpec {
          table,
          alias: alias.as_deref(),
          set_li,
          from_li,
          where_pred: where_pred.as_ref(),
          span: *span,
        },
      )
    }
    Stmt::Delete {
      table,
      alias,
      using_li,
      where_pred,
      returning_li,
      span,
    } => {
      validate_dml_returning(ctx, returning_li, *span, "DELETE")?;
      plan_delete(
        ctx,
        DeletePlanSpec {
          table,
          alias: alias.as_deref(),
          using_li,
          where_pred: where_pred.as_ref(),
          span: *span,
        },
        batch_cte_map,
      )
    }
  }
}

fn bind_expr(ctx: &PlanCtx<'_>, expr: &Expr, span: Span) -> Result<param::BoundExpr<BoundStmt>> {
  let bound = match expr {
    Expr::Param(idx) => Expr::Param(*idx),
    Expr::Col { qualifier, name } => {
      if qualifier.is_none()
        && let Some(&idx) = ctx.param_map.get(name.as_str())
      {
        Expr::Param(idx)
      } else {
        Expr::Col {
          qualifier: qualifier.clone(),
          name: name.clone(),
        }
      }
    }
    Expr::Int(v) => Expr::Int(*v),
    Expr::Str(s) => Expr::Str(s.clone()),
    Expr::Bool(b) => Expr::Bool(*b),
    Expr::Null => Expr::Null,
    Expr::NowEpoch => Expr::NowEpoch,
    Expr::Neg(inner) => Expr::Neg(Box::new(bind_expr(ctx, inner, span)?)),
    Expr::Not(inner) => Expr::Not(Box::new(bind_expr(ctx, inner, span)?)),
    Expr::Cast { expr, ty } => Expr::Cast {
      expr: Box::new(bind_expr(ctx, expr, span)?),
      ty: *ty,
    },
    Expr::Call { name, arg_li } => {
      let mut bound_li = Vec::with_capacity(arg_li.len());
      for a in arg_li {
        bound_li.push(bind_expr(ctx, a, span)?);
      }
      Expr::Call {
        name: name.clone(),
        arg_li: bound_li,
      }
    }
    Expr::CountDistinct(inner) => Expr::CountDistinct(Box::new(bind_expr(ctx, inner, span)?)),
    Expr::Binary { op, lhs, rhs } => Expr::Binary {
      op: *op,
      lhs: Box::new(bind_expr(ctx, lhs, span)?),
      rhs: Box::new(bind_expr(ctx, rhs, span)?),
    },
    Expr::IsNull { expr, negated } => Expr::IsNull {
      expr: Box::new(bind_expr(ctx, expr, span)?),
      negated: *negated,
    },
    Expr::In {
      expr,
      list,
      negated,
    } => {
      let mut bound_li = Vec::with_capacity(list.len());
      for e in list {
        bound_li.push(bind_expr(ctx, e, span)?);
      }
      Expr::In {
        expr: Box::new(bind_expr(ctx, expr, span)?),
        list: bound_li,
        negated: *negated,
      }
    }
    Expr::Tuple(li) => {
      let mut bound_li = Vec::with_capacity(li.len());
      for e in li {
        bound_li.push(bind_expr(ctx, e, span)?);
      }
      Expr::Tuple(bound_li)
    }
    Expr::Subquery(sub) => {
      if stmt_mutates(sub) {
        return Err(Error::plan(
          ctx.file,
          span,
          "mutating statements are not allowed in scalar subqueries",
        ));
      }
      Expr::Subquery(Box::new(plan_stmt(ctx, sub)?))
    }
    Expr::Exists(sub) => {
      if stmt_mutates(sub) {
        return Err(Error::plan(
          ctx.file,
          span,
          "mutating statements are not allowed in EXISTS subqueries",
        ));
      }
      Expr::Exists(Box::new(plan_stmt(ctx, sub)?))
    }
  };
  fold_expr(bound, ctx.file, span)
}

fn bind_select_item_li(
  ctx: &PlanCtx<'_>,
  item_li: &[SelectItem],
  span: Span,
) -> Result<Vec<param::BoundSelectItem<BoundStmt>>> {
  let mut out = Vec::with_capacity(item_li.len());
  for item in item_li {
    out.push(SelectItem {
      expr: bind_expr(ctx, &item.expr, span)?,
      alias: item.alias.clone(),
    });
  }
  Ok(out)
}

fn bind_order_item_li(
  ctx: &PlanCtx<'_>,
  order_li: &[OrderItem],
  span: Span,
) -> Result<Vec<param::BoundOrderItem<BoundStmt>>> {
  let mut out = Vec::with_capacity(order_li.len());
  for ord in order_li {
    out.push(OrderItem {
      expr: bind_expr(ctx, &ord.expr, span)?,
      asc: ord.asc,
      nulls_first: ord.nulls_first,
    });
  }
  Ok(out)
}

fn plan_select(ctx: &PlanCtx<'_>, sel: &SelectStmt) -> Result<BoundSelect> {
  let (outer_alias_set, outer_col_set) = collect_outer_ref(ctx, &sel.from_li);
  let sub_ctx = PlanCtx {
    catalog: ctx.catalog,
    file: ctx.file,
    param_map: ctx.param_map,
    cte_set: ctx.cte_set,
    outer_alias_set: &outer_alias_set,
    outer_col_set: &outer_col_set,
  };
  let proj_li = bind_select_item_li(&sub_ctx, &sel.proj_li, sel.span)?;
  for item in &proj_li {
    validate_agg(ctx, &item.expr, sel.span)?;
  }
  let mut group_by_li = Vec::with_capacity(sel.group_by_li.len());
  for g in &sel.group_by_li {
    group_by_li.push(bind_expr(&sub_ctx, g, sel.span)?);
  }
  let order_li = bind_order_item_li(&sub_ctx, &sel.order_li, sel.span)?;
  let limit = sel
    .limit
    .as_ref()
    .map(|e| bind_expr(&sub_ctx, e, sel.span))
    .transpose()?;
  let offset = sel
    .offset
    .as_ref()
    .map(|e| bind_expr(&sub_ctx, e, sel.span))
    .transpose()?;

  if sel.from_li.is_empty() {
    let mut const_filter_li = Vec::new();
    if let Some(wp) = &sel.where_pred {
      let bound_wp = bind_expr(&sub_ctx, wp, sel.span)?;
      split_and(bound_wp, &mut const_filter_li);
    }
    let always_empty = const_filter_li
      .iter()
      .any(|p| matches!(p, Expr::Bool(false) | Expr::Null));
    return Ok(BoundSelect {
      span: sel.span,
      distinct: sel.distinct,
      proj_li,
      cte_source: None,
      const_filter_li,
      step_li: Vec::new(),
      group_by_li,
      order_li,
      limit,
      offset,
      always_empty,
      count_plan: None,
    });
  }

  if sel.from_li.len() == 1 && ctx.cte_set.contains(&sel.from_li[0].name) {
    if sel.distinct
      || sel.where_pred.is_some()
      || !sel.group_by_li.is_empty()
      || !sel.order_li.is_empty()
      || sel.limit.is_some()
      || sel.offset.is_some()
    {
      return Err(Error::plan(
        ctx.file,
        sel.span,
        format!(
          "SELECT FROM CTE {} only supports unfiltered projections without DISTINCT/WHERE/GROUP/ORDER/LIMIT/OFFSET",
          sel.from_li[0].name
        ),
      ));
    }
    let cte_name = sel.from_li[0].name.clone();
    let mut proj_li = proj_li;
    let mut order_li = order_li;
    if let Some(alias) = &sel.from_li[0].alias
      && alias != &cte_name
    {
      let rctx = AliasRewriteCtx {
        file: ctx.file,
        span: sel.span,
        old_alias: alias,
        new_alias: &cte_name,
      };
      for item in &mut proj_li {
        rewrite_bound_expr(&mut item.expr, &rctx, false)?;
      }
      for ord in &mut order_li {
        rewrite_bound_expr(&mut ord.expr, &rctx, false)?;
      }
    }
    return Ok(BoundSelect {
      span: sel.span,
      distinct: false,
      proj_li,
      cte_source: Some(cte_name),
      const_filter_li: Vec::new(),
      step_li: Vec::new(),
      group_by_li,
      order_li,
      limit,
      offset: None,
      always_empty: false,
      count_plan: None,
    });
  }

  let mut raw_pred_li = Vec::new();
  if let Some(wp) = &sel.where_pred {
    let bound_wp = bind_expr(&sub_ctx, wp, sel.span)?;
    split_and(bound_wp, &mut raw_pred_li);
  }
  for t_ref in &sel.from_li {
    if let Some(on_pred) = &t_ref.join_on {
      let bound_on = bind_expr(&sub_ctx, on_pred, sel.span)?;
      split_and(bound_on, &mut raw_pred_li);
    }
  }

  let mut const_filter_li = Vec::new();
  let mut pred_li = Vec::with_capacity(raw_pred_li.len());
  for p in raw_pred_li {
    if matches!(p, Expr::Bool(true)) {
      continue;
    }
    if pred_mentions_any_col(&p) {
      pred_li.push(p);
    } else {
      const_filter_li.push(p);
    }
  }
  let const_empty = const_filter_li
    .iter()
    .any(|p| matches!(p, Expr::Bool(false) | Expr::Null));

  if let Some((count_plan, count_empty)) = try_plan_count_select(
    ctx,
    sel,
    &proj_li,
    &pred_li,
    &group_by_li,
    &order_li,
    const_empty,
  )? {
    return Ok(BoundSelect {
      span: sel.span,
      distinct: false,
      proj_li,
      cte_source: None,
      const_filter_li,
      step_li: Vec::new(),
      group_by_li,
      order_li,
      limit,
      offset,
      always_empty: const_empty || count_empty,
      count_plan: Some(Box::new(count_plan)),
    });
  }

  let used_col_map = collect_used_col(ctx.catalog, &proj_li, &sel.from_li, &pred_li, &order_li);
  let (step_li, bound_empty) = plan_table_ref(
    ctx,
    &sel.from_li,
    &pred_li,
    &order_li,
    &used_col_map,
    sel.span,
  )?;

  Ok(BoundSelect {
    span: sel.span,
    distinct: sel.distinct,
    proj_li,
    cte_source: None,
    const_filter_li,
    step_li,
    group_by_li,
    order_li,
    limit,
    offset,
    always_empty: const_empty || bound_empty,
    count_plan: None,
  })
}

fn validate_agg(ctx: &PlanCtx<'_>, expr: &param::BoundExpr<BoundStmt>, span: Span) -> Result<()> {
  let mut cur = expr;
  while let Expr::Cast { expr: inner, .. } = cur {
    cur = inner;
  }
  if let Expr::Call { name, arg_li } = cur
    && matches!(name.as_str(), "min" | "max" | "sum")
    && arg_li.len() != 1
  {
    return Err(Error::plan(
      ctx.file,
      span,
      format!("{} requires exactly 1 argument", name.to_uppercase()),
    ));
  }
  Ok(())
}

fn stmt_mutates(stmt: &Stmt) -> bool {
  match stmt {
    Stmt::With { cte_li, main } => {
      cte_li.iter().any(|c| stmt_mutates(&c.stmt)) || stmt_mutates(main)
    }
    Stmt::Select(_) => false,
    Stmt::Insert { .. } | Stmt::Update { .. } | Stmt::Delete { .. } => true,
  }
}

fn check_bound_expr(
  file: &str,
  span: Span,
  expr: &param::BoundExpr<BoundStmt>,
  max_v: Option<u32>,
  label: &str,
  param_li: Option<&mut Vec<usize>>,
) -> Result<()> {
  let mut cur = expr;
  while let Expr::Cast { expr: inner, .. } = cur {
    cur = inner;
  }
  match cur {
    Expr::Int(v) => {
      if i64::try_from(*v).is_err() {
        return Err(Error::plan(file, span, format!("{label} exceeds bigint")));
      }
      if let Some(max_v) = max_v
        && *v > u128::from(max_v)
      {
        return Err(Error::plan(
          file,
          span,
          format!("{label} {v} exceeds configured max ({max_v})"),
        ));
      }
    }
    Expr::Neg(inner) if matches!(inner.as_ref(), Expr::Int(_)) => {
      return Err(Error::plan(
        file,
        span,
        format!("{label} must not be negative"),
      ));
    }
    Expr::Param(idx) => {
      if let Some(li) = param_li {
        let pos = (*idx as usize) - 1;
        if !li.contains(&pos) {
          li.push(pos);
        }
      }
    }
    _ => {}
  }
  Ok(())
}

fn check_expr_subquery_bounds(
  file: &str,
  span: Span,
  expr: &param::BoundExpr<BoundStmt>,
  max_limit: u32,
  limit_param_li: &mut Vec<usize>,
) -> Result<()> {
  match expr {
    Expr::Neg(e) | Expr::Not(e) | Expr::Cast { expr: e, .. } | Expr::IsNull { expr: e, .. } => {
      check_expr_subquery_bounds(file, span, e, max_limit, limit_param_li)
    }
    Expr::Binary { lhs, rhs, .. } => {
      check_expr_subquery_bounds(file, span, lhs, max_limit, limit_param_li)?;
      check_expr_subquery_bounds(file, span, rhs, max_limit, limit_param_li)
    }
    Expr::In { expr: e, list, .. } => {
      check_expr_subquery_bounds(file, span, e, max_limit, limit_param_li)?;
      for item in list {
        check_expr_subquery_bounds(file, span, item, max_limit, limit_param_li)?;
      }
      Ok(())
    }
    Expr::Call { arg_li, .. } | Expr::Tuple(arg_li) => {
      for item in arg_li {
        check_expr_subquery_bounds(file, span, item, max_limit, limit_param_li)?;
      }
      Ok(())
    }
    Expr::Subquery(sub) | Expr::Exists(sub) => {
      check_stmt_bounds(file, span, sub, max_limit, limit_param_li)
    }
    _ => Ok(()),
  }
}

fn check_step_subquery_bounds(
  file: &str,
  span: Span,
  step_li: &[TableStep],
  max_limit: u32,
  limit_param_li: &mut Vec<usize>,
) -> Result<()> {
  for step in step_li {
    for p in &step.post_filter_li {
      check_expr_subquery_bounds(file, span, p, max_limit, limit_param_li)?;
    }
    if let TableAccess::Union { branch_li } = &step.access {
      check_step_subquery_bounds(file, span, branch_li, max_limit, limit_param_li)?;
    }
  }
  Ok(())
}

fn check_stmt_bounds(
  file: &str,
  span: Span,
  stmt: &BoundStmt,
  max_limit: u32,
  limit_param_li: &mut Vec<usize>,
) -> Result<()> {
  match stmt {
    BoundStmt::With { cte_li, main } => {
      for c in cte_li {
        check_stmt_bounds(file, span, &c.stmt, max_limit, limit_param_li)?;
      }
      check_stmt_bounds(file, span, main, max_limit, limit_param_li)
    }
    BoundStmt::Select(sel) => {
      if let Some(lim) = &sel.limit {
        check_bound_expr(
          file,
          span,
          lim,
          Some(max_limit),
          "LIMIT",
          Some(limit_param_li),
        )?;
      }
      if let Some(off) = &sel.offset {
        check_bound_expr(file, span, off, None, "OFFSET", None)?;
      }
      for p in &sel.const_filter_li {
        check_expr_subquery_bounds(file, span, p, max_limit, limit_param_li)?;
      }
      for p in &sel.proj_li {
        check_expr_subquery_bounds(file, span, &p.expr, max_limit, limit_param_li)?;
      }
      if let Some(cp) = &sel.count_plan {
        let mut res = Ok(());
        for_each_count_plan_expr(cp, &mut |e| {
          if res.is_ok() {
            res = check_expr_subquery_bounds(file, span, e, max_limit, limit_param_li);
          }
        });
        res?;
      }
      check_step_subquery_bounds(file, span, &sel.step_li, max_limit, limit_param_li)
    }
    BoundStmt::Delete(del) => {
      if let Some(lim) = &del.limit {
        check_bound_expr(
          file,
          span,
          lim,
          Some(max_limit),
          "LIMIT",
          Some(limit_param_li),
        )?;
      }
      check_step_subquery_bounds(file, span, &del.step_li, max_limit, limit_param_li)
    }
    BoundStmt::Update(upd) => {
      check_step_subquery_bounds(file, span, &upd.step_li, max_limit, limit_param_li)
    }
    BoundStmt::Insert(_) => Ok(()),
  }
}

fn select_is_ungrouped_agg(sel: &BoundSelect) -> bool {
  let [item] = sel.proj_li.as_slice() else {
    return false;
  };
  let mut cur = &item.expr;
  while let Expr::Cast { expr, .. } = cur {
    cur = expr;
  }
  sel.group_by_li.is_empty()
    && (matches!(cur, Expr::CountDistinct(_))
      || matches!(cur, Expr::Call { name, .. } if matches!(name.as_str(), "count" | "min" | "max" | "sum")))
}

fn check_unbounded_multi(
  _catalog: &Catalog,
  decl: &FnDecl,
  bound: &BoundStmt,
  policy: UnboundedPolicy,
) -> Result<()> {
  if policy == UnboundedPolicy::Allow
    || decl.directive.bounded
    || !matches!(decl.ret, FnRet::Table(_) | FnRet::SetOf(_))
    || bound.is_singleton()
  {
    return Ok(());
  }
  let mut cur = bound;
  while let BoundStmt::With { main, .. } = cur {
    cur = main;
  }
  let BoundStmt::Select(sel) = cur else {
    return Ok(());
  };
  if sel.limit.is_some()
    || sel.always_empty
    || (sel.step_li.is_empty() && sel.cte_source.is_none() && sel.count_plan.is_none())
    || select_is_ungrouped_agg(sel)
  {
    return Ok(());
  }
  let msg = format!(
    "unbounded multi-row query in `{}`: add LIMIT, -- @stream, or -- @bounded",
    decl.name
  );
  match policy {
    UnboundedPolicy::Error => Err(Error::plan(&decl.file, decl.span, msg)),
    UnboundedPolicy::Warn => {
      eprintln!("warning: {} ({}:{})", msg, decl.file, decl.span.line);
      Ok(())
    }
    UnboundedPolicy::Allow => Ok(()),
  }
}

fn plan_stream(catalog: &Catalog, decl: &FnDecl, bound: &BoundStmt) -> Result<StreamPlan> {
  if !matches!(decl.ret, FnRet::Table(_) | FnRet::SetOf(_)) {
    return Err(Error::plan(
      &decl.file,
      decl.span,
      format!(
        "@stream on `{}` requires RETURNS TABLE or RETURNS SETOF",
        decl.name
      ),
    ));
  }
  let BoundStmt::Select(sel) = bound else {
    return Err(Error::plan(
      &decl.file,
      decl.span,
      format!(
        "@stream on `{}` requires a single SELECT statement without WITH",
        decl.name
      ),
    ));
  };
  if sel.distinct
    || sel.limit.is_some()
    || sel.offset.is_some()
    || sel.cte_source.is_some()
    || sel.count_plan.is_some()
    || !sel.group_by_li.is_empty()
    || sel.step_li.is_empty()
    || sel.order_li.is_empty()
  {
    return Err(Error::plan(
      &decl.file,
      decl.span,
      format!(
        "@stream on `{}` requires ORDER BY without DISTINCT, LIMIT, OFFSET, or CTE source",
        decl.name
      ),
    ));
  }
  if sel.step_li[1..].iter().any(|s| {
    !matches!(
      s.access,
      TableAccess::PkGet { .. } | TableAccess::UniqueGet { .. }
    )
  }) {
    return Err(Error::plan(
      &decl.file,
      decl.span,
      format!(
        "@stream on `{}` only supports 1-to-1 PK/UNIQUE joins after primary scan",
        decl.name
      ),
    ));
  }

  let step0 = &sel.step_li[0];
  let tbl = catalog.table(&step0.table).ok_or_else(|| {
    Error::plan(
      &decl.file,
      decl.span,
      format!("unknown table {}", step0.table),
    )
  })?;

  let mut order_col_li = Vec::with_capacity(sel.order_li.len());
  for ord in &sel.order_li {
    let Expr::Col { qualifier, name } = &ord.expr else {
      return Err(Error::plan(
        &decl.file,
        decl.span,
        format!(
          "@stream on `{}` requires plain column references in ORDER BY",
          decl.name
        ),
      ));
    };
    if qualifier.as_deref().is_some_and(|q| q != step0.alias) {
      return Err(Error::plan(
        &decl.file,
        decl.span,
        format!(
          "@stream ORDER BY column `{name}` must belong to `{}`",
          step0.alias
        ),
      ));
    }
    let col_def = tbl.col(name).ok_or_else(|| {
      Error::plan(
        &decl.file,
        decl.span,
        format!("unknown column {}.{}", tbl.name, name),
      )
    })?;
    if !col_def.not_null {
      return Err(Error::plan(
        &decl.file,
        decl.span,
        format!(
          "@stream ORDER BY column `{}.{}` must be NOT NULL",
          tbl.name, name
        ),
      ));
    }
    if col_def.ty == SqlType::Inet {
      return Err(Error::plan(
        &decl.file,
        decl.span,
        format!(
          "@stream cursor column `{}.{}` cannot be INET",
          tbl.name, name
        ),
      ));
    }
    order_col_li.push((name.as_str(), col_def.ty, !ord.asc));
  }

  let mut covered_set: HashSet<&str> = order_col_li.iter().map(|(c, ..)| *c).collect();
  match &step0.access {
    TableAccess::PkScan { .. } => {
      if order_col_li.len() != 1 || order_col_li[0].0 != tbl.pk_col {
        return Err(Error::plan(
          &decl.file,
          decl.span,
          format!(
            "@stream PkScan on `{}` requires ORDER BY {}",
            decl.name, tbl.pk_col
          ),
        ));
      }
    }
    TableAccess::IndexScan {
      index_idx,
      eq_expr_li,
      order,
      ..
    } => {
      if !matches!(order, ScanOrder::Forward | ScanOrder::Reverse) {
        return Err(Error::plan(
          &decl.file,
          decl.span,
          format!(
            "@stream on `{}` cannot use an unordered scan requiring Sort",
            decl.name
          ),
        ));
      }
      let idx = &tbl.index_li[*index_idx];
      for eq_col in &idx.key_li[..eq_expr_li.len()] {
        covered_set.insert(eq_col.name.as_str());
      }
      let rem_li = &idx.key_li[eq_expr_li.len()..];
      if order_col_li.len() > rem_li.len() + usize::from(idx.append_pk) {
        return Err(Error::plan(
          &decl.file,
          decl.span,
          format!("@stream ORDER BY exceeds keys of index {}", idx.name),
        ));
      }
      for (pos, (col_name, ..)) in order_col_li.iter().enumerate() {
        let ok = if pos < rem_li.len() {
          rem_li[pos].name == *col_name
        } else {
          idx.append_pk && *col_name == tbl.pk_col
        };
        if !ok {
          return Err(Error::plan(
            &decl.file,
            decl.span,
            format!(
              "@stream ORDER BY column `{col_name}` does not align with index `{}` prefix",
              idx.name
            ),
          ));
        }
      }
    }
    _ => {
      return Err(Error::plan(
        &decl.file,
        decl.span,
        format!(
          "@stream on `{}` requires an ordered PkScan or IndexScan access path",
          decl.name
        ),
      ));
    }
  }

  let total_order_ok = covered_set.contains(tbl.pk_col.as_str())
    || tbl.index_li.iter().any(|idx| {
      idx.unique
        && idx.partial.is_none()
        && idx.key_li.iter().all(|k| {
          covered_set.contains(k.name.as_str()) && tbl.col(&k.name).is_some_and(|c| c.not_null)
        })
    });
  if !total_order_ok {
    return Err(Error::plan(
      &decl.file,
      decl.span,
      format!(
        "@stream on `{}` requires a total order including PK `{}` or a full non-null UNIQUE key",
        decl.name, tbl.pk_col
      ),
    ));
  }

  let qual = (step0.alias != step0.table).then(|| step0.alias.clone());
  let mut key_li = Vec::with_capacity(order_col_li.len());
  for (col_name, ty, desc) in order_col_li {
    let proj_idx = sel.proj_li.iter().position(|item| {
      matches!(
        &item.expr,
        Expr::Col { qualifier, name }
          if name == col_name && qualifier.as_deref().is_none_or(|q| q == step0.alias)
      )
    });
    key_li.push(StreamKeyCol {
      col: col_name.to_owned(),
      ty,
      desc,
      proj_idx,
      expr: Expr::Col {
        qualifier: qual.clone(),
        name: col_name.to_owned(),
      },
    });
  }
  let uniform_dir = key_li.iter().all(|k| !k.desc) || key_li.iter().all(|k| k.desc);
  Ok(StreamPlan {
    key_li,
    uniform_dir,
  })
}
