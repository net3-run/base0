use crate::{
  Result,
  sql::{
    ast::{ColDecl, FnDirective, IndexCol, IndexDecl, SeqDecl, TableDecl, Unit},
    lex::{Kw, TokKind},
    parse::{Cursor, expr, func, skip_until_semi, stmt},
  },
};

pub(crate) fn parse_create(cur: &mut Cursor<'_>, directive: FnDirective) -> Result<Unit> {
  let span = cur.span();
  cur.expect_kw(Kw::Create, "expected CREATE")?;

  if cur.eat_kw(Kw::Or) {
    cur.expect_kw(Kw::Replace, "expected REPLACE after CREATE OR")?;
    if cur.at_kw(Kw::Function) {
      return Ok(Unit::Fn(func::parse_fn(cur, span, directive)?));
    }
    return Err(cur.err("expected FUNCTION after CREATE OR REPLACE"));
  }

  if cur.at_kw(Kw::Function) {
    return Ok(Unit::Fn(func::parse_fn(cur, span, directive)?));
  }

  if directive != FnDirective::default() {
    return Err(cur.err("compiler directives may only precede CREATE FUNCTION"));
  }

  if cur.eat_kw(Kw::Sequence) {
    skip_if_not_exists(cur)?;
    let name = cur.table_name("expected sequence name")?;
    skip_until_semi(cur);
    return Ok(Unit::Sequence(SeqDecl {
      name,
      file: cur.file.to_owned(),
      span,
    }));
  }

  if cur.eat_kw(Kw::Table) {
    skip_if_not_exists(cur)?;
    let name = cur.table_name("expected table name")?;
    cur.expect(TokKind::LParen, "expected '(' after table name")?;
    let mut col_li = Vec::new();
    if !cur.at(&TokKind::RParen) {
      loop {
        col_li.push(parse_col_decl(cur)?);
        if !cur.eat(TokKind::Comma) {
          break;
        }
      }
    }
    cur.expect(TokKind::RParen, "expected ')' after table columns")?;
    if cur.eat_kw(Kw::With) {
      skip_paren_group(cur)?;
    }
    let _ = cur.eat(TokKind::Semi);
    return Ok(Unit::Table(TableDecl {
      permanent: false,
      name,
      col_li,
      file: cur.file.to_owned(),
      span,
    }));
  }

  let unique = cur.eat_kw(Kw::Unique);
  if cur.eat_kw(Kw::Index) {
    skip_if_not_exists(cur)?;
    let name = cur.table_name("expected index name")?;
    cur.expect_kw(Kw::On, "expected ON in CREATE INDEX")?;
    let table = cur.table_name("expected table name in CREATE INDEX")?;

    if cur.eat_kw(Kw::Using) && !(cur.eat_kw(Kw::Brin) || cur.eat_kw(Kw::Btree)) {
      return Err(cur.err("expected btree or brin after USING"));
    }

    cur.expect(TokKind::LParen, "expected '(' for index columns")?;
    let mut key_li = Vec::new();
    loop {
      let col = cur.ident("expected index column name")?;
      let asc = if cur.eat_kw(Kw::Desc) {
        false
      } else {
        let _ = cur.eat_kw(Kw::Asc);
        true
      };
      let nulls_first = stmt::parse_nulls_order(cur, asc)?;
      key_li.push(IndexCol {
        name: col,
        asc,
        nulls_first,
      });
      if !cur.eat(TokKind::Comma) {
        break;
      }
    }
    cur.expect(TokKind::RParen, "expected ')' closing index columns")?;

    if cur.eat_kw(Kw::With) {
      skip_paren_group(cur)?;
    }

    let mut include_li = Vec::new();
    if cur.eat_kw(Kw::Include) {
      cur.expect(TokKind::LParen, "expected '(' after INCLUDE")?;
      include_li = cur.ident_li(
        "expected INCLUDE column name",
        "expected ')' closing INCLUDE",
      )?;
    }

    if cur.eat_kw(Kw::With) {
      skip_paren_group(cur)?;
    }

    let where_pred = if cur.eat_kw(Kw::Where) {
      Some(expr::parse_expr(cur)?)
    } else {
      None
    };

    let _ = cur.eat(TokKind::Semi);
    return Ok(Unit::Index(IndexDecl {
      name,
      table,
      unique,
      key_li,
      include_li,
      where_pred,
      file: cur.file.to_owned(),
      span,
    }));
  }

  if unique {
    return Err(cur.err("expected INDEX after CREATE UNIQUE"));
  }

  if cur.eat_kw(Kw::Extension) || cur.eat_kw(Kw::Operator) {
    skip_until_semi(cur);
    return Ok(Unit::Skip);
  }

  Err(cur.err("unsupported CREATE target"))
}

fn parse_col_decl(cur: &mut Cursor<'_>) -> Result<ColDecl> {
  let span = cur.span();
  let name = cur.ident("expected column name")?;
  let ty = expr::parse_type(cur)?;
  let mut not_null = false;
  let mut primary_key = false;
  let mut default = None;

  loop {
    if cur.eat_kw(Kw::Not) {
      cur.expect_kw(Kw::Null, "expected NULL after NOT")?;
      not_null = true;
    } else if cur.eat_kw(Kw::Null) {
      not_null = false;
    } else if cur.eat_kw(Kw::Primary) {
      cur.expect_kw(Kw::Key, "expected KEY after PRIMARY")?;
      primary_key = true;
      not_null = true;
    } else if cur.eat_kw(Kw::Default) {
      default = Some(expr::parse_expr(cur)?);
    } else {
      break;
    }
  }

  Ok(ColDecl {
    name,
    ty,
    not_null,
    primary_key,
    default,
    span,
  })
}

fn skip_if_not_exists(cur: &mut Cursor<'_>) -> Result<()> {
  if cur.eat_kw(Kw::If) {
    cur.expect_kw(Kw::Not, "expected NOT after IF")?;
    let kw_exists = cur.eat_kw(Kw::Exists);
    if !kw_exists {
      return Err(cur.err("expected EXISTS after IF NOT"));
    }
  }
  Ok(())
}

fn skip_paren_group(cur: &mut Cursor<'_>) -> Result<()> {
  cur.expect(TokKind::LParen, "expected '(' after WITH")?;
  let mut depth = 1u32;
  while depth > 0 {
    let Some(tok) = cur.advance() else {
      return Err(cur.err("unterminated '(' in WITH options"));
    };
    match tok.kind {
      TokKind::LParen => depth += 1,
      TokKind::RParen => depth -= 1,
      _ => {}
    }
  }
  Ok(())
}
