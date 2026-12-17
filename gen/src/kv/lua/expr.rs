use std::{fmt::Write, net::IpAddr};

use itoa::Buffer as ItoaBuf;

use super::{
  EmitCtx,
  aggregate::{AggPart, agg_call_part, emit_count, emit_extreme, emit_sum, infer_select_expr_type},
  count::emit_count_exists,
  proj::is_guaranteed_non_null,
  query::{ReadLoopOpt, emit_read_loop, step_needs_sort},
  table::{col_non_null_cond, emit_ukey_expr, encode_key_part_lua},
  zscan::{ZScanSpec, decode_limit, decode_offset, emit_zscan_expr},
};
use crate::{
  Error, Result,
  kv::plan::{
    BoundExpr, BoundOrderItem, BoundSelect, BoundStmt, CountQueryPlan, TableAccess,
    scope::pred_mentions_any_col,
  },
  sql::ast::{BinOp, Expr, FnRet, SqlType},
};

#[inline]
fn is_simple_lua_atom(s: &str) -> bool {
  !s.is_empty() && !s.contains('(') && !s.contains(" and ") && !s.contains(" or ")
}

fn bind_if_complex(out: &mut String, ctx: &mut EmitCtx<'_>, val: String, indent: &str) -> String {
  if is_simple_lua_atom(&val) {
    val
  } else {
    let var = format!("v_{}", ctx.next_id());
    let _ = writeln!(out, "{indent}local {var} = {val}");
    var
  }
}

pub(super) fn emit_expr_for_type(
  out: &mut String,
  ctx: &mut EmitCtx<'_>,
  expr: &BoundExpr<BoundStmt>,
  expected_ty: Option<SqlType>,
  indent: &str,
) -> Result<String> {
  let Some(ty) = expected_ty else {
    return emit_expr(out, ctx, expr, indent);
  };
  if let Expr::Int(v) = expr {
    return emit_int_typed(ctx, *v, ty);
  }
  if let Expr::Neg(inner) = expr
    && let Some(v) = extract_uint_lit(inner)
  {
    return emit_neg_int_typed(ctx, v, ty);
  }
  if let Expr::Str(s) = expr
    && ty.integer()
  {
    let bad = || {
      Error::plan(
        ctx.file,
        ctx.span,
        format!("invalid integer literal {s} for {ty:?}"),
      )
    };
    if ty.signed() {
      let v = s.trim().parse::<i128>().map_err(|_| bad())?;
      let width = ty.fixed_size().expect("integer width");
      if width == 8 && i64::try_from(v).is_err() {
        return Err(bad());
      }
      return Ok(lua_byte_lit(&v.to_be_bytes()[16 - width..], false));
    }
    return emit_int_typed(ctx, s.trim().parse::<u128>().map_err(|_| bad())?, ty);
  }
  if let Expr::Str(s) = expr
    && ty == SqlType::Inet
  {
    if s.is_empty() {
      return Ok("''".to_owned());
    }
    let ip = s
      .trim()
      .parse::<IpAddr>()
      .map_err(|_| Error::plan(ctx.file, ctx.span, format!("invalid INET literal `{s}`")))?;
    let mut bytes = Vec::with_capacity(17);
    match ip {
      IpAddr::V4(v4) => {
        bytes.push(4);
        bytes.extend_from_slice(&v4.octets());
      }
      IpAddr::V6(v6) => {
        bytes.push(16);
        bytes.extend_from_slice(&v6.octets());
      }
    }
    return Ok(lua_byte_lit(&bytes, false));
  }
  if let Expr::Str(s) = expr
    && ty == SqlType::Bytea
  {
    let bad = |msg: String| Error::plan(ctx.file, ctx.span, msg);
    if let Some(hex) = s.strip_prefix("\\x") {
      if !hex.len().is_multiple_of(2) || !hex.bytes().all(|b| b.is_ascii_hexdigit()) {
        return Err(bad(format!("invalid BYTEA hex literal `{s}`")));
      }
      let mut bytes = Vec::with_capacity(hex.len() / 2);
      for i in (0..hex.len()).step_by(2) {
        bytes.push(
          u8::from_str_radix(&hex[i..i + 2], 16)
            .map_err(|_| bad(format!("invalid BYTEA hex literal `{s}`")))?,
        );
      }
      return Ok(lua_byte_lit(&bytes, false));
    }
    if s.contains('\\') {
      return Err(bad(format!(
        "unsupported BYTEA escape literal `{s}`; use \\x<hex> format"
      )));
    }
  }
  let value = emit_expr(out, ctx, expr, indent)?;
  if ty == SqlType::Bool && is_lua_bool_expr(ctx, expr) {
    return Ok(format!("bool_enc({value})"));
  }
  if ty.integer()
    && let Some(src) = infer_expr_type(ctx, expr)
    && src.integer()
    && src != ty
  {
    let width = ty.fixed_size().expect("integer width");
    return Ok(format!(
      "int_cast({value}, {width}, {}, {})",
      src.signed(),
      ty.signed()
    ));
  }
  Ok(value)
}

fn extract_uint_lit<S>(expr: &Expr<S>) -> Option<u128> {
  match expr {
    Expr::Int(v) => Some(*v),
    Expr::Cast { expr: inner, .. } => extract_uint_lit(inner),
    _ => None,
  }
}

pub(super) fn emit_expr(
  out: &mut String,
  ctx: &mut EmitCtx<'_>,
  expr: &BoundExpr<BoundStmt>,
  indent: &str,
) -> Result<String> {
  match expr {
    Expr::Param(idx) => Ok(format!("args[{idx}]")),
    Expr::Col { qualifier, name } => {
      if let Some(binding) = ctx.resolve_col_alias_bind(qualifier.as_deref(), name) {
        if let Some(single_var) = binding.col_override(name) {
          Ok(single_var.to_owned())
        } else {
          Ok(format!("{}.{name}", binding.lua_var))
        }
      } else {
        Ok(name.clone())
      }
    }
    Expr::Int(v) => emit_int_typed(ctx, *v, SqlType::U64),
    Expr::Neg(inner) => {
      if let Some(v) = extract_uint_lit(inner) {
        let ty = infer_expr_type(ctx, inner).unwrap_or(SqlType::I64);
        return emit_neg_int_typed(ctx, v, ty);
      }
      let ty = infer_expr_type(ctx, inner).unwrap_or(SqlType::I64);
      let v = emit_expr_for_type(out, ctx, inner, Some(ty), indent)?;
      let zero = zero_const_for_type(ty);
      Ok(format!("int_calc({zero}, {v}, -1, {})", ty.signed()))
    }
    Expr::Not(inner) => {
      let v = emit_bool_value(out, ctx, inner, indent)?;
      if is_guaranteed_non_null(ctx, inner) {
        Ok(format!("(not ({v}))"))
      } else {
        Ok(format!("sql_not({v})"))
      }
    }
    Expr::Str(s) => Ok(lua_str_lit(s)),
    Expr::Bool(b) => Ok(if *b {
      "'\\001'".to_owned()
    } else {
      "ZERO1".to_owned()
    }),
    Expr::Null => Ok("nil".to_owned()),
    Expr::NowEpoch => Ok("now_be8()".to_owned()),
    Expr::Cast {
      expr: inner,
      ty: SqlType::Bool,
    } => emit_expr(out, ctx, inner, indent),
    Expr::Cast { expr: inner, ty } => emit_expr_for_type(out, ctx, inner, Some(*ty), indent),
    Expr::IsNull {
      expr: inner,
      negated,
    } => {
      let inner_l = emit_expr(out, ctx, inner, indent)?;
      let is_inet = infer_expr_type(ctx, inner) == Some(SqlType::Inet);
      if is_inet {
        if *negated {
          Ok(format!("({inner_l} ~= nil and {inner_l} ~= '')"))
        } else {
          Ok(format!("({inner_l} == nil or {inner_l} == '')"))
        }
      } else if *negated {
        Ok(format!("({inner_l} ~= nil)"))
      } else {
        Ok(format!("({inner_l} == nil)"))
      }
    }
    Expr::In {
      expr: target,
      list,
      negated,
    } => emit_in_expr(out, ctx, target, list, *negated, indent),
    Expr::Call { name, arg_li } => match name.as_str() {
      "lower" if arg_li.len() == 1 => {
        let v = emit_expr(out, ctx, &arg_li[0], indent)?;
        if is_guaranteed_non_null(ctx, &arg_li[0]) {
          Ok(format!("slower({v})"))
        } else {
          let bv = bind_if_complex(out, ctx, v, indent);
          Ok(format!("({bv} ~= nil and slower({bv}) or nil)"))
        }
      }
      "coalesce" if arg_li.len() >= 2 => emit_coalesce(out, ctx, arg_li, indent),
      "greatest" if arg_li.len() == 2 => {
        let a = emit_expr_typed_ctx(out, ctx, &arg_li[0], &arg_li[1], indent)?;
        let b = emit_expr_typed_ctx(out, ctx, &arg_li[1], &arg_li[0], indent)?;
        let fn_name = if infer_expr_type(ctx, &arg_li[0]).is_some_and(SqlType::signed)
          || infer_expr_type(ctx, &arg_li[1]).is_some_and(SqlType::signed)
        {
          "signed_max"
        } else {
          "be8_max"
        };
        Ok(format!("{fn_name}({a}, {b})"))
      }
      _ => Err(Error::plan(
        ctx.file,
        ctx.span,
        format!(
          "unsupported SQL function call: {name}({} args)",
          arg_li.len()
        ),
      )),
    },
    Expr::Binary { op, lhs, rhs } => {
      if matches!(op, BinOp::And | BinOp::Or) {
        let l = emit_bool_value(out, ctx, lhs, indent)?;
        let r = emit_bool_value(out, ctx, rhs, indent)?;
        let func = if *op == BinOp::And {
          "sql_and"
        } else {
          "sql_or"
        };
        return Ok(format!("{func}({l}, {r})"));
      }
      if let (Expr::Tuple(left), Expr::Tuple(right)) = (lhs.as_ref(), rhs.as_ref()) {
        return emit_row_cmp(out, ctx, *op, left, right, indent);
      }
      if matches!(
        op,
        BinOp::Eq | BinOp::Ne | BinOp::Lt | BinOp::Le | BinOp::Gt | BinOp::Ge
      ) && (infer_expr_type(ctx, lhs) == Some(SqlType::Bool)
        || infer_expr_type(ctx, rhs) == Some(SqlType::Bool)
        || is_lua_bool_expr(ctx, lhs)
        || is_lua_bool_expr(ctx, rhs))
      {
        return emit_bool_cmp(out, ctx, *op, lhs, rhs, indent);
      }
      let l = emit_expr_typed_ctx(out, ctx, lhs, rhs, indent)?;
      let r = emit_expr_typed_ctx(out, ctx, rhs, lhs, indent)?;
      let ty = infer_expr_type(ctx, lhs).or_else(|| infer_expr_type(ctx, rhs));
      Ok(match op {
        BinOp::Eq | BinOp::Ne | BinOp::Lt | BinOp::Le | BinOp::Gt | BinOp::Ge => {
          let needs_bind = !is_guaranteed_non_null(ctx, lhs)
            || !is_guaranteed_non_null(ctx, rhs)
            || ty.is_some_and(SqlType::signed);
          let (la, ra) = if needs_bind {
            (
              bind_if_complex(out, ctx, l, indent),
              bind_if_complex(out, ctx, r, indent),
            )
          } else {
            (l, r)
          };
          let cmp = cmp_lua(*op, ty, &la, &ra);
          let guard = cmp_guard(ctx, lhs, rhs, &la, &ra, ty);
          if guard.is_empty() {
            cmp
          } else {
            let var = format!("cmp_{}", ctx.next_id());
            let _ = writeln!(out, "{indent}local {var}");
            let _ = writeln!(out, "{indent}if {guard} then {var} = {cmp} end");
            var
          }
        }
        BinOp::And | BinOp::Or => unreachable!(),
        BinOp::Concat if is_guaranteed_non_null(ctx, lhs) && is_guaranteed_non_null(ctx, rhs) => {
          format!("({l} .. {r})")
        }
        BinOp::Concat => format!("sql_concat({l}, {r})"),
        BinOp::Add if ty == Some(SqlType::U64) && rhs.is_one() => format!("be8_inc({l})"),
        BinOp::Add | BinOp::Sub => {
          let sign = if *op == BinOp::Add { 1 } else { -1 };
          let signed = ty.is_some_and(SqlType::signed);
          format!("int_calc({l}, {r}, {sign}, {signed})")
        }
      })
    }
    Expr::Subquery(bound_sub) => {
      let tmp = format!("sub_{}", ctx.next_id());
      ctx.with_ret(&FnRet::Scalar(SqlType::U64), |sub_ctx| {
        match bound_sub.as_ref() {
          BoundStmt::Select(sel) => {
            let first_proj = sel.proj_li.first().ok_or_else(|| {
              Error::plan(
                sub_ctx.file,
                sub_ctx.span,
                "scalar subquery has empty projection",
              )
            })?;
            if let Some(cte_name) = &sel.cte_source {
              let cte_var = format!("cte_{cte_name}");
              let is_meta = is_cte_meta_expr(&first_proj.expr, cte_name);
              let focused = sub_ctx.focus_alias(cte_name);
              let res = if is_meta {
                emit_select_over_cte(out, sub_ctx, &first_proj.expr, cte_name, &cte_var, indent)
              } else if sub_ctx.int_cte_set.contains(cte_name) {
                let _ = writeln!(out, "{indent}local {tmp} = nil");
                let _ = writeln!(
                  out,
                  "{indent}if {cte_var} > 1 then error('more than one row returned by a subquery') end"
                );
                let _ = writeln!(out, "{indent}if {cte_var} == 1 then");
                let sub_ind = format!("{indent}  ");
                let val = emit_select_over_cte(
                  out,
                  sub_ctx,
                  &first_proj.expr,
                  cte_name,
                  &cte_var,
                  &sub_ind,
                )?;
                let _ = writeln!(out, "{sub_ind}{tmp} = {val}");
                let _ = writeln!(out, "{indent}end");
                Ok(tmp)
              } else if sub_ctx.nil_guarded_cte_set.contains(cte_name) {
                let _ = writeln!(out, "{indent}local {tmp} = nil");
                let _ = writeln!(out, "{indent}if {cte_var} then");
                let sub_ind = format!("{indent}  ");
                let val = emit_select_over_cte(
                  out,
                  sub_ctx,
                  &first_proj.expr,
                  cte_name,
                  &cte_var,
                  &sub_ind,
                )?;
                let _ = writeln!(out, "{sub_ind}{tmp} = {val}");
                let _ = writeln!(out, "{indent}end");
                Ok(tmp)
              } else {
                emit_select_over_cte(out, sub_ctx, &first_proj.expr, cte_name, &cte_var, indent)
              };
              if focused {
                sub_ctx.pop_alias();
              }
              return res;
            }
            if matches!(sel.count_plan.as_deref(), Some(CountQueryPlan::Grouped { .. })) {
              return Err(Error::plan(
                sub_ctx.file,
                sub_ctx.span,
                "GROUP BY count query inside scalar subquery is unsupported",
              ));
            }
            let _ = writeln!(out, "{indent}local {tmp}");
            let (limit, dynamic) = decode_limit(out, sub_ctx, sel.limit.as_ref(), indent)?;
            let (off_const, off_expr) = decode_offset(out, sub_ctx, sel.offset.as_ref(), indent)?;
            let agg_part = agg_call_part(&first_proj.expr);
            let agg_skip = agg_part.is_some() && off_const.is_some_and(|o| o >= 1);
            if limit == Some(0) || agg_skip {
              return Ok(tmp);
            }
            let mut pre_guard = Vec::new();
            if let Some(lim) = &dynamic
              && limit.is_none()
            {
              pre_guard.push(format!("{lim} > 0"));
            }
            if agg_part.is_some()
              && off_const.is_none()
              && let Some(ov) = &off_expr
            {
              pre_guard.push(format!("{ov} == 0"));
            }
            if sel.always_empty {
              if let Some(AggPart { name, cast_ty, .. }) = agg_part
                && name == "count"
              {
                let zero = emit_int_typed(sub_ctx, 0, cast_ty.unwrap_or(SqlType::U64))?;
                if pre_guard.is_empty() {
                  let _ = writeln!(out, "{indent}{tmp} = {zero}");
                } else {
                  let _ = writeln!(
                    out,
                    "{indent}if {} then {tmp} = {zero} end",
                    pre_guard.join(" and ")
                  );
                }
              }
              return Ok(tmp);
            }
            let body_ind = if pre_guard.is_empty() {
              indent.to_owned()
            } else {
              let _ = writeln!(out, "{indent}if {} then", pre_guard.join(" and "));
              format!("{indent}  ")
            };
            let mut filter_guard = Vec::with_capacity(sel.const_filter_li.len());
            for cf in &sel.const_filter_li {
              filter_guard.push(emit_cond_expr(out, sub_ctx, cf, &body_ind)?);
            }
            let sub_ind = if filter_guard.is_empty() {
              body_ind.clone()
            } else {
              let _ = writeln!(out, "{body_ind}if {} then", filter_guard.join(" and "));
              format!("{body_ind}  ")
            };
            let count_cast = agg_part
              .as_ref()
              .filter(|a| a.name == "count")
              .map(|a| a.cast_ty);
            if let Some(AggPart {
              name,
              arg_li,
              cast_ty,
            }) = agg_part
            {
              match name {
                "min" | "max" => {
                  emit_extreme(out, sub_ctx, sel, &arg_li[0], name == "max", &tmp, &sub_ind)?;
                  if let Some(ct) = cast_ty
                    && let Some(src_ty) = infer_select_expr_type(sub_ctx, sel, &arg_li[0])
                    && src_ty != ct
                    && src_ty.integer()
                    && ct.integer()
                  {
                    let w = ct.fixed_size().expect("width");
                    let _ = writeln!(
                      out,
                      "{sub_ind}{tmp} = int_cast({tmp}, {w}, {}, {})",
                      src_ty.signed(),
                      ct.signed()
                    );
                  }
                }
                "count" if arg_li.len() == 1 => {
                  let value = emit_count(out, sub_ctx, sel, &arg_li[0], cast_ty, &sub_ind)?;
                  let _ = writeln!(out, "{sub_ind}{tmp} = {value}");
                }
                "sum" if arg_li.len() == 1 => {
                  let value = emit_sum(out, sub_ctx, sel, &arg_li[0], cast_ty, &sub_ind)?;
                  let _ = writeln!(out, "{sub_ind}{tmp} = {value}");
                }
                _ => {
                  emit_subquery_step_li(
                    out,
                    sub_ctx,
                    SubqueryStepSpec {
                      sel,
                      proj_expr: &first_proj.expr,
                      tmp: &tmp,
                      limit: dynamic.as_deref(),
                      offset: off_expr.as_deref(),
                      indent: &sub_ind,
                    },
                  )?;
                }
              }
            } else {
              emit_subquery_step_li(
                out,
                sub_ctx,
                SubqueryStepSpec {
                  sel,
                  proj_expr: &first_proj.expr,
                  tmp: &tmp,
                  limit: dynamic.as_deref(),
                  offset: off_expr.as_deref(),
                  indent: &sub_ind,
                },
              )?;
            }
            if !filter_guard.is_empty() {
              if let Some(ct) = count_cast {
                let zero = emit_int_typed(sub_ctx, 0, ct.unwrap_or(SqlType::U64))?;
                let _ = writeln!(out, "{body_ind}else {tmp} = {zero}");
              }
              let _ = writeln!(out, "{body_ind}end");
            }
            if !pre_guard.is_empty() {
              let _ = writeln!(out, "{indent}end");
            }
            Ok(tmp)
          }
          _ => Err(Error::plan(
            sub_ctx.file,
            sub_ctx.span,
            "scalar subquery must be a SELECT statement",
          )),
        }
      })
    }
    Expr::Exists(bound_sub) => emit_exists_bool(out, ctx, bound_sub, indent),
    Expr::CountDistinct(_) | Expr::Tuple(_) => Err(Error::plan(
      ctx.file,
      ctx.span,
      if matches!(expr, Expr::Tuple(_)) {
        "row value requires a row comparison"
      } else {
        "COUNT(DISTINCT ...) must appear as a SELECT projection"
      },
    )),
  }
}

fn is_inline_pure_expr(expr: &BoundExpr<BoundStmt>) -> bool {
  match expr {
    Expr::Int(_) | Expr::Str(_) | Expr::Null | Expr::Param(_) | Expr::Col { .. } => true,
    Expr::Cast { expr: inner, ty } => {
      !matches!(ty, SqlType::Bool | SqlType::Inet)
        && matches!(inner.as_ref(), Expr::Int(_) | Expr::Str(_))
    }
    _ => false,
  }
}

fn emit_coalesce(
  out: &mut String,
  ctx: &mut EmitCtx<'_>,
  arg_li: &[BoundExpr<BoundStmt>],
  indent: &str,
) -> Result<String> {
  let is_bool = arg_li
    .iter()
    .any(|a| is_lua_bool_expr(ctx, a) || infer_expr_type(ctx, a) == Some(SqlType::Bool));
  let target_ty = arg_li.iter().find_map(|a| infer_expr_type(ctx, a));
  let is_inet = !is_bool && target_ty == Some(SqlType::Inet);
  let emit_arg = |o: &mut String, c: &mut EmitCtx<'_>, ex: &BoundExpr<BoundStmt>, ind: &str| {
    if is_bool {
      emit_bool_value(o, c, ex, ind)
    } else {
      emit_expr_for_type(o, c, ex, target_ty, ind)
    }
  };
  let first = emit_arg(out, ctx, &arg_li[0], indent)?;
  if arg_li.len() == 1 || is_guaranteed_non_null(ctx, &arg_li[0]) {
    return Ok(first);
  }
  if arg_li.len() == 2
    && !is_bool
    && !is_inet
    && infer_expr_type(ctx, &arg_li[0]).is_some()
    && is_inline_pure_expr(&arg_li[1])
  {
    let second = emit_expr_for_type(out, ctx, &arg_li[1], target_ty, indent)?;
    return Ok(format!("({first} or {second})"));
  }
  let cv = format!("coal_{}", ctx.next_id());
  let _ = writeln!(out, "{indent}local {cv} = {first}");
  for arg in &arg_li[1..] {
    let cond = if is_inet {
      format!("{cv} == nil or {cv} == ''")
    } else {
      format!("{cv} == nil")
    };
    let _ = writeln!(out, "{indent}if {cond} then");
    let sub_ind = format!("{indent}  ");
    let val = emit_arg(out, ctx, arg, &sub_ind)?;
    let _ = writeln!(out, "{sub_ind}{cv} = {val}");
    let _ = writeln!(out, "{indent}end");
    if is_guaranteed_non_null(ctx, arg) {
      break;
    }
  }
  Ok(cv)
}

#[inline]
fn is_in_operand_non_null(
  ctx: &EmitCtx<'_>,
  expr: &BoundExpr<BoundStmt>,
  target_ty: Option<SqlType>,
) -> bool {
  is_guaranteed_non_null(ctx, expr)
    && !(target_ty == Some(SqlType::Inet) && matches!(expr, Expr::Str(s) if s.is_empty()))
}

fn emit_in_expr(
  out: &mut String,
  ctx: &mut EmitCtx<'_>,
  target: &BoundExpr<BoundStmt>,
  list: &[BoundExpr<BoundStmt>],
  negated: bool,
  indent: &str,
) -> Result<String> {
  let target_ty =
    infer_expr_type(ctx, target).or_else(|| list.iter().find_map(|e| infer_expr_type(ctx, e)));
  let is_bool = target_ty == Some(SqlType::Bool) || is_lua_bool_expr(ctx, target);
  let tv_raw = if is_bool {
    emit_bool_value(out, ctx, target, indent)?
  } else {
    emit_expr_for_type(out, ctx, target, target_ty, indent)?
  };
  let tv = bind_if_complex(out, ctx, tv_raw, indent);
  let target_nn = is_in_operand_non_null(ctx, target, target_ty);
  let all_items_nn = list
    .iter()
    .all(|e| is_in_operand_non_null(ctx, e, target_ty));

  if target_nn && all_items_nn {
    let mut cmp_li = Vec::with_capacity(list.len());
    for item in list {
      let iv = if is_bool {
        emit_bool_value(out, ctx, item, indent)?
      } else {
        emit_expr_for_type(out, ctx, item, target_ty, indent)?
      };
      let op = if negated { "~=" } else { "==" };
      cmp_li.push(format!("({tv} {op} {iv})"));
    }
    let join_op = if negated { " and " } else { " or " };
    return Ok(format!("({})", cmp_li.join(join_op)));
  }

  let res = format!("in_{}", ctx.next_id());
  let _ = writeln!(out, "{indent}local {res} = false");
  let t_cond = if is_bool {
    format!("{tv} == nil")
  } else if target_ty == Some(SqlType::Inet) {
    format!("{tv} == nil or {tv} == ''")
  } else {
    format!("{tv} == nil")
  };
  let _ = writeln!(
    out,
    "{indent}if {t_cond} then\n{indent}  {res} = nil\n{indent}else"
  );
  let sub = format!("{indent}  ");
  for item in list {
    let iv_raw = if is_bool {
      emit_bool_value(out, ctx, item, &sub)?
    } else {
      emit_expr_for_type(out, ctx, item, target_ty, &sub)?
    };
    if is_in_operand_non_null(ctx, item, target_ty) {
      let _ = writeln!(out, "{sub}if {tv} == {iv_raw} then {res} = true end");
    } else {
      let iv = bind_if_complex(out, ctx, iv_raw, &sub);
      let null_c = if target_ty == Some(SqlType::Inet) {
        format!("{iv} == nil or {iv} == ''")
      } else {
        format!("{iv} == nil")
      };
      let _ = writeln!(
        out,
        "{sub}if {null_c} then if {res} == false then {res} = nil end elseif {tv} == {iv} then {res} = true end"
      );
    }
  }
  let _ = writeln!(out, "{indent}end");
  if negated {
    Ok(format!("sql_not({res})"))
  } else {
    Ok(res)
  }
}

fn emit_bool_cmp(
  out: &mut String,
  ctx: &mut EmitCtx<'_>,
  op: BinOp,
  lhs: &BoundExpr<BoundStmt>,
  rhs: &BoundExpr<BoundStmt>,
  indent: &str,
) -> Result<String> {
  let l_raw = emit_bool_value(out, ctx, lhs, indent)?;
  let r_raw = emit_bool_value(out, ctx, rhs, indent)?;
  let l_nn = is_guaranteed_non_null(ctx, lhs);
  let r_nn = is_guaranteed_non_null(ctx, rhs);
  let l = if !l_nn || !matches!(op, BinOp::Eq | BinOp::Ne) {
    bind_if_complex(out, ctx, l_raw, indent)
  } else {
    l_raw
  };
  let r = if !r_nn || !matches!(op, BinOp::Eq | BinOp::Ne) {
    bind_if_complex(out, ctx, r_raw, indent)
  } else {
    r_raw
  };
  let cmp = match op {
    BinOp::Eq => format!("({l} == {r})"),
    BinOp::Ne => format!("({l} ~= {r})"),
    BinOp::Lt => format!("((not {l}) and {r})"),
    BinOp::Le => format!("((not {l}) or {r})"),
    BinOp::Gt => format!("({l} and (not {r}))"),
    BinOp::Ge => format!("({l} or (not {r}))"),
    _ => unreachable!(),
  };
  if l_nn && r_nn {
    return Ok(cmp);
  }
  let mut g = Vec::new();
  if !l_nn {
    g.push(format!("{l} ~= nil"));
  }
  if !r_nn {
    g.push(format!("{r} ~= nil"));
  }
  let var = format!("cmp_{}", ctx.next_id());
  let _ = writeln!(out, "{indent}local {var}");
  let _ = writeln!(out, "{indent}if {} then {var} = {cmp} end", g.join(" and "));
  Ok(var)
}

// A projected boolean must preserve UNKNOWN, even when used inside AND or OR.
pub(super) fn emit_bool_value(
  out: &mut String,
  ctx: &mut EmitCtx<'_>,
  expr: &BoundExpr<BoundStmt>,
  indent: &str,
) -> Result<String> {
  if let Expr::Bool(b) = expr {
    return Ok(if *b { "true" } else { "false" }.to_owned());
  }
  let v = emit_expr(out, ctx, expr, indent)?;
  if is_lua_bool_expr(ctx, expr) || matches!(expr, Expr::Null) {
    Ok(v)
  } else {
    Ok(format!("sql_bool({v})"))
  }
}

struct SubqueryStepSpec<'a> {
  sel: &'a BoundSelect,
  proj_expr: &'a BoundExpr<BoundStmt>,
  tmp: &'a str,
  limit: Option<&'a str>,
  offset: Option<&'a str>,
  indent: &'a str,
}

fn emit_subquery_step_li(
  out: &mut String,
  sub_ctx: &mut EmitCtx<'_>,
  spec: SubqueryStepSpec<'_>,
) -> Result<()> {
  let SubqueryStepSpec {
    sel,
    proj_expr,
    tmp,
    limit,
    offset,
    indent,
  } = spec;
  let has_order = !sel.order_li.is_empty();
  let sort = sel
    .step_li
    .iter()
    .any(|step| step_needs_sort(step, has_order));
  let many = sel.step_li.iter().any(|step| {
    !matches!(
      step.access,
      TableAccess::PkGet { .. } | TableAccess::UniqueGet { .. }
    )
  });
  let push = many
    && !sort
    && matches!(sel.step_li.as_slice(), [s] if s.post_filter_li.is_empty() && matches!(s.access, TableAccess::IndexScan { .. } | TableAccess::PkScan { .. }));
  let check = many && limit != Some("1");
  if sort && let Some(ov) = offset {
    let sort_v = format!("sort_{}", sub_ctx.next_id());
    let hlim_v = format!("hlim_{}", sub_ctx.next_id());
    let hlim_expr = if !check || limit == Some("1") {
      format!("{ov} + 1")
    } else if let Some(lim) = limit {
      format!("{ov} + ({lim} > 1 and 2 or 1)")
    } else {
      format!("{ov} + 2")
    };
    let _ = writeln!(out, "{indent}local {sort_v} = {{}}");
    let _ = writeln!(out, "{indent}local {hlim_v} = {hlim_expr}");
    emit_read_loop(
      out,
      sub_ctx,
      sel,
      ReadLoopOpt::default(),
      indent,
      &mut |io, sc, ind| {
        let sk = emit_sort_tuple(io, sc, &sel.order_li, ind)?;
        let sk_v = format!("sk_{}", sc.next_id());
        let _ = writeln!(io, "{ind}local {sk_v} = {sk}");
        let _ = writeln!(
          io,
          "{ind}if #{sort_v} < {hlim_v} or {sk_v} < {sort_v}[1].k then"
        );
        let bi = format!("{ind}  ");
        let val = emit_expr(io, sc, proj_expr, &bi)?;
        let _ = writeln!(io, "{bi}top_put({sort_v}, {hlim_v}, {sk_v}, {val})");
        let _ = writeln!(io, "{ind}end");
        Ok(())
      },
    )?;
    if check {
      let _ = writeln!(
        out,
        "{indent}if #{sort_v} - ({ov}) > 1 then error('more than one row returned by a subquery') end"
      );
    }
    let out_v = format!("sv_{}", sub_ctx.next_id());
    let _ = writeln!(out, "{indent}local {out_v} = sort_vals({sort_v}, {ov})");
    let _ = writeln!(out, "{indent}{tmp} = {out_v}[1]");
    return Ok(());
  }

  let seen = format!("seen_{}", sub_ctx.next_id());
  if check || sort || (many && !push) {
    let _ = writeln!(out, "{indent}local {seen}");
  }
  let skip_var = (!push)
    .then_some(offset)
    .flatten()
    .map(|_| format!("skip_{}", sub_ctx.next_id()));
  if let Some(sv) = &skip_var {
    let _ = writeln!(out, "{indent}local {sv} = 0");
  }
  // A scalar subquery must detect the second row even when the first value is NULL.
  let bound = if check { "2" } else { "1" };
  emit_read_loop(
    out,
    sub_ctx,
    sel,
    ReadLoopOpt {
      z_limit: push.then_some(bound),
      z_offset: push.then_some(offset).flatten(),
      early_stop: limit == Some("1"),
    },
    indent,
    &mut |io, sc, ind| {
      if let (Some(sv), Some(off)) = (&skip_var, offset)
        && !sort
      {
        let _ = writeln!(io, "{ind}if {sv} < {off} then {sv} = {sv} + 1 else");
      }
      let body_ind = if skip_var.is_some() && !sort {
        format!("{ind}  ")
      } else {
        ind.to_owned()
      };
      if check {
        let condition = match limit {
          Some(lim) => format!("{seen} and {lim} > 1"),
          None => seen.clone(),
        };
        let _ = writeln!(
          io,
          "{body_ind}if {condition} then error('more than one row returned by a subquery') end"
        );
      }
      let val = emit_expr(io, sc, proj_expr, &body_ind)?;
      if sort {
        let key = emit_sort_tuple(io, sc, &sel.order_li, &body_ind)?;
        let _ = writeln!(
          io,
          "{body_ind}local sk = {key}\n{body_ind}if not {seen} or sk < {seen} then {seen}, {tmp} = sk, {val} end"
        );
      } else if check || (many && !push) {
        let _ = writeln!(
          io,
          "{body_ind}if not {seen} then {seen}, {tmp} = true, {val} end"
        );
        if limit == Some("1")
          && let Some(st) = &sc.stop_var
        {
          let _ = writeln!(io, "{body_ind}{st} = true");
        }
      } else {
        let _ = writeln!(io, "{body_ind}{tmp} = {val}");
      }
      if skip_var.is_some() && !sort {
        let _ = writeln!(io, "{ind}end");
      }
      Ok(())
    },
  )
}

pub(super) fn emit_sort_tuple(
  out: &mut String,
  ctx: &mut EmitCtx<'_>,
  order_li: &[BoundOrderItem<BoundStmt>],
  indent: &str,
) -> Result<String> {
  let mut part_li = Vec::with_capacity(order_li.len());
  for ord in order_li {
    let is_bool = is_lua_bool_expr(ctx, &ord.expr);
    let (ty, not_null) = if is_bool {
      (SqlType::Bool, false)
    } else {
      infer_expr_col_info(ctx, &ord.expr)
    };
    let v = if ty == SqlType::Bool {
      emit_expr_for_type(out, ctx, &ord.expr, Some(SqlType::Bool), indent)?
    } else {
      emit_expr(out, ctx, &ord.expr, indent)?
    };
    let value = if not_null {
      v
    } else {
      let sk = format!("sk_{}", ctx.next_id());
      let _ = writeln!(out, "{indent}local {sk} = {v}");
      sk
    };
    part_li.push(encode_key_part_lua(
      &value,
      ty,
      not_null,
      ord.asc,
      ord.nulls_first,
    ));
  }
  Ok(part_li.join(" .. "))
}

pub(super) fn is_cte_meta_expr(expr: &BoundExpr<BoundStmt>, _cte_name: &str) -> bool {
  match expr {
    Expr::Call { name, .. } if name == "count" => true,
    Expr::CountDistinct(_) => true,
    Expr::Call { name, arg_li } if name == "coalesce" => arg_li
      .iter()
      .all(|a| is_cte_meta_expr(a, _cte_name) || !pred_mentions_any_col(a)),
    Expr::Cast { expr, .. } => is_cte_meta_expr(expr, _cte_name),
    _ => false,
  }
}

/// Return true if `expr` emits a Lua boolean (`true`/`false`) rather than a 1/0 or byte value.
pub(super) fn is_lua_bool_expr(ctx: &EmitCtx<'_>, expr: &BoundExpr<BoundStmt>) -> bool {
  match expr {
    Expr::Binary {
      op:
        BinOp::Eq | BinOp::Ne | BinOp::Lt | BinOp::Le | BinOp::Gt | BinOp::Ge | BinOp::And | BinOp::Or,
      ..
    }
    | Expr::Not(_)
    | Expr::In { .. }
    | Expr::IsNull { .. }
    | Expr::Exists(_) => true,
    Expr::Cast { expr, ty } => *ty == SqlType::Bool && is_lua_bool_expr(ctx, expr),
    Expr::Call { name, arg_li } if name == "coalesce" => arg_li
      .iter()
      .any(|a| is_lua_bool_expr(ctx, a) || infer_expr_type(ctx, a) == Some(SqlType::Bool)),
    Expr::Subquery(sub) => matches!(
      sub.as_ref(),
      BoundStmt::Select(s) if s.proj_li.first().is_some_and(|p| is_lua_bool_expr(ctx, &p.expr))
    ),
    _ => false,
  }
}

#[inline]
fn emit_cte_exists_bool(ctx: &EmitCtx<'_>, cte_name: &str, cte_var: &str) -> String {
  if ctx.int_cte_set.contains(cte_name) {
    format!("({cte_var} > 0)")
  } else if ctx.nil_guarded_cte_set.contains(cte_name) {
    format!("({cte_var} ~= nil)")
  } else {
    "true".to_owned()
  }
}

fn emit_exists_bool(
  out: &mut String,
  ctx: &mut EmitCtx<'_>,
  bound_sub: &BoundStmt,
  indent: &str,
) -> Result<String> {
  let BoundStmt::Select(sel) = bound_sub else {
    return Err(Error::plan(
      ctx.file,
      ctx.span,
      "unsupported statement inside EXISTS",
    ));
  };
  let (limit, dynamic) = decode_limit(out, ctx, sel.limit.as_ref(), indent)?;
  if limit == Some(0) {
    return Ok("false".to_owned());
  }
  let (off_const, off_expr) = decode_offset(out, ctx, sel.offset.as_ref(), indent)?;
  let has_ungrouped_agg = sel.group_by_li.is_empty()
    && sel.proj_li.iter().any(|p| {
      agg_call_part(&p.expr).is_some_and(|a| matches!(a.name, "min" | "max" | "count" | "sum"))
    });
  let guard = dynamic
    .filter(|_| limit.is_none())
    .map(|v| format!("{v} > 0"));
  if has_ungrouped_agg {
    if off_const.is_some_and(|o| o >= 1) {
      return Ok("false".to_owned());
    }
    let mut cond_li = Vec::new();
    if let Some(g) = &guard {
      cond_li.push(g.clone());
    }
    if off_const.is_none()
      && let Some(ov) = &off_expr
    {
      cond_li.push(format!("{ov} == 0"));
    }
    return Ok(match cond_li.len() {
      0 => "true".to_owned(),
      1 => cond_li.pop().unwrap_or_default(),
      _ => format!("({})", cond_li.join(" and ")),
    });
  }
  if sel.always_empty {
    return Ok("false".to_owned());
  }
  let guarded = |expr: String| match &guard {
    Some(cond) => format!("({cond} and {expr})"),
    None => expr,
  };
  if let Some(cte_name) = &sel.cte_source
    && ctx.cte_set.contains(cte_name)
  {
    if off_const.is_some_and(|o| o >= 1) {
      return Ok("false".to_owned());
    }
    let cte_var = ctx
      .scalar_cte_map
      .get(cte_name)
      .cloned()
      .unwrap_or_else(|| format!("cte_{cte_name}"));
    let base = emit_cte_exists_bool(ctx, cte_name, &cte_var);
    let with_off = match (&off_const, &off_expr) {
      (None, Some(ov)) => format!("({ov} == 0 and {base})"),
      _ => base,
    };
    return Ok(guarded(with_off));
  }
  if matches!(
    sel.count_plan.as_deref(),
    Some(CountQueryPlan::Grouped { .. })
  ) {
    if off_const.is_some() || off_expr.is_some() {
      return Err(Error::plan(
        ctx.file,
        ctx.span,
        "OFFSET inside EXISTS(SELECT ... GROUP BY ...) is unsupported",
      ));
    }
    let mut cond_li = Vec::with_capacity(sel.const_filter_li.len() + 2);
    cond_li.extend(guard);
    for cf in &sel.const_filter_li {
      cond_li.push(emit_cond_expr(out, ctx, cf, indent)?);
    }
    let test = emit_count_exists(out, ctx, sel, indent)?;
    cond_li.push(test);
    return Ok(if cond_li.len() == 1 {
      cond_li.pop().unwrap_or_default()
    } else {
      format!("({})", cond_li.join(" and "))
    });
  }
  if let [step] = sel.step_li.as_slice()
    && step.post_filter_li.is_empty()
    && sel.const_filter_li.is_empty()
    && sel.offset.is_none()
  {
    let tbl = ctx.catalog.table(&step.table).expect("validated table");
    let test = match &step.access {
      TableAccess::PkGet { key_expr } => {
        let key = emit_expr(out, ctx, key_expr, indent)?;
        format!("row_exists(T_{}, {key})", tbl.name)
      }
      TableAccess::UniqueGet {
        index_idx,
        key_expr_li,
      } => {
        let idx = &tbl.index_li[*index_idx];
        let key = emit_ukey_expr(out, ctx, tbl, idx, key_expr_li, indent)?;
        format!("uidx_exists('u:{}', {key})", idx.name)
      }
      TableAccess::IndexScan {
        index_idx,
        eq_expr_li,
        range,
        ..
      } => {
        let scan = emit_zscan_expr(
          out,
          ctx,
          ZScanSpec {
            tbl,
            idx_def: &tbl.index_li[*index_idx],
            eq_expr_li,
            range: range.as_ref(),
            reverse: false,
            z_limit: Some("1"),
            indent,
          },
        )?;
        format!("({scan}[1] ~= nil)")
      }
      TableAccess::PkScan { .. } => {
        format!("(HLEN('t:{}') > 0)", tbl.name)
      }
      _ => String::new(),
    };
    if !test.is_empty() {
      return Ok(guarded(test));
    }
  }
  let ex_var = format!("ex_{}", ctx.next_id());
  let _ = writeln!(out, "{indent}local {ex_var} = false");
  ctx.with_ret(&FnRet::Scalar(SqlType::Bool), |sub_ctx| -> Result<()> {
    if guard.is_some() || !sel.const_filter_li.is_empty() {
      let mut cond_li = Vec::with_capacity(sel.const_filter_li.len() + 1);
      cond_li.extend(guard);
      for cf in &sel.const_filter_li {
        cond_li.push(emit_cond_expr(out, sub_ctx, cf, indent)?);
      }
      let _ = writeln!(out, "{indent}if {} then", cond_li.join(" and "));
      let sub_ind = format!("{indent}  ");
      emit_exists_step_li(out, sub_ctx, sel, off_expr.as_deref(), &ex_var, &sub_ind)?;
      let _ = writeln!(out, "{indent}end");
    } else {
      emit_exists_step_li(out, sub_ctx, sel, off_expr.as_deref(), &ex_var, indent)?;
    }
    Ok(())
  })?;
  Ok(ex_var)
}

fn emit_exists_step_li(
  out: &mut String,
  sub_ctx: &mut EmitCtx<'_>,
  sel: &BoundSelect,
  off_expr: Option<&str>,
  ex_var: &str,
  indent: &str,
) -> Result<()> {
  let step_li = sel.step_li.as_slice();
  // An early LIMIT may discard every qualifying row after the first candidate.
  let can_push = matches!(
    step_li,
    [step] if step.post_filter_li.is_empty()
      && matches!(step.access, TableAccess::IndexScan { .. } | TableAccess::PkScan { .. })
  );
  let limit = can_push.then_some("1");
  let z_offset = can_push.then_some(off_expr).flatten();
  let skip_var = (!can_push)
    .then_some(off_expr)
    .flatten()
    .map(|_| format!("skip_{}", sub_ctx.next_id()));
  if let Some(sv) = &skip_var {
    let _ = writeln!(out, "{indent}local {sv} = 0");
  }
  let in_loop = step_li.iter().any(|step| {
    !matches!(
      step.access,
      TableAccess::PkGet { .. } | TableAccess::UniqueGet { .. }
    )
  });
  emit_read_loop(
    out,
    sub_ctx,
    sel,
    ReadLoopOpt {
      z_limit: limit,
      z_offset,
      early_stop: in_loop && limit.is_none(),
    },
    indent,
    &mut |io, c, ind| {
      let mut bi = ind.to_owned();
      if let (Some(sv), Some(ov)) = (&skip_var, off_expr) {
        let _ = writeln!(io, "{bi}if {sv} < {ov} then {sv} = {sv} + 1 else");
        bi.push_str("  ");
      }
      let _ = writeln!(io, "{bi}{ex_var} = true");
      if in_loop
        && limit.is_none()
        && let Some(st) = &c.stop_var
      {
        let _ = writeln!(io, "{bi}{st} = true");
      }
      if skip_var.is_some() {
        let _ = writeln!(io, "{ind}end");
      }
      Ok(())
    },
  )
}

fn cmp_lua(op: BinOp, ty: Option<SqlType>, left: &str, right: &str) -> String {
  let symbol = match op {
    BinOp::Eq => return format!("({left} == {right})"),
    BinOp::Ne => return format!("({left} ~= {right})"),
    BinOp::Lt => "<",
    BinOp::Le => "<=",
    BinOp::Gt => ">",
    BinOp::Ge => ">=",
    _ => unreachable!("comparison operator"),
  };
  if ty.is_some_and(SqlType::signed) {
    format!("(int_cmp(signed_ord({left}), signed_ord({right})) {symbol} 0)")
  } else if ty.is_some_and(SqlType::integer) {
    format!("(int_cmp({left}, {right}) {symbol} 0)")
  } else {
    format!("({left} {symbol} {right})")
  }
}

fn cmp_guard(
  ctx: &EmitCtx<'_>,
  lhs: &BoundExpr<BoundStmt>,
  rhs: &BoundExpr<BoundStmt>,
  a: &str,
  b: &str,
  ty: Option<SqlType>,
) -> String {
  let mut guard = String::new();
  for (expr, val) in [(lhs, a), (rhs, b)] {
    if !is_guaranteed_non_null(ctx, expr) {
      if !guard.is_empty() {
        guard.push_str(" and ");
      }
      guard.push_str(&col_non_null_cond(val, ty.unwrap_or(SqlType::Text)));
    }
  }
  guard
}

/// Ordering stops at the first difference or NULL. Equality can still be disproved after NULL.
fn emit_row_cmp(
  out: &mut String,
  ctx: &mut EmitCtx<'_>,
  op: BinOp,
  left: &[BoundExpr<BoundStmt>],
  right: &[BoundExpr<BoundStmt>],
  indent: &str,
) -> Result<String> {
  if left.is_empty() || left.len() != right.len() {
    return Err(Error::plan(
      ctx.file,
      ctx.span,
      "row comparison requires equal non-empty tuples",
    ));
  }
  let equal = match op {
    BinOp::Eq | BinOp::Le | BinOp::Ge => true,
    BinOp::Ne | BinOp::Lt | BinOp::Gt => false,
    _ => return Err(Error::plan(ctx.file, ctx.span, "unsupported row operator")),
  };
  let var = format!("cmp_{}", ctx.next_id());
  let _ = writeln!(out, "{indent}local {var} = {equal}\n{indent}repeat");
  let sub = format!("{indent}  ");
  for (l, r) in left.iter().zip(right) {
    let raw_ty = infer_expr_type(ctx, l).or_else(|| infer_expr_type(ctx, r));
    let is_bool =
      raw_ty == Some(SqlType::Bool) || is_lua_bool_expr(ctx, l) || is_lua_bool_expr(ctx, r);
    let ty = if is_bool { Some(SqlType::Bool) } else { raw_ty };
    let (a_raw, b_raw) = if is_bool {
      (
        emit_expr_for_type(out, ctx, l, Some(SqlType::Bool), &sub)?,
        emit_expr_for_type(out, ctx, r, Some(SqlType::Bool), &sub)?,
      )
    } else {
      (
        emit_expr_typed_ctx(out, ctx, l, r, &sub)?,
        emit_expr_typed_ctx(out, ctx, r, l, &sub)?,
      )
    };
    let a = bind_if_complex(out, ctx, a_raw, &sub);
    let b = bind_if_complex(out, ctx, b_raw, &sub);
    let guard = cmp_guard(ctx, l, r, &a, &b, ty);
    let cmp = match op {
      BinOp::Eq | BinOp::Ne => if !equal { "true" } else { "false" }.to_owned(),
      _ => cmp_lua(op, ty, &a, &b),
    };
    if guard.is_empty() {
      let _ = writeln!(out, "{sub}if {a} ~= {b} then {var} = {cmp} break end");
    } else {
      let stop = if matches!(op, BinOp::Eq | BinOp::Ne) {
        ""
      } else {
        " break"
      };
      let _ = writeln!(out, "{sub}if not ({guard}) then {var} = nil{stop}");
      let _ = writeln!(out, "{sub}elseif {a} ~= {b} then {var} = {cmp} break end");
    }
  }
  let _ = writeln!(out, "{indent}until true");
  Ok(var)
}

/// Emit a SQL predicate in Lua boolean condition context (for `if`, `and`, `or`).
pub(super) fn emit_cond_expr(
  out: &mut String,
  ctx: &mut EmitCtx<'_>,
  expr: &BoundExpr<BoundStmt>,
  indent: &str,
) -> Result<String> {
  match expr {
    Expr::Exists(bound_sub) => emit_exists_bool(out, ctx, bound_sub, indent),
    Expr::Bool(b) => Ok(if *b { "true" } else { "false" }.to_owned()),
    Expr::Null => Ok("false".to_owned()),
    Expr::Not(inner) => {
      if is_guaranteed_non_null(ctx, inner) {
        Ok(format!(
          "(not ({}))",
          emit_cond_expr(out, ctx, inner, indent)?
        ))
      } else {
        let v = emit_bool_value(out, ctx, inner, indent)?;
        Ok(format!("sql_not({v})"))
      }
    }
    Expr::Cast {
      expr: inner,
      ty: SqlType::Bool,
    } => emit_cond_expr(out, ctx, inner, indent),
    Expr::Binary {
      op: op @ (BinOp::And | BinOp::Or),
      lhs,
      rhs,
    } => {
      let l = emit_cond_expr(out, ctx, lhs, indent)?;
      let r = emit_cond_expr(out, ctx, rhs, indent)?;
      let kw = if *op == BinOp::And { "and" } else { "or" };
      Ok(format!("({l} {kw} {r})"))
    }
    Expr::Col { .. } | Expr::Param(_) if infer_expr_type(ctx, expr) == Some(SqlType::Bool) => {
      let v = emit_expr(out, ctx, expr, indent)?;
      Ok(format!("({v} == '\\001')"))
    }
    Expr::Binary {
      op: op @ (BinOp::Eq | BinOp::Ne | BinOp::Lt | BinOp::Le | BinOp::Gt | BinOp::Ge),
      lhs,
      rhs,
    } if !matches!(
      (lhs.as_ref(), rhs.as_ref()),
      (Expr::Tuple(_), _) | (_, Expr::Tuple(_))
    ) && !is_lua_bool_expr(ctx, lhs)
      && !is_lua_bool_expr(ctx, rhs)
      && infer_expr_type(ctx, lhs).or_else(|| infer_expr_type(ctx, rhs)) != Some(SqlType::Bool) =>
    {
      let l = emit_expr_typed_ctx(out, ctx, lhs, rhs, indent)?;
      let r = emit_expr_typed_ctx(out, ctx, rhs, lhs, indent)?;
      let ty = infer_expr_type(ctx, lhs).or_else(|| infer_expr_type(ctx, rhs));
      if *op == BinOp::Eq
        && ty != Some(SqlType::Inet)
        && (is_guaranteed_non_null(ctx, lhs) || is_guaranteed_non_null(ctx, rhs))
      {
        return Ok(format!("({l} == {r})"));
      }
      let la = bind_if_complex(out, ctx, l, indent);
      let ra = bind_if_complex(out, ctx, r, indent);
      let guard = cmp_guard(ctx, lhs, rhs, &la, &ra, ty);
      let cmp = cmp_lua(*op, ty, &la, &ra);
      if guard.is_empty() {
        Ok(cmp)
      } else {
        Ok(format!("({guard} and {cmp})"))
      }
    }
    other => {
      if infer_expr_type(ctx, other) == Some(SqlType::Bool) && !is_lua_bool_expr(ctx, other) {
        let v = emit_expr(out, ctx, other, indent)?;
        Ok(format!("sql_bool({v})"))
      } else {
        emit_expr(out, ctx, other, indent)
      }
    }
  }
}

pub(super) fn emit_select_over_cte(
  out: &mut String,
  ctx: &mut EmitCtx<'_>,
  expr: &BoundExpr<BoundStmt>,
  cte_name: &str,
  cte_var: &str,
  indent: &str,
) -> Result<String> {
  let is_int = ctx.int_cte_set.contains(cte_name);
  let actual_var = ctx
    .scalar_cte_map
    .get(cte_name)
    .cloned()
    .unwrap_or_else(|| cte_var.to_owned());
  if let Some(AggPart {
    name: "count",
    arg_li,
    cast_ty,
  }) = agg_call_part(expr)
    && let [arg] = arg_li
  {
    let target_ty = cast_ty.unwrap_or(SqlType::U64);
    if matches!(arg, Expr::Null) {
      return emit_int_typed(ctx, 0, target_ty);
    }
    if is_int {
      return Ok(match target_ty {
        SqlType::U64 | SqlType::I64 => format!("be8({actual_var})"),
        SqlType::U32 => format!("be4({actual_var})"),
        SqlType::U8 => format!("schar({actual_var})"),
        SqlType::U128 | SqlType::I128 => {
          format!(
            "int_cast(be8({actual_var}), 16, false, {})",
            target_ty.signed()
          )
        }
        _ => actual_var.to_owned(),
      });
    }
    let zero = emit_int_typed(ctx, 0, target_ty)?;
    let one = emit_int_typed(ctx, 1, target_ty)?;
    if matches!(arg, Expr::Col { name, .. } if name == "*") || is_guaranteed_non_null(ctx, arg) {
      return Ok(if ctx.nil_guarded_cte_set.contains(cte_name) {
        format!("({actual_var} ~= nil and {one} or {zero})")
      } else {
        one
      });
    }
    let arg_ty = infer_expr_type(ctx, arg).unwrap_or(SqlType::Text);
    let cv = format!("cnt_{}", ctx.next_id());
    if ctx.nil_guarded_cte_set.contains(cte_name) {
      let _ = writeln!(out, "{indent}local {cv} = {zero}");
      let _ = writeln!(out, "{indent}if {actual_var} then");
      let sub_ind = format!("{indent}  ");
      let v = emit_expr(out, ctx, arg, &sub_ind)?;
      let vv = format!("cv_{}", ctx.next_id());
      let _ = writeln!(out, "{sub_ind}local {vv} = {v}");
      let cond = col_non_null_cond(&vv, arg_ty);
      let _ = writeln!(out, "{sub_ind}if {cond} then {cv} = {one} end");
      let _ = writeln!(out, "{indent}end");
    } else {
      let v = emit_expr(out, ctx, arg, indent)?;
      let vv = format!("cv_{}", ctx.next_id());
      let _ = writeln!(out, "{indent}local {vv} = {v}");
      let cond = col_non_null_cond(&vv, arg_ty);
      let _ = writeln!(out, "{indent}local {cv} = ({cond}) and {one} or {zero}");
    }
    return Ok(cv);
  }
  match expr {
    Expr::Exists(sub)
      if matches!(
        sub.as_ref(),
        BoundStmt::Select(s) if s.cte_source.as_deref() == Some(cte_name)
      ) =>
    {
      Ok(emit_cte_exists_bool(ctx, cte_name, &actual_var))
    }
    _ => emit_expr(out, ctx, expr, indent),
  }
}

pub(super) fn zero_const_for_type(ty: SqlType) -> &'static str {
  match ty {
    SqlType::U8 | SqlType::Bool => "ZERO1",
    SqlType::U32 => "ZERO4",
    SqlType::U64 | SqlType::I64 => "ZERO8",
    SqlType::U128 | SqlType::I128 => "ZERO16",
    SqlType::Text | SqlType::Bytea | SqlType::Inet => "''",
  }
}

pub(super) fn inv_for_ty(expr: &str, ty: SqlType, not_null: bool) -> String {
  if not_null {
    match ty {
      SqlType::U8 | SqlType::Bool => format!("inv1({expr})"),
      SqlType::U32 => format!("inv4({expr})"),
      SqlType::U64 | SqlType::I64 => format!("inv8({expr})"),
      SqlType::U128 | SqlType::I128 => format!("inv16({expr})"),
      SqlType::Text | SqlType::Bytea | SqlType::Inet => format!("inv({expr})"),
    }
  } else {
    format!("inv({expr})")
  }
}

pub(super) fn expr_col_name<S>(expr: &Expr<S>) -> Option<&str> {
  match expr {
    Expr::Col { name, .. } => Some(name.as_str()),
    _ => None,
  }
}

fn emit_expr_typed_ctx(
  out: &mut String,
  ctx: &mut EmitCtx<'_>,
  expr: &BoundExpr<BoundStmt>,
  peer: &BoundExpr<BoundStmt>,
  indent: &str,
) -> Result<String> {
  if matches!(expr, Expr::Int(_) | Expr::Neg(_))
    && let Some(ty) = infer_expr_type(ctx, peer)
  {
    return emit_expr_for_type(out, ctx, expr, Some(ty), indent);
  }
  emit_expr(out, ctx, expr, indent)
}

pub(super) fn infer_expr_type(ctx: &EmitCtx<'_>, expr: &BoundExpr<BoundStmt>) -> Option<SqlType> {
  match expr {
    Expr::Col { qualifier, name } => ctx
      .resolve_col_table(qualifier.as_deref(), name)
      .and_then(|t| t.col(name))
      .map(|c| c.ty)
      .or_else(|| ctx.resolve_cte_col_ty(qualifier.as_deref(), name)),
    Expr::Param(idx) => (*idx as usize)
      .checked_sub(1)
      .and_then(|i| ctx.param_li.get(i))
      .map(|p| p.ty),
    Expr::Cast { ty, .. } => Some(*ty),
    Expr::Bool(_) | Expr::Not(_) | Expr::IsNull { .. } | Expr::In { .. } | Expr::Exists(_) => {
      Some(SqlType::Bool)
    }
    Expr::Neg(inner) => infer_expr_type(ctx, inner),
    Expr::Binary {
      op: BinOp::Add | BinOp::Sub,
      lhs,
      rhs,
    } => infer_expr_type(ctx, lhs).or_else(|| infer_expr_type(ctx, rhs)),
    Expr::Binary {
      op:
        BinOp::Eq | BinOp::Ne | BinOp::Lt | BinOp::Le | BinOp::Gt | BinOp::Ge | BinOp::And | BinOp::Or,
      ..
    } => Some(SqlType::Bool),
    Expr::Call { name, arg_li }
      if matches!(
        name.as_str(),
        "coalesce" | "greatest" | "max" | "min" | "sum"
      ) =>
    {
      arg_li.iter().find_map(|arg| infer_expr_type(ctx, arg))
    }
    Expr::CountDistinct(_) => Some(SqlType::I64),
    Expr::Call { name, .. } if name == "count" => Some(SqlType::I64),
    Expr::NowEpoch => Some(SqlType::U64),
    Expr::Subquery(sub) => {
      if let BoundStmt::Select(sel) = sub.as_ref()
        && let Some(first) = sel.proj_li.first()
      {
        infer_select_expr_type(ctx, sel, &first.expr)
      } else {
        None
      }
    }
    _ => None,
  }
}

fn infer_expr_col_info(ctx: &EmitCtx<'_>, expr: &BoundExpr<BoundStmt>) -> (SqlType, bool) {
  match expr {
    Expr::Col { qualifier, name } => {
      if let Some(col) = ctx
        .resolve_col_table(qualifier.as_deref(), name)
        .and_then(|t| t.col(name))
      {
        return (col.ty, col.not_null);
      }
      if let Some(ty) = ctx.resolve_cte_col_ty(qualifier.as_deref(), name) {
        return (ty, is_guaranteed_non_null(ctx, expr));
      }
      (SqlType::U64, true)
    }
    Expr::Param(idx) => {
      let ty = (*idx as usize)
        .checked_sub(1)
        .and_then(|i| ctx.param_li.get(i))
        .map_or(SqlType::U64, |p| p.ty);
      (ty, false)
    }
    Expr::Cast { expr: inner, ty } => {
      let (_, nn) = infer_expr_col_info(ctx, inner);
      (*ty, nn)
    }
    Expr::NowEpoch | Expr::Int(_) => (SqlType::U64, true),
    Expr::Bool(_) => (SqlType::Bool, true),
    _ => (infer_expr_type(ctx, expr).unwrap_or(SqlType::Text), false),
  }
}

pub(super) fn emit_int_typed(ctx: &EmitCtx<'_>, v: u128, ty: SqlType) -> Result<String> {
  if (ty == SqlType::I64 && i64::try_from(v).is_err())
    || (ty == SqlType::I128 && i128::try_from(v).is_err())
  {
    return Err(Error::plan(
      ctx.file,
      ctx.span,
      format!("signed integer literal {v} out of range"),
    ));
  }
  let mut buf = ItoaBuf::new();
  match ty {
    SqlType::U8 | SqlType::Bool => lua_be_lit(ctx, v, 1),
    SqlType::U32 => lua_be_lit(ctx, v, 4),
    SqlType::U64 | SqlType::I64 => {
      if v == 0 {
        Ok("ZERO8".to_owned())
      } else if v == 1 {
        Ok("ONE8".to_owned())
      } else {
        lua_be_lit(ctx, v, 8)
      }
    }
    SqlType::U128 | SqlType::I128 => lua_be_lit(ctx, v, 16),
    SqlType::Text | SqlType::Bytea | SqlType::Inet => Ok(lua_str_lit(buf.format(v))),
  }
}

fn emit_neg_int_typed(ctx: &EmitCtx<'_>, v: u128, ty: SqlType) -> Result<String> {
  if v == 0 {
    return emit_int_typed(ctx, 0, ty);
  }
  if !ty.signed() && ty.integer() {
    return Err(Error::plan(
      ctx.file,
      ctx.span,
      format!("negative integer literal -{v} out of range for unsigned {ty:?}"),
    ));
  }
  match ty {
    SqlType::I64 => {
      if v > (1u128 << 63) {
        return Err(Error::plan(
          ctx.file,
          ctx.span,
          format!("signed integer literal -{v} out of range for i64"),
        ));
      }
      let iv = if v == (1u128 << 63) {
        i64::MIN
      } else {
        -(v as i64)
      };
      Ok(lua_byte_lit(&iv.to_be_bytes(), false))
    }
    SqlType::I128 => {
      if v > (1u128 << 127) {
        return Err(Error::plan(
          ctx.file,
          ctx.span,
          format!("signed integer literal -{v} out of range for i128"),
        ));
      }
      let twos_comp = (!v).wrapping_add(1);
      Ok(lua_byte_lit(&twos_comp.to_be_bytes(), false))
    }
    _ => Ok(lua_str_lit(&format!("-{v}"))),
  }
}

/// Emit exact lossless big-endian Lua byte literal (avoids IEEE-754 53-bit truncation).
fn lua_be_lit(ctx: &EmitCtx<'_>, val: u128, byte_len: usize) -> Result<String> {
  if byte_len < 16 && val >= (1u128 << (byte_len * 8)) {
    return Err(Error::plan(
      ctx.file,
      ctx.span,
      format!("integer literal {val} overflows {byte_len}-byte target type"),
    ));
  }
  let byte_li = val.to_be_bytes();
  Ok(lua_byte_lit(&byte_li[16 - byte_len..], false))
}

pub(super) fn lua_str_lit(s: &str) -> String {
  lua_byte_lit(s.as_bytes(), true)
}

pub(super) fn lua_byte_lit(slice: &[u8], escape_cr_lf: bool) -> String {
  let mut buf = ItoaBuf::new();
  let mut out = String::with_capacity(slice.len() * 4 + 2);
  out.push('\'');
  for &b in slice {
    match b {
      b'\\' => out.push_str("\\\\"),
      b'\'' => out.push_str("\\'"),
      b'\n' if escape_cr_lf => out.push_str("\\n"),
      b'\r' if escape_cr_lf => out.push_str("\\r"),
      0 => out.push_str("\\000"),
      b if b.is_ascii_graphic() || b == b' ' => out.push(b as char),
      other => {
        out.push('\\');
        let dec = buf.format(other);
        for _ in 0..3usize.saturating_sub(dec.len()) {
          out.push('0');
        }
        out.push_str(dec);
      }
    }
  }
  out.push('\'');
  out
}
