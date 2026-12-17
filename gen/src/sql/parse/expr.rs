use crate::{
  Result,
  sql::{
    ast::{BinOp, Expr, SqlType},
    lex::{Kw, TokKind},
    parse::{Cursor, stmt},
  },
};

pub(crate) fn parse_type(cur: &mut Cursor<'_>) -> Result<SqlType> {
  if cur.eat_kw(Kw::Bigint) {
    return Ok(SqlType::I64);
  }
  if cur.eat_kw(Kw::Bool) || cur.eat_kw(Kw::Boolean) {
    return Ok(SqlType::Bool);
  }
  if let Some(TokKind::Ident(name)) = cur.peek().map(|t| &t.kind)
    && let Some(ty) = SqlType::parse_name(name)
  {
    cur.advance();
    return Ok(ty);
  }
  Err(cur.err("unsupported or unrecognized SQL type"))
}

pub(crate) fn parse_expr(cur: &mut Cursor<'_>) -> Result<Expr> {
  parse_or(cur)
}

fn parse_or(cur: &mut Cursor<'_>) -> Result<Expr> {
  let mut lhs = parse_and(cur)?;
  while cur.eat_kw(Kw::Or) {
    let rhs = parse_and(cur)?;
    lhs = Expr::Binary {
      op: BinOp::Or,
      lhs: Box::new(lhs),
      rhs: Box::new(rhs),
    };
  }
  Ok(lhs)
}

fn parse_and(cur: &mut Cursor<'_>) -> Result<Expr> {
  let mut lhs = parse_not(cur)?;
  while cur.eat_kw(Kw::And) {
    let rhs = parse_not(cur)?;
    lhs = Expr::Binary {
      op: BinOp::And,
      lhs: Box::new(lhs),
      rhs: Box::new(rhs),
    };
  }
  Ok(lhs)
}

fn parse_not(cur: &mut Cursor<'_>) -> Result<Expr> {
  if cur.eat_kw(Kw::Not) {
    return Ok(Expr::Not(Box::new(parse_not(cur)?)));
  }
  parse_cmp(cur)
}

fn parse_cmp(cur: &mut Cursor<'_>) -> Result<Expr> {
  let lhs = parse_concat(cur)?;

  if cur.eat_kw(Kw::Is) {
    let negated = cur.eat_kw(Kw::Not);
    cur.expect_kw(Kw::Null, "expected NULL after IS [NOT]")?;
    return Ok(Expr::IsNull {
      expr: Box::new(lhs),
      negated,
    });
  }

  if cur.at_kw(Kw::Not) && cur.peek_kw(1, Kw::In) {
    cur.advance();
    cur.advance();
    cur.expect(TokKind::LParen, "expected '(' after IN")?;
    let list = parse_arg_li(cur, "expected ')' after IN list")?;
    if list.is_empty() {
      return Err(cur.err("IN (...) requires at least one expression"));
    }
    return Ok(Expr::In {
      expr: Box::new(lhs),
      list,
      negated: true,
    });
  }
  if cur.eat_kw(Kw::In) {
    cur.expect(TokKind::LParen, "expected '(' after IN")?;
    let list = parse_arg_li(cur, "expected ')' after IN list")?;
    if list.is_empty() {
      return Err(cur.err("IN (...) requires at least one expression"));
    }
    return Ok(Expr::In {
      expr: Box::new(lhs),
      list,
      negated: false,
    });
  }

  let op = match cur.peek().map(|t| &t.kind) {
    Some(TokKind::Eq) => Some(BinOp::Eq),
    Some(TokKind::Ne) => Some(BinOp::Ne),
    Some(TokKind::Lt) => Some(BinOp::Lt),
    Some(TokKind::Le) => Some(BinOp::Le),
    Some(TokKind::Gt) => Some(BinOp::Gt),
    Some(TokKind::Ge) => Some(BinOp::Ge),
    _ => None,
  };
  if let Some(op) = op {
    cur.advance();
    let rhs = parse_concat(cur)?;
    return Ok(Expr::Binary {
      op,
      lhs: Box::new(lhs),
      rhs: Box::new(rhs),
    });
  }
  Ok(lhs)
}

fn parse_concat(cur: &mut Cursor<'_>) -> Result<Expr> {
  let mut lhs = parse_add(cur)?;
  while cur.eat(TokKind::Concat) {
    let rhs = parse_add(cur)?;
    lhs = Expr::Binary {
      op: BinOp::Concat,
      lhs: Box::new(lhs),
      rhs: Box::new(rhs),
    };
  }
  Ok(lhs)
}

fn parse_add(cur: &mut Cursor<'_>) -> Result<Expr> {
  let mut lhs = parse_unary(cur)?;
  loop {
    let op = match cur.peek().map(|t| &t.kind) {
      Some(TokKind::Plus) => Some(BinOp::Add),
      Some(TokKind::Minus) => Some(BinOp::Sub),
      _ => None,
    };
    let Some(op) = op else {
      break;
    };
    cur.advance();
    let rhs = parse_unary(cur)?;
    lhs = Expr::Binary {
      op,
      lhs: Box::new(lhs),
      rhs: Box::new(rhs),
    };
  }
  Ok(lhs)
}

fn parse_unary(cur: &mut Cursor<'_>) -> Result<Expr> {
  if cur.eat(TokKind::Minus) {
    return Ok(Expr::Neg(Box::new(parse_unary(cur)?)));
  }
  if cur.eat(TokKind::Plus) {
    return parse_unary(cur);
  }
  parse_postfix(cur)
}

fn parse_postfix(cur: &mut Cursor<'_>) -> Result<Expr> {
  let mut expr = parse_primary(cur)?;
  while cur.eat(TokKind::Cast) {
    let ty = parse_type(cur)?;
    if matches!(expr, Expr::NowEpoch) {
      continue;
    }
    expr = Expr::Cast {
      expr: Box::new(expr),
      ty,
    };
  }
  Ok(expr)
}

fn parse_primary(cur: &mut Cursor<'_>) -> Result<Expr> {
  let Some(tok) = cur.peek() else {
    return Err(cur.err("unexpected end of input in expression"));
  };
  match &tok.kind {
    TokKind::Param(idx) => {
      let idx = *idx;
      cur.advance();
      Ok(Expr::Param(idx))
    }
    TokKind::Int(val) => {
      let val = *val;
      cur.advance();
      Ok(Expr::Int(val))
    }
    TokKind::Str(s) => {
      let s = s.clone();
      cur.advance();
      Ok(Expr::Str(s))
    }
    TokKind::Kw(Kw::True) => {
      cur.advance();
      Ok(Expr::Bool(true))
    }
    TokKind::Kw(Kw::False) => {
      cur.advance();
      Ok(Expr::Bool(false))
    }
    TokKind::Kw(Kw::Null) => {
      cur.advance();
      Ok(Expr::Null)
    }
    TokKind::Kw(Kw::Exists) => {
      cur.advance();
      cur.expect(TokKind::LParen, "expected '(' after EXISTS")?;
      let sub = stmt::parse_stmt(cur)?;
      cur.expect(TokKind::RParen, "expected ')' after EXISTS subquery")?;
      Ok(Expr::Exists(Box::new(sub)))
    }
    TokKind::Kw(Kw::Floor) => {
      cur.advance();
      cur.expect(TokKind::LParen, "expected '(' after FLOOR")?;
      cur.expect_kw(
        Kw::Extract,
        "FLOOR requires EXTRACT(EPOCH FROM a supported clock)",
      )?;
      cur.expect(TokKind::LParen, "expected '(' after EXTRACT")?;
      parse_extract_epoch_now(cur)?;
      cur.expect(TokKind::RParen, "expected ')' closing FLOOR")?;
      Ok(Expr::NowEpoch)
    }
    TokKind::Kw(Kw::Extract) => {
      cur.advance();
      cur.expect(TokKind::LParen, "expected '(' after EXTRACT")?;
      parse_extract_epoch_now(cur)?;
      Ok(Expr::NowEpoch)
    }
    TokKind::Kw(Kw::Greatest) => parse_call_named(cur, "greatest"),
    TokKind::Kw(Kw::Max) => parse_call_named(cur, "max"),
    TokKind::Star => {
      cur.advance();
      Ok(Expr::Col {
        qualifier: None,
        name: "*".to_owned(),
      })
    }
    TokKind::LParen => {
      cur.advance();
      if cur.at_kw(Kw::Select) || cur.at_kw(Kw::With) {
        let sub = stmt::parse_stmt(cur)?;
        cur.expect(TokKind::RParen, "expected ')' closing scalar subquery")?;
        return Ok(Expr::Subquery(Box::new(sub)));
      }
      let first = parse_expr(cur)?;
      if cur.eat(TokKind::Comma) {
        let mut item_li = vec![first];
        loop {
          item_li.push(parse_expr(cur)?);
          if !cur.eat(TokKind::Comma) {
            break;
          }
        }
        cur.expect(TokKind::RParen, "expected ')' closing tuple")?;
        Ok(Expr::Tuple(item_li))
      } else {
        cur.expect(TokKind::RParen, "expected ')'")?;
        Ok(first)
      }
    }
    TokKind::Ident(_) | TokKind::Kw(_) => {
      let name = cur.ident("expected identifier in expression")?;
      if cur.eat(TokKind::LParen) {
        if cur.eat_kw(Kw::Distinct) {
          if !name.eq_ignore_ascii_case("count") {
            return Err(cur.err(
              "DISTINCT modifier inside function calls is only supported in count(DISTINCT ...)",
            ));
          }
          let arg = parse_expr(cur)?;
          cur.expect(TokKind::RParen, "expected ')' closing count(DISTINCT ...)")?;
          return Ok(Expr::CountDistinct(Box::new(arg)));
        }
        let arg_li = parse_arg_li(cur, "expected ')' closing function call")?;
        return Ok(Expr::Call { name, arg_li });
      }
      if cur.eat(TokKind::Dot) {
        let mid = cur.ident("expected column name after '.'")?;
        if cur.eat(TokKind::Dot) {
          let col = cur.ident("expected column name after table '.'")?;
          return Ok(Expr::Col {
            qualifier: Some(mid),
            name: col,
          });
        }
        return Ok(Expr::Col {
          qualifier: Some(name),
          name: mid,
        });
      }
      Ok(Expr::Col {
        qualifier: None,
        name,
      })
    }
    _ => Err(cur.err("unexpected token in expression")),
  }
}

fn parse_call_named(cur: &mut Cursor<'_>, name: &str) -> Result<Expr> {
  cur.advance();
  cur.expect(TokKind::LParen, "expected '(' after function name")?;
  let arg_li = parse_arg_li(cur, "expected ')' after function arguments")?;
  Ok(Expr::Call {
    name: name.to_owned(),
    arg_li,
  })
}

fn parse_arg_li(cur: &mut Cursor<'_>, close_msg: &str) -> Result<Vec<Expr>> {
  let mut arg_li = Vec::new();
  if !cur.at(&TokKind::RParen) {
    loop {
      arg_li.push(parse_expr(cur)?);
      if !cur.eat(TokKind::Comma) {
        break;
      }
    }
  }
  cur.expect(TokKind::RParen, close_msg)?;
  Ok(arg_li)
}

fn parse_extract_epoch_now(cur: &mut Cursor<'_>) -> Result<()> {
  let field = cur.ident("expected EXTRACT field")?;
  if !field.eq_ignore_ascii_case("epoch") {
    return Err(cur.err("EXTRACT requires EPOCH FROM now() or clock_timestamp()"));
  }
  cur.expect_kw(Kw::From, "expected FROM after EPOCH")?;
  let fn_name = cur.ident("expected a clock function after FROM")?;
  if !fn_name.eq_ignore_ascii_case("now") && !fn_name.eq_ignore_ascii_case("clock_timestamp") {
    return Err(cur.err("EXTRACT requires EPOCH FROM now() or clock_timestamp()"));
  }
  cur.expect(TokKind::LParen, "expected '(' after clock function")?;
  cur.expect(TokKind::RParen, "expected ')' after clock function")?;
  cur.expect(TokKind::RParen, "expected ')' closing EXTRACT")?;
  Ok(())
}
