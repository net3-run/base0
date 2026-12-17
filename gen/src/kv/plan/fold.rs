use std::{cmp::Ordering, fmt};

use super::{BoundExpr, BoundStmt};
use crate::{
  Error, Result,
  span::Span,
  sql::ast::{BinOp, Expr, SqlType},
};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(in crate::kv) enum ConstInt {
  /// Strictly positive magnitude of a negative integer (`-(mag)`).
  Neg(u128),
  /// Zero or positive integer (`0..=u128::MAX`).
  NonNeg(u128),
}

impl ConstInt {
  pub const ZERO: Self = Self::NonNeg(0);
  pub const ONE: Self = Self::NonNeg(1);

  pub fn checked_neg(self) -> Self {
    match self {
      Self::NonNeg(0) => Self::NonNeg(0),
      Self::NonNeg(m) => Self::Neg(m),
      Self::Neg(m) => Self::NonNeg(m),
    }
  }

  pub fn checked_add(self, rhs: Self) -> Option<Self> {
    match (self, rhs) {
      (Self::NonNeg(a), Self::NonNeg(b)) => a.checked_add(b).map(Self::NonNeg),
      (Self::Neg(a), Self::Neg(b)) => a.checked_add(b).map(Self::Neg),
      (Self::NonNeg(a), Self::Neg(b)) => Some(if a >= b {
        Self::NonNeg(a - b)
      } else {
        Self::Neg(b - a)
      }),
      (Self::Neg(a), Self::NonNeg(b)) => Some(if b >= a {
        Self::NonNeg(b - a)
      } else {
        Self::Neg(a - b)
      }),
    }
  }

  pub fn checked_sub(self, rhs: Self) -> Option<Self> {
    self.checked_add(rhs.checked_neg())
  }

  pub fn as_i128(self) -> Option<i128> {
    match self {
      Self::NonNeg(v) => i128::try_from(v).ok(),
      Self::Neg(m) => {
        if m == (1u128 << 127) {
          Some(i128::MIN)
        } else {
          i128::try_from(m).ok().map(|v| -v)
        }
      }
    }
  }
}

impl Ord for ConstInt {
  fn cmp(&self, other: &Self) -> Ordering {
    match (self, other) {
      (Self::Neg(_), Self::NonNeg(_)) => Ordering::Less,
      (Self::NonNeg(_), Self::Neg(_)) => Ordering::Greater,
      (Self::NonNeg(a), Self::NonNeg(b)) => a.cmp(b),
      (Self::Neg(a), Self::Neg(b)) => b.cmp(a),
    }
  }
}

impl PartialOrd for ConstInt {
  fn partial_cmp(&self, other: &Self) -> Option<Ordering> {
    Some(self.cmp(other))
  }
}

impl fmt::Display for ConstInt {
  fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
    match self {
      Self::NonNeg(v) => write!(f, "{v}"),
      Self::Neg(m) => write!(f, "-{m}"),
    }
  }
}

/// Return true only when `expr` is provably non-null (literals and casts/negs of them).
fn is_non_null_const<S>(expr: &Expr<S>) -> bool {
  match expr {
    Expr::Int(_) | Expr::Str(_) | Expr::Bool(_) | Expr::NowEpoch => true,
    Expr::Neg(sub) => is_non_null_const(sub),
    Expr::Cast { expr: sub, ty } => *ty != SqlType::Inet && is_non_null_const(sub),
    _ => false,
  }
}

/// Extract a compile-time constant integer as `(value, optional_type)`.
pub(in crate::kv) fn as_const_int<S>(expr: &Expr<S>) -> Option<(ConstInt, Option<SqlType>)> {
  match expr {
    Expr::Int(v) => Some((ConstInt::NonNeg(*v), None)),
    Expr::Neg(inner) => match inner.as_ref() {
      Expr::Int(v) => Some((ConstInt::NonNeg(*v).checked_neg(), None)),
      _ => None,
    },
    Expr::Cast { expr: inner, ty } if ty.integer() => {
      let (v, _) = as_const_int(inner)?;
      Some((v, Some(*ty)))
    }
    _ => None,
  }
}

fn check_int_bound(val: ConstInt, ty: SqlType, file: &str, span: Span) -> Result<()> {
  let ok = match ty {
    SqlType::U8 => matches!(val, ConstInt::NonNeg(v) if v <= u128::from(u8::MAX)),
    SqlType::U32 => matches!(val, ConstInt::NonNeg(v) if v <= u128::from(u32::MAX)),
    SqlType::U64 => matches!(val, ConstInt::NonNeg(v) if v <= u128::from(u64::MAX)),
    SqlType::I64 => val
      .as_i128()
      .is_some_and(|n| (i128::from(i64::MIN)..=i128::from(i64::MAX)).contains(&n)),
    SqlType::U128 => matches!(val, ConstInt::NonNeg(_)),
    SqlType::I128 => val.as_i128().is_some(),
    _ => false,
  };
  if ok {
    Ok(())
  } else {
    Err(Error::plan(
      file,
      span,
      format!("integer constant {val} out of range for {ty:?}"),
    ))
  }
}

fn make_const_int<S>(
  val: ConstInt,
  ty: Option<SqlType>,
  file: &str,
  span: Span,
) -> Result<Expr<S>> {
  if let Some(t) = ty {
    check_int_bound(val, t, file, span)?;
  }
  let base = match val {
    ConstInt::NonNeg(v) => Expr::Int(v),
    ConstInt::Neg(m) => Expr::Neg(Box::new(Expr::Int(m))),
  };
  Ok(match ty {
    Some(t) => Expr::Cast {
      expr: Box::new(base),
      ty: t,
    },
    None => base,
  })
}

fn wider_int_ty(a: Option<SqlType>, b: Option<SqlType>) -> Option<SqlType> {
  match (a, b) {
    (Some(x), Some(y)) => Some(match (x, y) {
      (SqlType::U128, _) | (_, SqlType::U128) => SqlType::U128,
      (SqlType::I128, _) | (_, SqlType::I128) => SqlType::I128,
      (SqlType::U64, _) | (_, SqlType::U64) => SqlType::U64,
      (SqlType::I64, _) | (_, SqlType::I64) => SqlType::I64,
      (SqlType::U32, _) | (_, SqlType::U32) => SqlType::U32,
      (SqlType::U8, _) | (_, SqlType::U8) => SqlType::U8,
      _ => x,
    }),
    (Some(x), None) | (None, Some(x)) => Some(x),
    (None, None) => None,
  }
}

/// Check whether `expr` is pure (contains no subqueries or runtime errors) for boolean short-circuit folding.
fn is_pure_const_fold<S>(expr: &Expr<S>) -> bool {
  match expr {
    Expr::Int(_) | Expr::Str(_) | Expr::Bool(_) | Expr::Null | Expr::NowEpoch => true,
    Expr::Neg(e) | Expr::Not(e) | Expr::IsNull { expr: e, .. } => is_pure_const_fold(e),
    Expr::Cast { expr: e, ty } => !ty.integer() && is_pure_const_fold(e),
    Expr::Binary {
      op: BinOp::Add | BinOp::Sub,
      ..
    } => false,
    Expr::Binary { lhs, rhs, .. } => is_pure_const_fold(lhs) && is_pure_const_fold(rhs),
    _ => false,
  }
}

#[inline]
const fn invert_cmp_op(op: BinOp) -> Option<BinOp> {
  match op {
    BinOp::Eq => Some(BinOp::Ne),
    BinOp::Ne => Some(BinOp::Eq),
    BinOp::Lt => Some(BinOp::Ge),
    BinOp::Le => Some(BinOp::Gt),
    BinOp::Gt => Some(BinOp::Le),
    BinOp::Ge => Some(BinOp::Lt),
    _ => None,
  }
}

/// Fold constants and normalize algebraic/3VL expressions at compile time.
pub(super) fn fold_expr(
  expr: BoundExpr<BoundStmt>,
  file: &str,
  span: Span,
) -> Result<BoundExpr<BoundStmt>> {
  match expr {
    Expr::Neg(inner) => {
      let inner = fold_expr(*inner, file, span)?;
      match inner {
        Expr::Null => Ok(Expr::Null),
        Expr::Int(0) => Ok(Expr::Int(0)),
        Expr::Neg(x) => Ok(*x),
        Expr::Cast { expr: x, ty } if ty.integer() => {
          if let Some((v, _)) = as_const_int(&x) {
            make_const_int(v.checked_neg(), Some(ty), file, span)
          } else {
            Ok(Expr::Neg(Box::new(Expr::Cast { expr: x, ty })))
          }
        }
        other => Ok(Expr::Neg(Box::new(other))),
      }
    }
    Expr::Not(inner) => {
      let inner = fold_expr(*inner, file, span)?;
      match inner {
        Expr::Bool(b) => Ok(Expr::Bool(!b)),
        Expr::Null => Ok(Expr::Null),
        Expr::Not(x) => Ok(*x),
        Expr::IsNull { expr: e, negated } => Ok(Expr::IsNull {
          expr: e,
          negated: !negated,
        }),
        Expr::In {
          expr: e,
          list,
          negated,
        } => Ok(Expr::In {
          expr: e,
          list,
          negated: !negated,
        }),
        Expr::Binary { op, lhs, rhs } => {
          if let Some(inv) = invert_cmp_op(op) {
            Ok(Expr::Binary { op: inv, lhs, rhs })
          } else if op == BinOp::And {
            let l = fold_expr(Expr::Not(lhs), file, span)?;
            let r = fold_expr(Expr::Not(rhs), file, span)?;
            fold_expr(
              Expr::Binary {
                op: BinOp::Or,
                lhs: Box::new(l),
                rhs: Box::new(r),
              },
              file,
              span,
            )
          } else if op == BinOp::Or {
            let l = fold_expr(Expr::Not(lhs), file, span)?;
            let r = fold_expr(Expr::Not(rhs), file, span)?;
            fold_expr(
              Expr::Binary {
                op: BinOp::And,
                lhs: Box::new(l),
                rhs: Box::new(r),
              },
              file,
              span,
            )
          } else {
            Ok(Expr::Not(Box::new(Expr::Binary { op, lhs, rhs })))
          }
        }
        other => Ok(Expr::Not(Box::new(other))),
      }
    }
    Expr::Cast { expr: inner, ty } => {
      let inner = fold_expr(*inner, file, span)?;
      match inner {
        Expr::Null => Ok(Expr::Null),
        Expr::Cast {
          expr: deep,
          ty: inner_ty,
        } if inner_ty == ty => Ok(Expr::Cast { expr: deep, ty }),
        other => {
          if ty.integer()
            && let Some((v, _)) = as_const_int(&other)
          {
            return make_const_int(v, Some(ty), file, span);
          }
          Ok(Expr::Cast {
            expr: Box::new(other),
            ty,
          })
        }
      }
    }
    Expr::IsNull {
      expr: inner,
      negated,
    } => {
      let inner = fold_expr(*inner, file, span)?;
      match &inner {
        Expr::Null => Ok(Expr::Bool(!negated)),
        e if is_non_null_const(e) => Ok(Expr::Bool(negated)),
        _ => Ok(Expr::IsNull {
          expr: Box::new(inner),
          negated,
        }),
      }
    }
    Expr::Call { name, arg_li } => {
      let mut folded_li = Vec::with_capacity(arg_li.len());
      for a in arg_li {
        folded_li.push(fold_expr(a, file, span)?);
      }
      if name == "lower"
        && let [Expr::Str(s)] = folded_li.as_slice()
      {
        return Ok(Expr::Str(s.to_lowercase()));
      }
      if name == "coalesce" && !folded_li.is_empty() {
        let mut kept = Vec::with_capacity(folded_li.len());
        for arg in folded_li {
          if matches!(arg, Expr::Null) {
            continue;
          }
          let non_null_lit = is_non_null_const(&arg);
          kept.push(arg);
          if non_null_lit {
            break;
          }
        }
        if kept.is_empty() {
          return Ok(Expr::Null);
        }
        if kept.len() == 1 {
          return Ok(kept.into_iter().next().expect("single item"));
        }
        return Ok(Expr::Call { name, arg_li: kept });
      }
      Ok(Expr::Call {
        name,
        arg_li: folded_li,
      })
    }
    Expr::CountDistinct(arg) => Ok(Expr::CountDistinct(Box::new(fold_expr(*arg, file, span)?))),
    Expr::Binary { op, lhs, rhs } => {
      let lhs = fold_expr(*lhs, file, span)?;
      let rhs = fold_expr(*rhs, file, span)?;
      if matches!(op, BinOp::And | BinOp::Or) {
        return Ok(fold_bool_bin(op, lhs, rhs));
      }
      if op == BinOp::Concat {
        if matches!(lhs, Expr::Null) || matches!(rhs, Expr::Null) {
          return Ok(Expr::Null);
        }
        if let (Expr::Str(a), Expr::Str(b)) = (&lhs, &rhs) {
          return Ok(Expr::Str(format!("{a}{b}")));
        }
        return Ok(Expr::Binary {
          op,
          lhs: Box::new(lhs),
          rhs: Box::new(rhs),
        });
      }
      if matches!(lhs, Expr::Null) || matches!(rhs, Expr::Null) {
        return Ok(Expr::Null);
      }
      if matches!(op, BinOp::Add | BinOp::Sub)
        && let (Some((a, ta)), Some((b, tb))) = (as_const_int(&lhs), as_const_int(&rhs))
      {
        let ty = wider_int_ty(ta, tb);
        let res = if op == BinOp::Add {
          a.checked_add(b)
        } else {
          a.checked_sub(b)
        }
        .ok_or_else(|| Error::plan(file, span, "integer constant arithmetic overflow"))?;
        return make_const_int(res, ty, file, span);
      }
      if matches!(
        op,
        BinOp::Eq | BinOp::Ne | BinOp::Lt | BinOp::Le | BinOp::Gt | BinOp::Ge
      ) {
        if let (Some((a, _)), Some((b, _))) = (as_const_int(&lhs), as_const_int(&rhs)) {
          let ord = a.cmp(&b);
          return Ok(Expr::Bool(eval_ord(op, ord)));
        }
        if let (Expr::Str(a), Expr::Str(b)) = (&lhs, &rhs) {
          return Ok(Expr::Bool(eval_ord(op, a.cmp(b))));
        }
        if let (Expr::Bool(a), Expr::Bool(b)) = (&lhs, &rhs) {
          return Ok(Expr::Bool(eval_ord(op, a.cmp(b))));
        }
      }
      Ok(Expr::Binary {
        op,
        lhs: Box::new(lhs),
        rhs: Box::new(rhs),
      })
    }
    Expr::In {
      expr: inner,
      list,
      negated,
    } => {
      let inner = fold_expr(*inner, file, span)?;
      let mut folded_li = Vec::with_capacity(list.len());
      for item in list {
        folded_li.push(fold_expr(item, file, span)?);
      }
      if !negated && folded_li.len() == 1 {
        let only = folded_li.into_iter().next().expect("single item");
        return fold_expr(
          Expr::Binary {
            op: BinOp::Eq,
            lhs: Box::new(inner),
            rhs: Box::new(only),
          },
          file,
          span,
        );
      }
      Ok(Expr::In {
        expr: Box::new(inner),
        list: folded_li,
        negated,
      })
    }
    Expr::Tuple(li) => {
      let mut out = Vec::with_capacity(li.len());
      for e in li {
        out.push(fold_expr(e, file, span)?);
      }
      Ok(Expr::Tuple(out))
    }
    other => Ok(other),
  }
}

#[inline]
fn eval_ord(op: BinOp, ord: Ordering) -> bool {
  match op {
    BinOp::Eq => ord.is_eq(),
    BinOp::Ne => ord.is_ne(),
    BinOp::Lt => ord.is_lt(),
    BinOp::Le => ord.is_le(),
    BinOp::Gt => ord.is_gt(),
    BinOp::Ge => ord.is_ge(),
    _ => unreachable!(),
  }
}

fn fold_bool_bin(
  op: BinOp,
  lhs: BoundExpr<BoundStmt>,
  rhs: BoundExpr<BoundStmt>,
) -> BoundExpr<BoundStmt> {
  match (op, &lhs, &rhs) {
    (BinOp::And, Expr::Bool(false), _) if is_pure_const_fold(&rhs) => Expr::Bool(false),
    (BinOp::And, _, Expr::Bool(false)) if is_pure_const_fold(&lhs) => Expr::Bool(false),
    (BinOp::And, Expr::Bool(true), _) => rhs,
    (BinOp::And, _, Expr::Bool(true)) => lhs,
    (BinOp::And, Expr::Null, Expr::Null) => Expr::Null,
    (BinOp::Or, Expr::Bool(true), _) if is_pure_const_fold(&rhs) => Expr::Bool(true),
    (BinOp::Or, _, Expr::Bool(true)) if is_pure_const_fold(&lhs) => Expr::Bool(true),
    (BinOp::Or, Expr::Bool(false), _) => rhs,
    (BinOp::Or, _, Expr::Bool(false)) => lhs,
    (BinOp::Or, Expr::Null, Expr::Null) => Expr::Null,
    _ => Expr::Binary {
      op,
      lhs: Box::new(lhs),
      rhs: Box::new(rhs),
    },
  }
}
