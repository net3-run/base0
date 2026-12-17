use std::{fmt::Write, slice};

use super::{
  EmitCtx,
  count::emit_count_scalar,
  expr::{emit_expr, infer_expr_type},
  query::{ReadLoopOpt, emit_read_loop},
  table::col_non_null_cond,
  zscan::try_emit_zfirst_col,
};
use crate::{
  Result,
  kv::plan::{BoundExpr, BoundSelect, BoundStmt, CountQueryPlan},
  sql::ast::{BinOp, Expr, SqlType},
};

pub(super) struct AggPart<'a> {
  pub name: &'a str,
  pub arg_li: &'a [BoundExpr<BoundStmt>],
  pub cast_ty: Option<SqlType>,
}

/// Unwrap optional `::type` casts around an aggregate call (`count(*)::u64`, `sum(x)::i128`).
pub(super) fn agg_call_part(expr: &BoundExpr<BoundStmt>) -> Option<AggPart<'_>> {
  let mut outer_ty = None;
  let mut cur = expr;
  while let Expr::Cast { expr: inner, ty } = cur {
    if outer_ty.is_none() {
      outer_ty = Some(*ty);
    }
    cur = inner;
  }
  match cur {
    Expr::CountDistinct(arg) => Some(AggPart {
      name: "count",
      arg_li: slice::from_ref(arg.as_ref()),
      cast_ty: outer_ty,
    }),
    Expr::Call { name, arg_li } if matches!(name.as_str(), "count" | "min" | "max" | "sum") => {
      Some(AggPart {
        name: name.as_str(),
        arg_li: arg_li.as_slice(),
        cast_ty: outer_ty,
      })
    }
    _ => None,
  }
}

pub(super) fn count_arg(sel: &BoundSelect) -> Option<(&BoundExpr<BoundStmt>, Option<SqlType>)> {
  let [item] = sel.proj_li.as_slice() else {
    return None;
  };
  let part = agg_call_part(&item.expr)?;
  if part.name == "count"
    && let [arg] = part.arg_li
  {
    Some((arg, part.cast_ty))
  } else {
    None
  }
}

pub(super) fn format_count_ret(count_expr: &str, cast_ty: Option<SqlType>) -> String {
  match cast_ty {
    Some(SqlType::U32) => format!("be4({count_expr})"),
    Some(SqlType::U8) => format!("schar({count_expr})"),
    Some(ct @ (SqlType::U128 | SqlType::I128)) => {
      format!("int_cast(be8({count_expr}), 16, false, {})", ct.signed())
    }
    _ => format!("be8({count_expr})"),
  }
}

pub(super) fn emit_count(
  out: &mut String,
  ctx: &mut EmitCtx<'_>,
  sel: &BoundSelect,
  arg: &BoundExpr<BoundStmt>,
  cast_ty: Option<SqlType>,
  indent: &str,
) -> Result<String> {
  if let Some(CountQueryPlan::Scalar {
    cast_ty: cp_cast,
    expr,
  }) = sel.count_plan.as_deref()
  {
    return emit_count_scalar(out, ctx, *cp_cast, expr, indent);
  }
  let star = matches!(arg, Expr::Col { name, .. } if name == "*");
  let count = format!("count_{}", ctx.next_id());
  let _ = writeln!(out, "{indent}local {count} = 0");
  emit_read_loop(
    out,
    ctx,
    sel,
    ReadLoopOpt::default(),
    indent,
    &mut |o, c, ind| {
      if star {
        let _ = writeln!(o, "{ind}{count} = {count} + 1");
      } else {
        let value = emit_expr(o, c, arg, ind)?;
        let ty = infer_expr_type(c, arg).unwrap_or(SqlType::Text);
        let cond = col_non_null_cond(&value, ty);
        let _ = writeln!(o, "{ind}if {cond} then {count} = {count} + 1 end");
      }
      Ok(())
    },
  )?;
  Ok(format_count_ret(&count, cast_ty))
}

pub(super) fn emit_extreme(
  out: &mut String,
  ctx: &mut EmitCtx<'_>,
  sel: &BoundSelect,
  arg_expr: &BoundExpr<BoundStmt>,
  is_max: bool,
  best_var: &str,
  indent: &str,
) -> Result<()> {
  if let [step] = sel.step_li.as_slice()
    && step.post_filter_li.is_empty()
    && let Some(value) = try_emit_zfirst_col(out, ctx, step, arg_expr, Some(is_max), indent)?
  {
    let _ = writeln!(out, "{indent}{best_var} = {value}");
    return Ok(());
  }

  let ty = infer_select_expr_type(ctx, sel, arg_expr).unwrap_or(SqlType::Text);
  let signed = ty.signed();
  let best_ord = format!("bo_{}", ctx.next_id());
  if signed {
    let _ = writeln!(out, "{indent}local {best_ord}");
  }
  let op = if is_max { ">" } else { "<" };
  emit_read_loop(
    out,
    ctx,
    sel,
    ReadLoopOpt::default(),
    indent,
    &mut |inner_out, c_ctx, ind| {
      let v_raw = emit_expr(inner_out, c_ctx, arg_expr, ind)?;
      let v_var = format!("val_{}", c_ctx.next_id());
      let _ = writeln!(inner_out, "{ind}local {v_var} = {v_raw}");
      let nn_cond = col_non_null_cond(&v_var, ty);
      if signed {
        let v_ord = format!("vo_{}", c_ctx.next_id());
        let _ = writeln!(inner_out, "{ind}if {nn_cond} then");
        let _ = writeln!(inner_out, "{ind}  local {v_ord} = signed_ord({v_var})");
        let _ = writeln!(
          inner_out,
          "{ind}  if {best_ord} == nil or {v_ord} {op} {best_ord} then {best_ord}, {best_var} = {v_ord}, {v_var} end"
        );
        let _ = writeln!(inner_out, "{ind}end");
      } else {
        let _ = writeln!(
          inner_out,
          "{ind}if {nn_cond} and ({best_var} == nil or {v_var} {op} {best_var}) then {best_var} = {v_var} end"
        );
      }
      Ok(())
    },
  )
}

pub(super) fn emit_sum(
  out: &mut String,
  ctx: &mut EmitCtx<'_>,
  sel: &BoundSelect,
  arg_expr: &BoundExpr<BoundStmt>,
  cast_ty: Option<SqlType>,
  indent: &str,
) -> Result<String> {
  let src_ty = infer_select_expr_type(ctx, sel, arg_expr).unwrap_or(SqlType::U64);
  let acc_ty = cast_ty
    .filter(|t| t.integer())
    .filter(|t| t.fixed_size() >= src_ty.fixed_size() && (!src_ty.signed() || t.signed()))
    .unwrap_or(match src_ty {
      SqlType::U8 | SqlType::U32 => SqlType::U64,
      other => other,
    });
  let acc_var = format!("sum_{}", ctx.next_id());
  let _ = writeln!(out, "{indent}local {acc_var}");
  let acc_w = acc_ty.fixed_size().unwrap_or(8);
  let src_w = src_ty.fixed_size().unwrap_or(8);
  emit_read_loop(
    out,
    ctx,
    sel,
    ReadLoopOpt::default(),
    indent,
    &mut |inner_out, c_ctx, ind| {
      let v_raw = emit_expr(inner_out, c_ctx, arg_expr, ind)?;
      let v_var = format!("sv_{}", c_ctx.next_id());
      let _ = writeln!(inner_out, "{ind}local {v_var} = {v_raw}");
      let _ = writeln!(inner_out, "{ind}if {v_var} ~= nil then");
      if src_ty != acc_ty && (src_w != acc_w || src_ty.signed() != acc_ty.signed()) {
        let _ = writeln!(
          inner_out,
          "{ind}  {v_var} = int_cast({v_var}, {acc_w}, {}, {})",
          src_ty.signed(),
          acc_ty.signed()
        );
      }
      let _ = writeln!(
        inner_out,
        "{ind}  if {acc_var} == nil then {acc_var} = {v_var} else {acc_var} = int_calc({acc_var}, {v_var}, 1, {}) end",
        acc_ty.signed()
      );
      let _ = writeln!(inner_out, "{ind}end");
      Ok(())
    },
  )?;
  if let Some(ct) = cast_ty
    && ct.integer()
    && ct != acc_ty
  {
    let cw = ct.fixed_size().expect("width");
    return Ok(format!(
      "int_cast({acc_var}, {cw}, {}, {})",
      acc_ty.signed(),
      ct.signed()
    ));
  }
  Ok(acc_var)
}

pub(super) fn infer_select_expr_type(
  ctx: &EmitCtx<'_>,
  sel: &BoundSelect,
  expr: &BoundExpr<BoundStmt>,
) -> Option<SqlType> {
  match expr {
    Expr::Col { qualifier, name } => {
      if let Some(q) = qualifier {
        if let Some(step) = sel.step_li.iter().find(|s| s.alias == *q) {
          return ctx
            .catalog
            .table(&step.table)
            .and_then(|t| t.col(name))
            .map(|c| c.ty);
        }
      } else {
        for step in &sel.step_li {
          if let Some(col) = ctx.catalog.table(&step.table).and_then(|t| t.col(name)) {
            return Some(col.ty);
          }
        }
      }
      infer_expr_type(ctx, expr)
    }
    Expr::Cast { ty, .. } => Some(*ty),
    Expr::Neg(inner) => infer_select_expr_type(ctx, sel, inner),
    Expr::Binary {
      op: BinOp::Add | BinOp::Sub,
      lhs,
      rhs,
    } => infer_select_expr_type(ctx, sel, lhs).or_else(|| infer_select_expr_type(ctx, sel, rhs)),
    Expr::Call { name, arg_li } if matches!(name.as_str(), "coalesce" | "greatest") => arg_li
      .iter()
      .find_map(|a| infer_select_expr_type(ctx, sel, a)),
    _ => infer_expr_type(ctx, expr),
  }
}
