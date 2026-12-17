pub(crate) mod ddl;
pub(crate) mod expr;
pub(crate) mod func;
pub(crate) mod stmt;

use crate::{
  Error, Result,
  span::Span,
  sql::{
    ast::{FnDecl, FnDirective, IndexDecl, SeqDecl, TableDecl, Unit},
    lex::{DirectiveItem, Kw, TokKind, Token, tokenize},
  },
};

/// Parsed collection of DDL items and PostgreSQL functions from one or more SQL files.
#[derive(Debug, Default, Clone)]
pub struct ParsedBundle {
  pub table_li: Vec<TableDecl>,
  pub seq_li: Vec<SeqDecl>,
  pub index_li: Vec<IndexDecl>,
  pub fn_li: Vec<FnDecl>,
}

impl ParsedBundle {
  /// Lex and parse a single SQL source string, appending discovered declarations.
  pub fn add_str(&mut self, file: &str, src: &str) -> Result<()> {
    let tok_li = tokenize(file, src, 1, 1)?;
    let mut cur = Cursor::new(file, &tok_li);
    while !cur.is_eof() {
      if cur.eat(TokKind::Semi) {
        continue;
      }
      let unit = parse_unit(&mut cur)?;
      match unit {
        Unit::Table(t) => self.table_li.push(t),
        Unit::Sequence(s) => self.seq_li.push(s),
        Unit::Index(i) => self.index_li.push(i),
        Unit::Fn(f) => self.fn_li.push(f),
        Unit::Skip => {}
      }
    }
    Ok(())
  }
}

/// Module functions cannot carry PostgreSQL-only top-level statements.
pub(crate) fn single_fn(file: &str, src: &str) -> Result<FnDecl> {
  let tok_li = tokenize(file, src, 1, 1)?;
  let mut cur = Cursor::new(file, &tok_li);
  let Unit::Fn(decl) = parse_unit(&mut cur)? else {
    return Err(cur.err("expected exactly one CREATE FUNCTION"));
  };
  while cur.eat(TokKind::Semi) {}
  if !cur.is_eof() {
    return Err(cur.err("unexpected statement after CREATE FUNCTION"));
  }
  Ok(decl)
}

fn parse_unit(cur: &mut Cursor<'_>) -> Result<Unit> {
  let directive = parse_leading_directives(cur)?;
  if cur.at_kw(Kw::Create) {
    return ddl::parse_create(cur, directive);
  }
  if directive != FnDirective::default() {
    return Err(cur.err("compiler directives may only precede CREATE FUNCTION"));
  }
  if cur.at_kw(Kw::Alter) || cur.at_kw(Kw::Do) || cur.at_kw(Kw::Grant) || cur.at_kw(Kw::Revoke) {
    skip_until_semi(cur);
    return Ok(Unit::Skip);
  }
  Err(cur.err("expected CREATE statement or DDL command"))
}

fn parse_leading_directives(cur: &mut Cursor<'_>) -> Result<FnDirective> {
  let mut dir = FnDirective::default();
  while let Some(TokKind::Directive(item)) = cur.peek().map(|t| &t.kind) {
    let item = *item;
    cur.advance();
    match item {
      DirectiveItem::Bounded => {
        if dir.bounded {
          return Err(cur.err("duplicate @bounded directive"));
        }
        dir.bounded = true;
      }
      DirectiveItem::Stream => {
        if dir.stream {
          return Err(cur.err("duplicate @stream directive"));
        }
        dir.stream = true;
      }
      DirectiveItem::MaxLimit(v) => {
        if dir.max_limit.is_some() {
          return Err(cur.err("duplicate @max_limit directive"));
        }
        dir.max_limit = Some(v);
      }
    }
  }
  if dir.bounded && dir.stream {
    return Err(cur.err("@bounded and @stream cannot both be specified"));
  }
  Ok(dir)
}

pub(crate) fn skip_until_semi(cur: &mut Cursor<'_>) {
  while !cur.is_eof() {
    if cur.eat(TokKind::Semi) {
      break;
    }
    cur.advance();
  }
}

/// Token slice cursor providing recursive-descent parser primitives with exact `(line, col)` errors.
pub(crate) struct Cursor<'a> {
  pub(crate) file: &'a str,
  tok_li: &'a [Token],
  pos: usize,
}

impl<'a> Cursor<'a> {
  pub(crate) fn new(file: &'a str, tok_li: &'a [Token]) -> Self {
    Self {
      file,
      tok_li,
      pos: 0,
    }
  }

  #[inline]
  pub(crate) const fn save(&self) -> usize {
    self.pos
  }

  #[inline]
  pub(crate) fn restore(&mut self, pos: usize) {
    self.pos = pos;
  }

  #[inline]
  pub(crate) fn is_eof(&self) -> bool {
    self.pos >= self.tok_li.len()
  }

  #[inline]
  pub(crate) fn peek(&self) -> Option<&'a Token> {
    self.tok_li.get(self.pos)
  }

  #[inline]
  pub(crate) fn span(&self) -> Span {
    self
      .peek()
      .map(|t| t.span)
      .or_else(|| self.tok_li.last().map(|t| t.span))
      .unwrap_or(Span { line: 1, col: 1 })
  }

  #[inline]
  pub(crate) fn advance(&mut self) -> Option<&'a Token> {
    let tok = self.tok_li.get(self.pos)?;
    self.pos += 1;
    Some(tok)
  }

  #[inline]
  pub(crate) fn at(&self, kind: &TokKind) -> bool {
    self.peek().is_some_and(|t| &t.kind == kind)
  }

  #[inline]
  pub(crate) fn at_kw(&self, kw: Kw) -> bool {
    matches!(self.peek().map(|t| &t.kind), Some(TokKind::Kw(k)) if *k == kw)
  }

  #[inline]
  pub(crate) fn peek_kw(&self, offset: usize, kw: Kw) -> bool {
    matches!(
      self.tok_li.get(self.pos + offset).map(|t| &t.kind),
      Some(TokKind::Kw(k)) if *k == kw
    )
  }

  #[inline]
  pub(crate) fn eat(&mut self, kind: TokKind) -> bool {
    if self.at(&kind) {
      self.pos += 1;
      true
    } else {
      false
    }
  }

  #[inline]
  pub(crate) fn eat_kw(&mut self, kw: Kw) -> bool {
    if self.at_kw(kw) {
      self.pos += 1;
      true
    } else {
      false
    }
  }

  pub(crate) fn expect(&mut self, kind: TokKind, msg: &str) -> Result<()> {
    if self.eat(kind) {
      Ok(())
    } else {
      Err(self.err(msg))
    }
  }

  pub(crate) fn expect_kw(&mut self, kw: Kw, msg: &str) -> Result<()> {
    if self.eat_kw(kw) {
      Ok(())
    } else {
      Err(self.err(msg))
    }
  }

  pub(crate) fn ident(&mut self, msg: &str) -> Result<String> {
    match self.peek().map(|t| &t.kind) {
      Some(TokKind::Ident(s)) => {
        let out = s.clone();
        self.pos += 1;
        Ok(out)
      }
      Some(TokKind::Kw(kw)) => {
        if let Some(out) = kw_as_ident(*kw) {
          self.pos += 1;
          Ok(out.to_owned())
        } else {
          Err(self.err(msg))
        }
      }
      _ => Err(self.err(msg)),
    }
  }

  /// Parse `<ident>` or `public.<ident>`, rejecting non-`public` schemas.
  pub(crate) fn table_name(&mut self, msg: &str) -> Result<String> {
    let first = self.ident(msg)?;
    if self.eat(TokKind::Dot) {
      if !first.eq_ignore_ascii_case("public") {
        return Err(self.err(format!("only `public` schema is supported, got `{first}`")));
      }
      self.ident(msg)
    } else {
      Ok(first)
    }
  }

  pub(crate) fn err(&self, msg: impl Into<String>) -> Error {
    let sp = self.span();
    Error::Parse {
      file: self.file.to_owned(),
      line: sp.line,
      col: sp.col,
      msg: msg.into(),
    }
  }

  /// Parse one or more comma-separated items.
  pub(crate) fn comma_li<T>(
    &mut self,
    mut parse_one: impl FnMut(&mut Self) -> Result<T>,
  ) -> Result<Vec<T>> {
    let mut li = Vec::new();
    loop {
      li.push(parse_one(self)?);
      if !self.eat(TokKind::Comma) {
        break;
      }
    }
    Ok(li)
  }

  /// Parse one or more comma-separated identifiers closed by `)`.
  pub(crate) fn ident_li(&mut self, msg: &str, close_msg: &str) -> Result<Vec<String>> {
    let li = self.comma_li(|c| c.ident(msg))?;
    self.expect(TokKind::RParen, close_msg)?;
    Ok(li)
  }
}

/// Keywords that also legitimately appear as column or parameter names in our schema (`key`, `sql`, etc.).
fn kw_as_ident(kw: Kw) -> Option<&'static str> {
  match kw {
    Kw::Key => Some("key"),
    Kw::Sql => Some("sql"),
    Kw::Default => Some("default"),
    Kw::Desc => Some("desc"),
    Kw::Asc => Some("asc"),
    Kw::Order => Some("order"),
    Kw::Input => Some("input"),
    Kw::First => Some("first"),
    Kw::Last => Some("last"),
    Kw::Offset => Some("offset"),
    _ => None,
  }
}
