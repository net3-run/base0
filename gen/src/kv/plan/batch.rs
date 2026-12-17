use super::{BoundExpr, BoundStmt, TableStep};
use crate::{
  kv::schema::Catalog,
  sql::ast::{BinOp, ConflictAction, Cte, Expr, InsertSource, SelectStmt, Stmt},
};

pub(super) struct BatchPkCte {
  pub table: String,
  pub proj_col: String,
  pub step: TableStep,
  pub limit: Option<BoundExpr<BoundStmt>>,
}

pub(super) fn try_extract_batch_pk_cte(catalog: &Catalog, stmt: &BoundStmt) -> Option<BatchPkCte> {
  let BoundStmt::Select(sel) = stmt else {
    return None;
  };
  if sel.cte_source.is_some()
    || sel.distinct
    || sel.offset.is_some()
    || !sel.const_filter_li.is_empty()
    || sel.step_li.len() != 1
    || sel.proj_li.len() != 1
    || sel.step_li[0].access.needs_sort(!sel.order_li.is_empty())
  {
    return None;
  }
  let step = &sel.step_li[0];
  let tbl = catalog.table(&step.table)?;
  let Expr::Col { qualifier, name } = &sel.proj_li[0].expr else {
    return None;
  };
  if !qualifier.as_deref().is_none_or(|q| q == step.alias) || name != &tbl.pk_col {
    return None;
  }
  let proj_col = sel.proj_li[0].alias.clone().unwrap_or_else(|| name.clone());
  Some(BatchPkCte {
    table: tbl.name.clone(),
    proj_col,
    step: step.clone(),
    limit: sel.limit.clone(),
  })
}

pub(super) fn is_consumed_only_by_delete_using(
  cte_name: &str,
  later_cte_li: &[Cte],
  main: &Stmt,
) -> bool {
  let mut use_cnt = 0usize;
  let mut ok = true;
  let mut inspect = |s: &Stmt| match s {
    Stmt::Delete {
      using_li,
      where_pred,
      returning_li,
      ..
    } if using_li.len() == 1 && using_li[0].name == cte_name => {
      let using_alias = using_li[0].alias.as_deref().unwrap_or(cte_name);
      let table_ref_only = using_alias == cte_name;
      let self_extra = using_li[0]
        .join_on
        .as_ref()
        .is_some_and(|e| expr_mentions_ident_inner(e, cte_name, table_ref_only))
        || where_pred
          .as_ref()
          .is_some_and(|e| expr_mentions_ident_inner(e, cte_name, table_ref_only))
        || returning_li
          .iter()
          .any(|p| expr_mentions_ident_inner(&p.expr, cte_name, false));
      if self_extra {
        ok = false;
      } else {
        use_cnt += 1;
      }
    }
    other if stmt_mentions_ident_inner(other, cte_name, false) => {
      ok = false;
    }
    _ => {}
  };
  for c in later_cte_li {
    inspect(&c.stmt);
  }
  inspect(main);
  ok && use_cnt == 1
}

pub(super) fn is_pk_join_eq(
  expr: &BoundExpr<BoundStmt>,
  del_alias: &str,
  pk_col: &str,
  batch_alias: &str,
  batch_col: &str,
) -> bool {
  let Expr::Binary {
    op: BinOp::Eq,
    lhs,
    rhs,
  } = expr
  else {
    return false;
  };
  let is_pair = |a: &BoundExpr<BoundStmt>, b: &BoundExpr<BoundStmt>| {
    matches!(
      a,
      Expr::Col { qualifier, name } if name == pk_col && qualifier.as_deref().is_none_or(|q| q == del_alias)
    ) && matches!(
      b,
      Expr::Col { qualifier, name } if name == batch_col && qualifier.as_deref().is_none_or(|q| q == batch_alias)
    )
  };
  is_pair(lhs, rhs) || is_pair(rhs, lhs)
}

fn select_mentions_ident_inner(sel: &SelectStmt, ident: &str, table_ref_only: bool) -> bool {
  sel.from_li.iter().any(|r| {
    r.name == ident
      || r
        .join_on
        .as_ref()
        .is_some_and(|e| expr_mentions_ident_inner(e, ident, table_ref_only))
  }) || sel
    .proj_li
    .iter()
    .any(|p| expr_mentions_ident_inner(&p.expr, ident, table_ref_only))
    || sel
      .where_pred
      .as_ref()
      .is_some_and(|e| expr_mentions_ident_inner(e, ident, table_ref_only))
    || sel
      .group_by_li
      .iter()
      .any(|g| expr_mentions_ident_inner(g, ident, table_ref_only))
    || sel
      .order_li
      .iter()
      .any(|o| expr_mentions_ident_inner(&o.expr, ident, table_ref_only))
    || sel
      .limit
      .as_ref()
      .is_some_and(|e| expr_mentions_ident_inner(e, ident, table_ref_only))
    || sel
      .offset
      .as_ref()
      .is_some_and(|e| expr_mentions_ident_inner(e, ident, table_ref_only))
}

fn stmt_mentions_ident_inner(stmt: &Stmt, ident: &str, table_ref_only: bool) -> bool {
  match stmt {
    Stmt::With { cte_li, main } => {
      cte_li
        .iter()
        .any(|c| stmt_mentions_ident_inner(&c.stmt, ident, table_ref_only))
        || stmt_mentions_ident_inner(main, ident, table_ref_only)
    }
    Stmt::Select(sel) => select_mentions_ident_inner(sel, ident, table_ref_only),
    Stmt::Insert {
      source,
      on_conflict,
      returning_li,
      ..
    } => {
      let src_hit = match source {
        InsertSource::Values(v) => v
          .iter()
          .any(|e| expr_mentions_ident_inner(e, ident, table_ref_only)),
        InsertSource::Select(sel) => select_mentions_ident_inner(sel, ident, table_ref_only),
      };
      let oc_hit = on_conflict.as_ref().is_some_and(|oc| match &oc.action {
        ConflictAction::Update { set_li, where_pred } => {
          set_li
            .iter()
            .any(|a| expr_mentions_ident_inner(&a.val, ident, table_ref_only))
            || where_pred
              .as_ref()
              .is_some_and(|wp| expr_mentions_ident_inner(wp, ident, table_ref_only))
        }
        ConflictAction::Nothing | ConflictAction::Select => false,
      });
      src_hit
        || oc_hit
        || returning_li
          .iter()
          .any(|p| expr_mentions_ident_inner(&p.expr, ident, table_ref_only))
    }
    Stmt::Update {
      set_li,
      from_li,
      where_pred,
      returning_li,
      ..
    } => {
      from_li.iter().any(|r| {
        r.name == ident
          || r
            .join_on
            .as_ref()
            .is_some_and(|e| expr_mentions_ident_inner(e, ident, table_ref_only))
      }) || set_li
        .iter()
        .any(|a| expr_mentions_ident_inner(&a.val, ident, table_ref_only))
        || where_pred
          .as_ref()
          .is_some_and(|wp| expr_mentions_ident_inner(wp, ident, table_ref_only))
        || returning_li
          .iter()
          .any(|p| expr_mentions_ident_inner(&p.expr, ident, table_ref_only))
    }
    Stmt::Delete {
      using_li,
      where_pred,
      returning_li,
      ..
    } => {
      using_li.iter().any(|r| {
        r.name == ident
          || r
            .join_on
            .as_ref()
            .is_some_and(|e| expr_mentions_ident_inner(e, ident, table_ref_only))
      }) || where_pred
        .as_ref()
        .is_some_and(|wp| expr_mentions_ident_inner(wp, ident, table_ref_only))
        || returning_li
          .iter()
          .any(|p| expr_mentions_ident_inner(&p.expr, ident, table_ref_only))
    }
  }
}

fn expr_mentions_ident_inner(expr: &Expr, ident: &str, table_ref_only: bool) -> bool {
  match expr {
    Expr::Col {
      qualifier: Some(q), ..
    } => !table_ref_only && q == ident,
    Expr::Neg(expr)
    | Expr::Not(expr)
    | Expr::Cast { expr, .. }
    | Expr::IsNull { expr, .. }
    | Expr::CountDistinct(expr) => expr_mentions_ident_inner(expr, ident, table_ref_only),
    Expr::In { expr, list, .. } => {
      expr_mentions_ident_inner(expr, ident, table_ref_only)
        || list
          .iter()
          .any(|e| expr_mentions_ident_inner(e, ident, table_ref_only))
    }
    Expr::Binary { lhs, rhs, .. } => {
      expr_mentions_ident_inner(lhs, ident, table_ref_only)
        || expr_mentions_ident_inner(rhs, ident, table_ref_only)
    }
    Expr::Call { arg_li, .. } | Expr::Tuple(arg_li) => arg_li
      .iter()
      .any(|e| expr_mentions_ident_inner(e, ident, table_ref_only)),
    Expr::Subquery(sub) | Expr::Exists(sub) => {
      stmt_mentions_ident_inner(sub, ident, table_ref_only)
    }
    _ => false,
  }
}
