use super::{
  BoundExpr, BoundInsertSource, BoundSelect, BoundStmt, TableAccess, TableStep,
  count::try_for_each_count_plan_expr_mut,
};
use crate::{
  Error, Result,
  kv::schema::Catalog,
  span::Span,
  sql::ast::{ConflictAction, Expr},
};

pub(super) trait ExprColRewriter {
  type State: Copy;

  fn enter_select(&self, state: Self::State, sel: &BoundSelect) -> Option<Self::State>;
  fn enter_step_li(&self, state: Self::State, step_li: &[TableStep]) -> Option<Self::State>;
  fn rewrite_col(
    &self,
    qualifier: &mut Option<String>,
    name: &mut String,
    state: Self::State,
  ) -> Result<()>;
}

pub(super) struct AliasRewriteCtx<'a> {
  pub file: &'a str,
  pub span: Span,
  pub old_alias: &'a str,
  pub new_alias: &'a str,
}

impl ExprColRewriter for AliasRewriteCtx<'_> {
  type State = bool;

  fn enter_select(&self, new_shadowed: bool, sel: &BoundSelect) -> Option<bool> {
    if sel.step_li.iter().any(|s| s.alias == self.old_alias)
      || sel.cte_source.as_deref() == Some(self.old_alias)
    {
      return None;
    }
    Some(
      new_shadowed
        || sel.step_li.iter().any(|s| s.alias == self.new_alias)
        || sel.cte_source.as_deref() == Some(self.new_alias),
    )
  }

  fn enter_step_li(&self, new_shadowed: bool, step_li: &[TableStep]) -> Option<bool> {
    if step_li.iter().any(|s| s.alias == self.old_alias) {
      return None;
    }
    Some(new_shadowed || step_li.iter().any(|s| s.alias == self.new_alias))
  }

  fn rewrite_col(
    &self,
    qualifier: &mut Option<String>,
    _name: &mut String,
    new_shadowed: bool,
  ) -> Result<()> {
    if let Some(q) = qualifier.as_mut()
      && q == self.old_alias
    {
      if new_shadowed {
        return Err(Error::plan(
          self.file,
          self.span,
          format!(
            "cannot rewrite alias {} inside subquery shadowing target alias {}",
            self.old_alias, self.new_alias
          ),
        ));
      }
      *q = self.new_alias.to_owned();
    }
    Ok(())
  }
}

#[derive(Clone, Copy)]
pub(super) struct BatchRewriteState {
  pub del_shadowed: bool,
  pub unqual_allowed: bool,
}

pub(super) struct BatchRewriteCtx<'a> {
  pub catalog: &'a Catalog,
  pub file: &'a str,
  pub span: Span,
  pub batch_alias: &'a str,
  pub proj_col: &'a str,
  pub del_alias: &'a str,
  pub pk_col: &'a str,
}

impl ExprColRewriter for BatchRewriteCtx<'_> {
  type State = BatchRewriteState;

  fn enter_select(&self, state: Self::State, sel: &BoundSelect) -> Option<Self::State> {
    if sel.step_li.iter().any(|s| s.alias == self.batch_alias)
      || sel.cte_source.as_deref() == Some(self.batch_alias)
    {
      return None;
    }
    let inner_owns_col = sel.cte_source.is_some()
      || sel.step_li.iter().any(|s| {
        self
          .catalog
          .table(&s.table)
          .is_some_and(|t| t.col(self.proj_col).is_some())
      });
    Some(BatchRewriteState {
      del_shadowed: state.del_shadowed
        || sel.step_li.iter().any(|s| s.alias == self.del_alias)
        || sel.cte_source.as_deref() == Some(self.del_alias),
      unqual_allowed: state.unqual_allowed && !inner_owns_col,
    })
  }

  fn enter_step_li(&self, state: Self::State, step_li: &[TableStep]) -> Option<Self::State> {
    if step_li.iter().any(|s| s.alias == self.batch_alias) {
      return None;
    }
    let inner_owns_col = step_li.iter().any(|s| {
      self
        .catalog
        .table(&s.table)
        .is_some_and(|t| t.col(self.proj_col).is_some())
    });
    Some(BatchRewriteState {
      del_shadowed: state.del_shadowed || step_li.iter().any(|s| s.alias == self.del_alias),
      unqual_allowed: state.unqual_allowed && !inner_owns_col,
    })
  }

  fn rewrite_col(
    &self,
    qualifier: &mut Option<String>,
    name: &mut String,
    state: Self::State,
  ) -> Result<()> {
    if (qualifier.as_deref() == Some(self.batch_alias)
      || (qualifier.is_none() && state.unqual_allowed && self.proj_col != self.pk_col))
      && name == self.proj_col
    {
      if state.del_shadowed {
        return Err(Error::plan(
          self.file,
          self.span,
          format!(
            "cannot rewrite batch CTE column {}.{} inside subquery shadowing target alias {}",
            self.batch_alias, self.proj_col, self.del_alias
          ),
        ));
      }
      *qualifier = Some(self.del_alias.to_owned());
      *name = self.pk_col.to_owned();
    }
    Ok(())
  }
}

pub(super) fn rewrite_step_expr_li(
  step: &mut TableStep,
  f: &mut impl FnMut(&mut BoundExpr<BoundStmt>) -> Result<()>,
) -> Result<()> {
  match &mut step.access {
    TableAccess::PkGet { key_expr } => f(key_expr)?,
    TableAccess::PkIn { key_expr_li }
    | TableAccess::UniqueGet { key_expr_li, .. }
    | TableAccess::UniqueIn { key_expr_li, .. } => {
      for ex in key_expr_li {
        f(ex)?;
      }
    }
    TableAccess::IndexScan {
      eq_expr_li, range, ..
    } => {
      for ex in eq_expr_li {
        f(ex)?;
      }
      if let Some(r) = range {
        r.iter_mut().try_for_each(&mut *f)?;
      }
    }
    TableAccess::IndexIn {
      eq_expr_li,
      in_expr_li,
      ..
    } => {
      for ex in eq_expr_li.iter_mut().chain(in_expr_li) {
        f(ex)?;
      }
    }
    TableAccess::PartitionUnion { eq_expr_li, .. } => {
      for ex in eq_expr_li {
        f(ex)?;
      }
    }
    TableAccess::AdaptiveScan { cand_li } => {
      for cand in cand_li {
        for ex in &mut cand.eq_expr_li {
          f(ex)?;
        }
        if let Some(r) = &mut cand.range {
          r.iter_mut().try_for_each(&mut *f)?;
        }
        for pf in &mut cand.post_filter_li {
          f(pf)?;
        }
      }
    }
    TableAccess::Union { branch_li } => {
      for b in branch_li {
        rewrite_step_expr_li(b, f)?;
      }
    }
    TableAccess::PkScan { .. } => {}
  }
  for pf in &mut step.post_filter_li {
    f(pf)?;
  }
  Ok(())
}

pub(super) fn rewrite_bound_expr<R: ExprColRewriter>(
  expr: &mut BoundExpr<BoundStmt>,
  rewriter: &R,
  state: R::State,
) -> Result<()> {
  match expr {
    Expr::Col { qualifier, name } => rewriter.rewrite_col(qualifier, name, state)?,
    Expr::Neg(expr)
    | Expr::Not(expr)
    | Expr::Cast { expr, .. }
    | Expr::IsNull { expr, .. }
    | Expr::CountDistinct(expr) => {
      rewrite_bound_expr(expr, rewriter, state)?;
    }
    Expr::In { expr, list, .. } => {
      rewrite_bound_expr(expr, rewriter, state)?;
      for ex in list {
        rewrite_bound_expr(ex, rewriter, state)?;
      }
    }
    Expr::Binary { lhs, rhs, .. } => {
      rewrite_bound_expr(lhs, rewriter, state)?;
      rewrite_bound_expr(rhs, rewriter, state)?;
    }
    Expr::Call { arg_li, .. } | Expr::Tuple(arg_li) => {
      for ex in arg_li {
        rewrite_bound_expr(ex, rewriter, state)?;
      }
    }
    Expr::Subquery(sub) | Expr::Exists(sub) => {
      rewrite_bound_stmt(sub, rewriter, state)?;
    }
    _ => {}
  }
  Ok(())
}

fn rewrite_bound_stmt<R: ExprColRewriter>(
  stmt: &mut BoundStmt,
  rewriter: &R,
  state: R::State,
) -> Result<()> {
  match stmt {
    BoundStmt::With { cte_li, main } => {
      for c in cte_li {
        rewrite_bound_stmt(&mut c.stmt, rewriter, state)?;
      }
      rewrite_bound_stmt(main, rewriter, state)?;
    }
    BoundStmt::Select(sel) => {
      let Some(next) = rewriter.enter_select(state, sel) else {
        return Ok(());
      };
      for item in &mut sel.proj_li {
        rewrite_bound_expr(&mut item.expr, rewriter, next)?;
      }
      for p in &mut sel.const_filter_li {
        rewrite_bound_expr(p, rewriter, next)?;
      }
      for ord in &mut sel.order_li {
        rewrite_bound_expr(&mut ord.expr, rewriter, next)?;
      }
      if let Some(lim) = &mut sel.limit {
        rewrite_bound_expr(lim, rewriter, next)?;
      }
      if let Some(off) = &mut sel.offset {
        rewrite_bound_expr(off, rewriter, next)?;
      }
      if let Some(cp) = sel.count_plan.as_deref_mut() {
        try_for_each_count_plan_expr_mut(cp, &mut |ex| rewrite_bound_expr(ex, rewriter, next))?;
      }
      for step in &mut sel.step_li {
        rewrite_step_expr_li(step, &mut |ex| rewrite_bound_expr(ex, rewriter, next))?;
      }
    }
    BoundStmt::Insert(ins) => {
      match &mut ins.source {
        BoundInsertSource::Values(v) => {
          for ex in v {
            rewrite_bound_expr(ex, rewriter, state)?;
          }
        }
        BoundInsertSource::CteSelect { proj_li, .. } => {
          for ex in proj_li {
            rewrite_bound_expr(ex, rewriter, state)?;
          }
        }
      }
      if let Some(oc) = &mut ins.conflict
        && let ConflictAction::Update { set_li, where_pred } = &mut oc.action
      {
        for a in set_li {
          rewrite_bound_expr(&mut a.val, rewriter, state)?;
        }
        if let Some(wp) = where_pred {
          rewrite_bound_expr(wp, rewriter, state)?;
        }
      }
      for item in &mut ins.returning_li {
        rewrite_bound_expr(&mut item.expr, rewriter, state)?;
      }
    }
    BoundStmt::Update(upd) => {
      let Some(next) = rewriter.enter_step_li(state, &upd.step_li) else {
        return Ok(());
      };
      for (_, ex) in &mut upd.set_li {
        rewrite_bound_expr(ex, rewriter, next)?;
      }
      for step in &mut upd.step_li {
        rewrite_step_expr_li(step, &mut |ex| rewrite_bound_expr(ex, rewriter, next))?;
      }
    }
    BoundStmt::Delete(del) => {
      let Some(next) = rewriter.enter_step_li(state, &del.step_li) else {
        return Ok(());
      };
      for step in &mut del.step_li {
        rewrite_step_expr_li(step, &mut |ex| rewrite_bound_expr(ex, rewriter, next))?;
      }
      if let Some(lim) = &mut del.limit {
        rewrite_bound_expr(lim, rewriter, next)?;
      }
    }
  }
  Ok(())
}
