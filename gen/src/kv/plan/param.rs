use super::scope::ColScope;
use crate::sql::ast::{Assign, BinOp, ConflictAction, Expr, OrderItem, SelectItem};

/// Bound variant types sharing the generic AST enums.
pub type BoundExpr<S> = Expr<S>;
pub type BoundSelectItem<S> = SelectItem<S>;
pub type BoundOrderItem<S> = OrderItem<S>;
pub type BoundAssign<S> = Assign<S>;
pub type BoundConflictAction<S> = ConflictAction<S>;

pub(super) fn split_and<S>(expr: Expr<S>, out_li: &mut Vec<Expr<S>>) {
  match expr {
    Expr::Binary {
      op: BinOp::And,
      lhs,
      rhs,
    } => {
      split_and(*lhs, out_li);
      split_and(*rhs, out_li);
    }
    // Row equality is the conjunction of component equalities, including UNKNOWN.
    Expr::Binary {
      op: BinOp::Eq,
      mut lhs,
      mut rhs,
    } => {
      if let (Expr::Tuple(left), Expr::Tuple(right)) = (&mut *lhs, &mut *rhs)
        && !left.is_empty()
        && left.len() == right.len()
      {
        out_li.extend(
          left
            .drain(..)
            .zip(right.drain(..))
            .map(|(a, b)| Expr::Binary {
              op: BinOp::Eq,
              lhs: Box::new(a),
              rhs: Box::new(b),
            }),
        );
      } else {
        out_li.push(Expr::Binary {
          op: BinOp::Eq,
          lhs,
          rhs,
        });
      }
    }
    other => out_li.push(other),
  }
}

/// Split a top-level disjunction (`a OR b OR c`) into branch expressions.
pub(super) fn split_or<'a, S>(expr: &'a Expr<S>, out_li: &mut Vec<&'a Expr<S>>) {
  match expr {
    Expr::Binary {
      op: BinOp::Or,
      lhs,
      rhs,
    } => {
      split_or(lhs, out_li);
      split_or(rhs, out_li);
    }
    other => out_li.push(other),
  }
}

pub(super) fn matches_col_expr<'a, S>(expr: &'a Expr<S>, cs: &ColScope<'_>) -> Option<&'a str> {
  match expr {
    Expr::Col { qualifier, name } => match qualifier.as_deref() {
      Some(q) if q == cs.alias => Some(name),
      None if cs.owns_unqual(name) => Some(name),
      _ => None,
    },
    // A width-changing cast must run before comparing or sorting the column.
    Expr::Cast { expr: inner, ty } => {
      let name = matches_col_expr(inner, cs)?;
      (cs.tbl.col(name)?.ty == *ty).then_some(name)
    }
    _ => None,
  }
}
