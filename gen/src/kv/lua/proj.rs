use super::{
  EmitCtx,
  expr::{emit_expr, emit_select_over_cte, infer_expr_type, is_lua_bool_expr},
};
use crate::{
  Result,
  kv::plan::{BoundExpr, BoundSelectItem, BoundStmt},
  sql::ast::{BinOp, Expr, FnRet, SqlType},
};

pub(super) fn format_cell(ctx: &EmitCtx<'_>, expr: &BoundExpr<BoundStmt>, ex: String) -> String {
  if is_lua_bool_expr(ctx, expr) {
    format!("bool_out({ex})")
  } else if infer_expr_type(ctx, expr) == Some(SqlType::Bool) || matches!(expr, Expr::Bool(_)) {
    format!("bool_out(sql_bool({ex}))")
  } else if is_guaranteed_non_null(ctx, expr) {
    ex
  } else if infer_expr_type(ctx, expr) == Some(SqlType::Inet) {
    format!("inet_out({ex})")
  } else {
    format!("({ex} or NULL)")
  }
}

pub(super) fn emit_scalar_ret(
  ctx: &EmitCtx<'_>,
  expr: &BoundExpr<BoundStmt>,
  ex: String,
) -> String {
  if matches!(ctx.ret, FnRet::Scalar(SqlType::Bool)) && !is_lua_bool_expr(ctx, expr) {
    return format!("sql_bool({ex})");
  }
  if matches!(ctx.ret, FnRet::Scalar(SqlType::Inet)) && !is_guaranteed_non_null(ctx, expr) {
    return format!("inet_nil({ex})");
  }
  if matches!(ctx.ret, FnRet::SetOf(_)) {
    return format_cell(ctx, expr, ex);
  }
  ex
}

pub(super) fn emit_proj_row_with(
  out: &mut String,
  ctx: &mut EmitCtx<'_>,
  proj_li: &[BoundSelectItem<BoundStmt>],
  indent: &str,
  mut emit_item: impl FnMut(
    &mut String,
    &mut EmitCtx<'_>,
    &BoundExpr<BoundStmt>,
    &str,
  ) -> Result<String>,
) -> Result<String> {
  if proj_li.len() == 1 && !matches!(ctx.ret, FnRet::Table(_)) {
    let ex = emit_item(out, ctx, &proj_li[0].expr, indent)?;
    return Ok(emit_scalar_ret(ctx, &proj_li[0].expr, ex));
  }
  let mut part_li = Vec::with_capacity(proj_li.len());
  for item in proj_li {
    let ex = emit_item(out, ctx, &item.expr, indent)?;
    part_li.push(format_cell(ctx, &item.expr, ex));
  }
  Ok(format!("{{ {} }}", part_li.join(", ")))
}

pub(super) fn emit_proj_row(
  out: &mut String,
  ctx: &mut EmitCtx<'_>,
  proj_li: &[BoundSelectItem<BoundStmt>],
  indent: &str,
) -> Result<String> {
  emit_proj_row_with(out, ctx, proj_li, indent, emit_expr)
}

pub(super) fn emit_cte_proj_row(
  out: &mut String,
  ctx: &mut EmitCtx<'_>,
  proj_li: &[BoundSelectItem<BoundStmt>],
  cte_name: &str,
  cte_var: &str,
  indent: &str,
) -> Result<String> {
  emit_proj_row_with(out, ctx, proj_li, indent, |o, c, ex, ind| {
    emit_select_over_cte(o, c, ex, cte_name, cte_var, ind)
  })
}

fn is_guaranteed_non_null_in(
  ctx: &EmitCtx<'_>,
  expr: &BoundExpr<BoundStmt>,
  cte_override: Option<&str>,
) -> bool {
  match expr {
    Expr::Col { qualifier, name } => {
      if let Some(cte) = cte_override
        && qualifier.as_deref().is_none_or(|q| q == cte)
      {
        return !ctx.nil_guarded_cte_set.contains(cte)
          && ctx
            .non_null_cte_col_set
            .contains(&(cte.to_owned(), name.clone()));
      }
      if let Some(bind) = ctx.resolve_col_alias_bind(qualifier.as_deref(), name) {
        if let Some(tn) = bind.table.as_deref() {
          return ctx
            .catalog
            .table(tn)
            .and_then(|t| t.col(name))
            .is_some_and(|c| c.not_null && c.ty != SqlType::Inet);
        }
        return !ctx.nil_guarded_cte_set.contains(&bind.alias)
          && ctx
            .non_null_cte_col_set
            .contains(&(bind.alias.clone(), name.clone()));
      }
      ctx
        .resolve_col_table(qualifier.as_deref(), name)
        .and_then(|t| t.col(name))
        .is_some_and(|c| c.not_null && c.ty != SqlType::Inet)
    }
    Expr::Binary {
      op: BinOp::Concat | BinOp::Add | BinOp::Sub,
      lhs,
      rhs,
    } => {
      is_guaranteed_non_null_in(ctx, lhs, cte_override)
        && is_guaranteed_non_null_in(ctx, rhs, cte_override)
    }
    Expr::Int(_)
    | Expr::Str(_)
    | Expr::Bool(_)
    | Expr::NowEpoch
    | Expr::Exists(_)
    | Expr::CountDistinct(_) => true,
    Expr::Neg(inner) | Expr::Not(inner) => is_guaranteed_non_null_in(ctx, inner, cte_override),
    Expr::Cast { expr, ty } => {
      *ty != SqlType::Inet && is_guaranteed_non_null_in(ctx, expr, cte_override)
    }
    Expr::Call { name, arg_li } => match name.as_str() {
      "count" => true,
      "coalesce" | "greatest" | "least" => arg_li
        .iter()
        .any(|a| is_guaranteed_non_null_in(ctx, a, cte_override)),
      _ => false,
    },
    Expr::Subquery(sub) => {
      if let BoundStmt::Select(sel) = sub.as_ref()
        && let Some(cte_name) = &sel.cte_source
        && !ctx.nil_guarded_cte_set.contains(cte_name)
        && let Some(first_proj) = sel.proj_li.first()
      {
        is_guaranteed_non_null_in(ctx, &first_proj.expr, Some(cte_name))
      } else {
        false
      }
    }
    Expr::Param(idx) => {
      ctx.strict
        && (*idx as usize)
          .checked_sub(1)
          .and_then(|i| ctx.param_li.get(i))
          .is_some_and(|p| p.ty != SqlType::Inet)
    }
    _ => false,
  }
}

/// Return true only when `expr` is provably non-null at runtime (`STRICT` params included).
pub(super) fn is_guaranteed_non_null(ctx: &EmitCtx<'_>, expr: &BoundExpr<BoundStmt>) -> bool {
  is_guaranteed_non_null_in(ctx, expr, None)
}
