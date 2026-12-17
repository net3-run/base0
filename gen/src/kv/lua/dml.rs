use std::fmt::Write;

use super::{
  EmitCtx,
  expr::{emit_expr_for_type, zero_const_for_type},
};
pub(super) use super::{delete::emit_delete, insert::emit_insert, update::emit_update};
use crate::{
  Error, Result,
  kv::{
    plan::{BoundExpr, BoundStmt},
    schema::TableDef,
  },
  sql::ast::{Expr, FnRet, SqlType},
};

pub(super) fn init_cnt_var(
  out: &mut String,
  ctx: &mut EmitCtx<'_>,
  indent: &str,
  cte_out: Option<&str>,
) -> Option<String> {
  if cte_out.is_none() && matches!(ctx.ret, FnRet::Void) {
    return None;
  }
  let cnt_var = match cte_out {
    Some(cv) => cv.to_owned(),
    None => format!("cnt_{}", ctx.next_id()),
  };
  let _ = writeln!(out, "{indent}local {cnt_var} = 0");
  Some(cnt_var)
}

#[inline]
pub(super) fn emit_dml_void_ret(out: &mut String, ret: &FnRet, indent: &str) {
  if matches!(ret, FnRet::Void) {
    let _ = writeln!(out, "{indent}return");
  }
}

pub(super) fn emit_dml_ret(out: &mut String, ret: &FnRet, cnt_var: &str, indent: &str) {
  match ret {
    FnRet::Scalar(SqlType::Bool) => {
      let _ = writeln!(out, "{indent}return ({cnt_var} > 0)");
    }
    FnRet::Scalar(SqlType::U8) => {
      let _ = writeln!(out, "{indent}return schar({cnt_var})");
    }
    FnRet::Scalar(SqlType::U32) => {
      let _ = writeln!(out, "{indent}return be4({cnt_var})");
    }
    FnRet::Scalar(SqlType::U64 | SqlType::I64) => {
      let _ = writeln!(out, "{indent}return be8({cnt_var})");
    }
    FnRet::Void => {
      let _ = writeln!(out, "{indent}return");
    }
    _ => {
      let _ = writeln!(out, "{indent}return {cnt_var}");
    }
  }
}

pub(super) fn emit_zero_dml_ret(out: &mut String, ret: &FnRet, indent: &str) {
  match ret {
    FnRet::Void => {
      let _ = writeln!(out, "{indent}return");
    }
    FnRet::Scalar(SqlType::Bool) => {
      let _ = writeln!(out, "{indent}return false");
    }
    FnRet::Scalar(ty @ (SqlType::U8 | SqlType::U32 | SqlType::U64 | SqlType::I64)) => {
      let _ = writeln!(out, "{indent}return {}", zero_const_for_type(*ty));
    }
    _ => {
      let _ = writeln!(out, "{indent}return 0");
    }
  }
}

pub(super) fn emit_required(ty: SqlType, val: &str) -> String {
  if ty == SqlType::Inet {
    format!("required_inet({val})")
  } else {
    format!("required({val})")
  }
}

pub(super) fn build_insert_row_lit(
  out: &mut String,
  ctx: &mut EmitCtx<'_>,
  tbl: &TableDef,
  val_pair_li: &[(&str, String, bool)],
  indent: &str,
) -> Result<String> {
  let mut part_li = Vec::with_capacity(tbl.col_li.len());
  for col in &tbl.col_li {
    if let Some((_, val, non_null)) = val_pair_li.iter().find(|(name, ..)| *name == col.name) {
      if col.not_null && !non_null {
        part_li.push(format!("{} = {}", col.name, emit_required(col.ty, val)));
      } else {
        part_li.push(format!("{} = {val}", col.name));
      }
      continue;
    }
    let expr_str = if col.primary_key {
      match &col.default {
        Some(def) if !is_nextval_expr(def) => {
          let bound = lift_default_expr(def);
          emit_expr_for_type(out, ctx, &bound, Some(col.ty), indent)?
        }
        Some(_) => continue,
        None => {
          return Err(Error::plan(
            ctx.file,
            ctx.span,
            format!("missing primary key {}.{}", tbl.name, col.name),
          ));
        }
      }
    } else if let Some(def) = &col.default {
      let bound = lift_default_expr(def);
      emit_expr_for_type(out, ctx, &bound, Some(col.ty), indent)?
    } else if !col.not_null {
      continue;
    } else {
      return Err(Error::plan(
        ctx.file,
        ctx.span,
        format!("missing required column {}.{}", tbl.name, col.name),
      ));
    };
    part_li.push(format!("{} = {expr_str}", col.name));
  }
  Ok(format!("{{ {} }}", part_li.join(", ")))
}

pub(super) fn is_nextval_expr(expr: &Expr) -> bool {
  match expr {
    Expr::Call { name, .. } => name.eq_ignore_ascii_case("nextval"),
    Expr::Cast { expr, .. } => is_nextval_expr(expr),
    _ => false,
  }
}

fn lift_default_expr(expr: &Expr) -> BoundExpr<BoundStmt> {
  match expr {
    Expr::Param(idx) => Expr::Param(*idx),
    Expr::Col { qualifier, name } => Expr::Col {
      qualifier: qualifier.clone(),
      name: name.clone(),
    },
    Expr::Int(v) => Expr::Int(*v),
    Expr::Str(s) => Expr::Str(s.clone()),
    Expr::Bool(b) => Expr::Bool(*b),
    Expr::Null => Expr::Null,
    Expr::NowEpoch => Expr::NowEpoch,
    Expr::Neg(expr) => Expr::Neg(Box::new(lift_default_expr(expr))),
    Expr::Not(expr) => Expr::Not(Box::new(lift_default_expr(expr))),
    Expr::Cast { expr, ty } => Expr::Cast {
      expr: Box::new(lift_default_expr(expr)),
      ty: *ty,
    },
    Expr::In {
      expr,
      list,
      negated,
    } => Expr::In {
      expr: Box::new(lift_default_expr(expr)),
      list: list.iter().map(lift_default_expr).collect(),
      negated: *negated,
    },
    Expr::Call { name, arg_li } => Expr::Call {
      name: name.clone(),
      arg_li: arg_li.iter().map(lift_default_expr).collect(),
    },
    Expr::CountDistinct(expr) => Expr::CountDistinct(Box::new(lift_default_expr(expr))),
    Expr::Binary { op, lhs, rhs } => Expr::Binary {
      op: *op,
      lhs: Box::new(lift_default_expr(lhs)),
      rhs: Box::new(lift_default_expr(rhs)),
    },
    Expr::IsNull { expr, negated } => Expr::IsNull {
      expr: Box::new(lift_default_expr(expr)),
      negated: *negated,
    },
    Expr::Tuple(li) => Expr::Tuple(li.iter().map(lift_default_expr).collect()),
    Expr::Subquery(_) | Expr::Exists(_) => Expr::Null,
  }
}
