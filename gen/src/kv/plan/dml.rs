use ihash::{HashMap, HashMapExt, HashSet};

use super::{
  BoundConflict, BoundDelete, BoundExpr, BoundInsert, BoundInsertSource, BoundStmt, BoundUpdate,
  PlanCtx,
  access::plan_table_ref,
  batch::{BatchPkCte, is_pk_join_eq},
  bind_expr, bind_select_item_li, collect_outer_ref,
  param::split_and,
  rewrite::{
    AliasRewriteCtx, BatchRewriteCtx, BatchRewriteState, rewrite_bound_expr, rewrite_step_expr_li,
  },
};
use crate::{
  Error, Result,
  span::Span,
  sql::ast::{Assign, ConflictAction, Expr, InsertSource, OnConflict, SelectItem, TableRef},
};

pub(super) struct InsertPlanSpec<'a> {
  pub table: &'a str,
  pub col_li: &'a [String],
  pub source: &'a InsertSource,
  pub on_conflict: Option<&'a OnConflict>,
  pub returning_li: &'a [SelectItem],
  pub span: Span,
}

pub(super) struct UpdatePlanSpec<'a> {
  pub table: &'a str,
  pub alias: Option<&'a str>,
  pub set_li: &'a [Assign],
  pub from_li: &'a [TableRef],
  pub where_pred: Option<&'a Expr>,
  pub span: Span,
}

pub(super) struct DeletePlanSpec<'a> {
  pub table: &'a str,
  pub alias: Option<&'a str>,
  pub using_li: &'a [TableRef],
  pub where_pred: Option<&'a Expr>,
  pub span: Span,
}

pub(super) fn plan_insert(
  ctx: &PlanCtx<'_>,
  dml_cte_set: &HashSet<String>,
  spec: InsertPlanSpec<'_>,
) -> Result<BoundStmt> {
  let InsertPlanSpec {
    table,
    col_li,
    source,
    on_conflict,
    returning_li,
    span,
  } = spec;
  let Some(tbl) = ctx.catalog.table(table) else {
    return Err(Error::plan(
      ctx.file,
      span,
      format!("unknown table {table}"),
    ));
  };
  if col_li.is_empty() {
    return Err(Error::plan(
      ctx.file,
      span,
      format!("INSERT INTO {table} requires an explicit column list"),
    ));
  }
  for col in col_li {
    if tbl.col(col).is_none() {
      return Err(Error::plan(
        ctx.file,
        span,
        format!("unknown column {table}.{col}"),
      ));
    }
  }

  let bound_source = match source {
    InsertSource::Values(val_li) => {
      if col_li.len() != val_li.len() {
        return Err(Error::plan(
          ctx.file,
          span,
          format!(
            "INSERT INTO {table} column count ({}) does not match VALUES count ({})",
            col_li.len(),
            val_li.len()
          ),
        ));
      }
      let mut bound_li = Vec::with_capacity(val_li.len());
      for ex in val_li {
        bound_li.push(bind_expr(ctx, ex, span)?);
      }
      BoundInsertSource::Values(bound_li)
    }
    InsertSource::Select(sel) => {
      if sel.distinct
        || sel.where_pred.is_some()
        || !sel.order_li.is_empty()
        || sel.limit.is_some()
        || sel.offset.is_some()
      {
        return Err(Error::plan(
          ctx.file,
          span,
          "INSERT ... SELECT only supports unfiltered CTE projections without DISTINCT/WHERE/ORDER/LIMIT/OFFSET",
        ));
      }
      if col_li.len() != sel.proj_li.len() {
        return Err(Error::plan(
          ctx.file,
          span,
          format!(
            "INSERT INTO {table} column count ({}) does not match SELECT projection count ({})",
            col_li.len(),
            sel.proj_li.len()
          ),
        ));
      }
      let mut cte_li = Vec::with_capacity(sel.from_li.len());
      let mut alias_pair_li = Vec::new();
      for t_ref in &sel.from_li {
        if !ctx.cte_set.contains(&t_ref.name) {
          return Err(Error::plan(
            ctx.file,
            span,
            format!(
              "INSERT ... SELECT only supports CTE sources, got {}",
              t_ref.name
            ),
          ));
        }
        if dml_cte_set.contains(&t_ref.name) {
          return Err(Error::plan(
            ctx.file,
            span,
            format!(
              "INSERT ... SELECT does not support multi-row UPDATE/DELETE CTE {}",
              t_ref.name
            ),
          ));
        }
        if let Some(alias) = &t_ref.alias
          && alias != &t_ref.name
        {
          alias_pair_li.push((alias.as_str(), t_ref.name.as_str()));
        }
        cte_li.push(t_ref.name.clone());
      }
      let mut proj_li = Vec::with_capacity(sel.proj_li.len());
      for p in &sel.proj_li {
        let mut bound = bind_expr(ctx, &p.expr, span)?;
        for &(old_a, new_a) in &alias_pair_li {
          let rctx = AliasRewriteCtx {
            file: ctx.file,
            span,
            old_alias: old_a,
            new_alias: new_a,
          };
          rewrite_bound_expr(&mut bound, &rctx, false)?;
        }
        proj_li.push(bound);
      }
      BoundInsertSource::CteSelect { cte_li, proj_li }
    }
  };

  let conflict = if let Some(oc) = on_conflict {
    let action = match &oc.action {
      ConflictAction::Nothing => ConflictAction::Nothing,
      ConflictAction::Select => ConflictAction::Select,
      ConflictAction::Update { set_li, where_pred } => {
        let mut bound_set = Vec::with_capacity(set_li.len());
        for assign in set_li {
          if tbl.col(&assign.col).is_none() {
            return Err(Error::plan(
              ctx.file,
              span,
              format!("unknown column {table}.{}", assign.col),
            ));
          }
          if assign.col == tbl.pk_col {
            return Err(Error::plan(
              ctx.file,
              span,
              format!("updating primary key {table}.{} is unsupported", tbl.pk_col),
            ));
          }
          bound_set.push(Assign {
            col: assign.col.clone(),
            val: bind_expr(ctx, &assign.val, span)?,
          });
        }
        let bound_wp = where_pred
          .as_ref()
          .map(|wp| bind_expr(ctx, wp, span))
          .transpose()?;
        ConflictAction::Update {
          set_li: bound_set,
          where_pred: bound_wp,
        }
      }
    };

    let index_idx = if oc.target_col_li.len() == 1 && oc.target_col_li[0] == tbl.pk_col {
      None
    } else {
      let Some(found) = tbl.index_li.iter().position(|idx| {
        idx.unique
          && idx.partial.is_none()
          && idx.key_li.len() == oc.target_col_li.len()
          && idx
            .key_li
            .iter()
            .zip(oc.target_col_li.iter())
            .all(|(k, t)| k.name == *t)
      }) else {
        return Err(Error::plan(
          ctx.file,
          span,
          format!(
            "ON CONFLICT ({}) does not match any UNIQUE index on {}",
            oc.target_col_li.join(", "),
            table
          ),
        ));
      };
      Some(found)
    };
    Some(BoundConflict { index_idx, action })
  } else {
    None
  };

  Ok(BoundStmt::Insert(BoundInsert {
    table: table.to_owned(),
    col_li: col_li.to_vec(),
    source: bound_source,
    conflict,
    returning_li: bind_select_item_li(ctx, returning_li, span)?,
  }))
}

fn bind_and_split_pred_li(
  sub_ctx: &PlanCtx<'_>,
  expr: &Expr,
  cte_alias_pair_li: &[(&str, &str)],
  span: Span,
  out: &mut Vec<BoundExpr<BoundStmt>>,
) -> Result<()> {
  let mut bound = bind_expr(sub_ctx, expr, span)?;
  for &(old_a, new_a) in cte_alias_pair_li {
    let rctx = AliasRewriteCtx {
      file: sub_ctx.file,
      span,
      old_alias: old_a,
      new_alias: new_a,
    };
    rewrite_bound_expr(&mut bound, &rctx, false)?;
  }
  split_and(bound, out);
  Ok(())
}

pub(super) fn plan_update(ctx: &PlanCtx<'_>, spec: UpdatePlanSpec<'_>) -> Result<BoundStmt> {
  let Some(tbl) = ctx.catalog.table(spec.table) else {
    return Err(Error::plan(
      ctx.file,
      spec.span,
      format!("unknown table {}", spec.table),
    ));
  };
  let mut cte_ref_li = Vec::new();
  let mut cte_alias_pair_li = Vec::new();
  let mut ref_li = vec![TableRef {
    name: spec.table.to_owned(),
    alias: spec.alias.map(str::to_owned),
    join_on: None,
  }];
  for r in spec.from_li {
    if ctx.cte_set.contains(&r.name) {
      if let Some(alias) = &r.alias
        && alias != &r.name
      {
        cte_alias_pair_li.push((alias.as_str(), r.name.as_str()));
      }
      cte_ref_li.push(r.name.clone());
    } else {
      ref_li.push(r.clone());
    }
  }
  let (outer_alias_set, outer_col_set) = collect_outer_ref(ctx, &ref_li);
  let sub_ctx = PlanCtx {
    catalog: ctx.catalog,
    file: ctx.file,
    param_map: ctx.param_map,
    cte_set: ctx.cte_set,
    outer_alias_set: &outer_alias_set,
    outer_col_set: &outer_col_set,
  };

  let mut assign_li = Vec::with_capacity(spec.set_li.len());
  for a in spec.set_li {
    if tbl.col(&a.col).is_none() {
      return Err(Error::plan(
        ctx.file,
        spec.span,
        format!("unknown column {}.{}", spec.table, a.col),
      ));
    }
    if a.col == tbl.pk_col {
      return Err(Error::plan(
        ctx.file,
        spec.span,
        format!(
          "updating primary key {}.{} is unsupported",
          spec.table, tbl.pk_col
        ),
      ));
    }
    let mut val = bind_expr(&sub_ctx, &a.val, spec.span)?;
    for &(old_a, new_a) in &cte_alias_pair_li {
      let rctx = AliasRewriteCtx {
        file: ctx.file,
        span: spec.span,
        old_alias: old_a,
        new_alias: new_a,
      };
      rewrite_bound_expr(&mut val, &rctx, false)?;
    }
    assign_li.push((a.col.clone(), val));
  }

  let mut pred_li = Vec::new();
  if let Some(wp) = spec.where_pred {
    bind_and_split_pred_li(&sub_ctx, wp, &cte_alias_pair_li, spec.span, &mut pred_li)?;
  }
  for r in spec.from_li {
    if let Some(on_pred) = &r.join_on {
      bind_and_split_pred_li(
        &sub_ctx,
        on_pred,
        &cte_alias_pair_li,
        spec.span,
        &mut pred_li,
      )?;
    }
  }
  let needed = HashMap::new();
  let (step_li, _) = plan_table_ref(ctx, &ref_li, &pred_li, &[], &needed, spec.span)?;

  Ok(BoundStmt::Update(BoundUpdate {
    table: spec.table.to_owned(),
    alias: spec.alias.unwrap_or(spec.table).to_owned(),
    set_li: assign_li,
    cte_ref_li,
    step_li,
  }))
}

pub(super) fn plan_delete(
  ctx: &PlanCtx<'_>,
  spec: DeletePlanSpec<'_>,
  batch_cte_map: &HashMap<String, BatchPkCte>,
) -> Result<BoundStmt> {
  let Some(tbl) = ctx.catalog.table(spec.table) else {
    return Err(Error::plan(
      ctx.file,
      spec.span,
      format!("unknown table {}", spec.table),
    ));
  };

  if tbl.permanent {
    return Err(Error::plan(
      ctx.file,
      spec.span,
      format!("cannot delete from permanent table {}", spec.table),
    ));
  }

  let mut cte_ref_li = Vec::new();
  let mut cte_alias_pair_li = Vec::new();
  let mut ref_li = vec![TableRef {
    name: spec.table.to_owned(),
    alias: spec.alias.map(str::to_owned),
    join_on: None,
  }];
  for r in spec.using_li {
    if ctx.cte_set.contains(&r.name) && !batch_cte_map.contains_key(&r.name) {
      if let Some(alias) = &r.alias
        && alias != &r.name
      {
        cte_alias_pair_li.push((alias.as_str(), r.name.as_str()));
      }
      cte_ref_li.push(r.name.clone());
    } else {
      ref_li.push(r.clone());
    }
  }
  let (outer_alias_set, outer_col_set) = collect_outer_ref(ctx, &ref_li);
  let sub_ctx = PlanCtx {
    catalog: ctx.catalog,
    file: ctx.file,
    param_map: ctx.param_map,
    cte_set: ctx.cte_set,
    outer_alias_set: &outer_alias_set,
    outer_col_set: &outer_col_set,
  };

  if spec.using_li.len() == 1
    && let Some(batch) = batch_cte_map.get(&spec.using_li[0].name)
    && batch.table == spec.table
    && let Some(wp) = spec.where_pred
  {
    let del_alias = spec.alias.unwrap_or(spec.table);
    let batch_alias = spec.using_li[0]
      .alias
      .as_deref()
      .unwrap_or(&spec.using_li[0].name);
    let bound_wp = bind_expr(&sub_ctx, wp, spec.span)?;
    let mut pred_li = Vec::new();
    split_and(bound_wp, &mut pred_li);
    let mut matched_pk_join = false;
    let mut extra_filter_li = Vec::new();
    for p in pred_li {
      if is_pk_join_eq(&p, del_alias, &tbl.pk_col, batch_alias, &batch.proj_col) {
        matched_pk_join = true;
      } else {
        extra_filter_li.push(p);
      }
    }
    if matched_pk_join {
      if !extra_filter_li.is_empty() && batch.limit.is_some() {
        return Err(Error::plan(
          ctx.file,
          spec.span,
          "DELETE ... USING limited batch CTE does not support additional WHERE filters",
        ));
      }
      let mut step = batch.step.clone();
      if step.alias != del_alias {
        let old_alias = step.alias.clone();
        let rctx = AliasRewriteCtx {
          file: ctx.file,
          span: spec.span,
          old_alias: &old_alias,
          new_alias: del_alias,
        };
        rewrite_step_expr_li(&mut step, &mut |ex| rewrite_bound_expr(ex, &rctx, false))?;
        step.alias = del_alias.to_owned();
      }
      let bctx = BatchRewriteCtx {
        catalog: ctx.catalog,
        file: ctx.file,
        span: spec.span,
        batch_alias,
        proj_col: &batch.proj_col,
        del_alias,
        pk_col: &tbl.pk_col,
      };
      let init_state = BatchRewriteState {
        del_shadowed: false,
        unqual_allowed: true,
      };
      for pf in &mut extra_filter_li {
        rewrite_bound_expr(pf, &bctx, init_state)?;
      }
      step.post_filter_li.extend(extra_filter_li);
      return Ok(BoundStmt::Delete(BoundDelete {
        table: spec.table.to_owned(),
        alias: del_alias.to_owned(),
        cte_ref_li: Vec::new(),
        step_li: vec![step],
        limit: batch.limit.clone(),
      }));
    }
  }

  if let Some(bad) = spec
    .using_li
    .iter()
    .find(|r| batch_cte_map.contains_key(&r.name))
  {
    return Err(Error::plan(
      ctx.file,
      spec.span,
      format!(
        "DELETE ... USING batch CTE {} requires matching `{}.{} = {}.<col>`",
        bad.name,
        spec.alias.unwrap_or(spec.table),
        tbl.pk_col,
        bad.alias.as_deref().unwrap_or(&bad.name)
      ),
    ));
  }

  let mut pred_li = Vec::new();
  if let Some(wp) = spec.where_pred {
    bind_and_split_pred_li(&sub_ctx, wp, &cte_alias_pair_li, spec.span, &mut pred_li)?;
  }
  for r in spec.using_li {
    if let Some(on_pred) = &r.join_on {
      bind_and_split_pred_li(
        &sub_ctx,
        on_pred,
        &cte_alias_pair_li,
        spec.span,
        &mut pred_li,
      )?;
    }
  }
  let needed = HashMap::new();
  let (step_li, _) = plan_table_ref(ctx, &ref_li, &pred_li, &[], &needed, spec.span)?;

  Ok(BoundStmt::Delete(BoundDelete {
    table: spec.table.to_owned(),
    alias: spec.alias.unwrap_or(spec.table).to_owned(),
    cte_ref_li,
    step_li,
    limit: None,
  }))
}

pub(super) fn validate_dml_returning(
  ctx: &PlanCtx<'_>,
  returning_li: &[SelectItem],
  span: Span,
  stmt_kind: &str,
) -> Result<()> {
  if returning_li.is_empty() {
    return Ok(());
  }
  if returning_li.len() == 1
    && matches!(
      returning_li[0].expr,
      Expr::Int(_) | Expr::Bool(_) | Expr::Str(_)
    )
  {
    return Ok(());
  }
  Err(Error::plan(
    ctx.file,
    span,
    format!("{stmt_kind} RETURNING only supports a constant count placeholder (e.g. RETURNING 1)"),
  ))
}
