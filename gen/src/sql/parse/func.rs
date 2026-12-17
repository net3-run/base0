use crate::{
  Result,
  span::Span,
  sql::{
    ast::{FnDecl, FnDirective, FnParam, FnRet, Volatility},
    lex::{Kw, TokKind, tokenize},
    parse::{Cursor, expr, stmt},
  },
};

/// Minimal PG function signature metadata needed to emit `SELECT [ * FROM ] fn($1, ...);`.
#[derive(Debug, Clone)]
pub(crate) struct FnSig {
  pub name: String,
  pub n_param: usize,
  pub is_set: bool,
}

impl FnSig {
  #[inline]
  pub(crate) fn from_decl(decl: &FnDecl) -> Self {
    Self {
      name: decl.name.clone(),
      n_param: decl.param_li.len(),
      is_set: matches!(decl.ret, FnRet::Table(_) | FnRet::SetOf(_)),
    }
  }
}

pub(crate) fn parse_fn(cur: &mut Cursor<'_>, span: Span, directive: FnDirective) -> Result<FnDecl> {
  let (name, param_li, ret) = parse_sig(cur)?;

  let mut volatility = Volatility::Volatile;
  let mut strict = false;
  let mut lang_sql = false;
  let mut body_raw: Option<(String, Span)> = None;

  while !cur.is_eof() && !cur.at(&TokKind::Semi) {
    if cur.eat_kw(Kw::Language) {
      cur.expect_kw(Kw::Sql, "only LANGUAGE sql functions are supported")?;
      lang_sql = true;
    } else if cur.eat_kw(Kw::Stable) {
      volatility = Volatility::Stable;
    } else if cur.eat_kw(Kw::Immutable) {
      volatility = Volatility::Immutable;
    } else if cur.eat_kw(Kw::Volatile) {
      volatility = Volatility::Volatile;
    } else if cur.eat_kw(Kw::Strict) {
      strict = true;
    } else if cur.eat_kw(Kw::Returns) {
      cur.expect_kw(Kw::Null, "expected NULL after RETURNS")?;
      cur.expect_kw(Kw::On, "expected ON after RETURNS NULL")?;
      cur.expect_kw(Kw::Null, "expected NULL after RETURNS NULL ON")?;
      cur.expect_kw(Kw::Input, "expected INPUT after RETURNS NULL ON NULL")?;
      strict = true;
    } else if cur.eat_kw(Kw::Called) {
      cur.expect_kw(Kw::On, "expected ON after CALLED")?;
      cur.expect_kw(Kw::Null, "expected NULL after CALLED ON")?;
      cur.expect_kw(Kw::Input, "expected INPUT after CALLED ON NULL")?;
      strict = false;
    } else if cur.eat_kw(Kw::As) {
      match cur.peek().map(|t| &t.kind) {
        Some(TokKind::DollarBody { text, span }) => {
          body_raw = Some((text.clone(), *span));
          cur.advance();
        }
        Some(TokKind::Str(text)) => {
          let sp = cur.span();
          body_raw = Some((text.clone(), sp));
          cur.advance();
        }
        _ => return Err(cur.err("expected $$...$$ or string body after AS")),
      }
    } else {
      return Err(cur.err("unexpected clause in CREATE FUNCTION"));
    }
  }
  let _ = cur.eat(TokKind::Semi);

  if !lang_sql {
    return Err(cur.err("CREATE FUNCTION must declare LANGUAGE sql"));
  }
  let Some((body_src, body_span)) = body_raw else {
    return Err(cur.err("CREATE FUNCTION missing AS $$...$$ body"));
  };

  let body_tok_li = tokenize(cur.file, &body_src, body_span.line, body_span.col)?;
  let mut body_cur = Cursor::new(cur.file, &body_tok_li);
  while skip_leading_pg_lock(&mut body_cur) {}
  let body = stmt::parse_stmt(&mut body_cur)?;
  let _ = body_cur.eat(TokKind::Semi);
  if !body_cur.is_eof() {
    return Err(body_cur.err("function body must contain a single SQL statement"));
  }

  Ok(FnDecl {
    trigger: None,
    name,
    param_li,
    ret,
    volatility,
    strict,
    directive,
    body: Box::new(body),
    file: cur.file.to_owned(),
    span,
  })
}

fn parse_fn_param_li(cur: &mut Cursor<'_>, name_msg: &str) -> Result<Vec<FnParam>> {
  cur.comma_li(|c| {
    let name = c.ident(name_msg)?;
    let ty = expr::parse_type(c)?;
    Ok(FnParam { name, ty })
  })
}

fn parse_sig(cur: &mut Cursor<'_>) -> Result<(String, Vec<FnParam>, FnRet)> {
  cur.expect_kw(Kw::Function, "expected FUNCTION")?;
  let name = cur.table_name("expected function name")?;

  cur.expect(TokKind::LParen, "expected '(' for function parameters")?;
  let param_li = if cur.at(&TokKind::RParen) {
    Vec::new()
  } else {
    parse_fn_param_li(cur, "expected parameter name")?
  };
  cur.expect(TokKind::RParen, "expected ')' after function parameters")?;

  cur.expect_kw(Kw::Returns, "expected RETURNS clause")?;
  let ret = parse_ret(cur)?;
  Ok((name, param_li, ret))
}

fn parse_ret(cur: &mut Cursor<'_>) -> Result<FnRet> {
  if cur.eat_kw(Kw::Void) {
    return Ok(FnRet::Void);
  }
  if cur.eat_kw(Kw::Setof) {
    return Ok(FnRet::SetOf(expr::parse_type(cur)?));
  }
  if cur.eat_kw(Kw::Table) {
    cur.expect(TokKind::LParen, "expected '(' after RETURNS TABLE")?;
    let col_li = parse_fn_param_li(cur, "expected return column name")?;
    cur.expect(TokKind::RParen, "expected ')' after RETURNS TABLE")?;
    return Ok(FnRet::Table(col_li));
  }
  Ok(FnRet::Scalar(expr::parse_type(cur)?))
}

fn skip_leading_pg_lock(cur: &mut Cursor<'_>) -> bool {
  let saved = cur.save();
  if !cur.eat_kw(Kw::Select) {
    cur.restore(saved);
    return false;
  }
  if let Some(TokKind::Ident(ns)) = cur.peek().map(|t| &t.kind)
    && ns == "pg_catalog"
  {
    cur.advance();
    if !cur.eat(TokKind::Dot) {
      cur.restore(saved);
      return false;
    }
  }
  let is_lock = matches!(
    cur.peek().map(|t| &t.kind),
    Some(TokKind::Ident(name)) if name == "pg_advisory_xact_lock"
  );
  if !is_lock {
    cur.restore(saved);
    return false;
  }
  cur.advance();
  if !cur.eat(TokKind::LParen) {
    cur.restore(saved);
    return false;
  }
  let mut depth = 1usize;
  while let Some(tok) = cur.advance() {
    match tok.kind {
      TokKind::LParen => depth += 1,
      TokKind::RParen => {
        depth -= 1;
        if depth == 0 {
          break;
        }
      }
      _ => {}
    }
  }
  if depth == 0 && cur.eat(TokKind::Semi) {
    return true;
  }
  cur.restore(saved);
  false
}
