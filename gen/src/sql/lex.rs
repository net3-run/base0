use crate::{Error, Result, span::Span};

/// SQL keywords recognized case-insensitively by the DFA lexer.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Kw {
  Alter,
  And,
  As,
  Asc,
  Bigint,
  Bool,
  Boolean,
  Brin,
  Btree,
  By,
  Called,
  Conflict,
  Create,
  Default,
  Delete,
  Desc,
  Distinct,
  Do,
  Exists,
  Extension,
  Extract,
  False,
  First,
  Floor,
  From,
  Function,
  Grant,
  Greatest,
  Group,
  If,
  Immutable,
  In,
  Include,
  Index,
  Input,
  Insert,
  Into,
  Is,
  Join,
  Key,
  Language,
  Last,
  Limit,
  Max,
  Not,
  Nothing,
  Null,
  Nulls,
  Offset,
  On,
  Operator,
  Or,
  Order,
  Primary,
  Replace,
  Returning,
  Returns,
  Revoke,
  Select,
  Sequence,
  Set,
  Setof,
  Sql,
  Stable,
  Strict,
  Table,
  True,
  Unique,
  Update,
  Using,
  Values,
  Void,
  Volatile,
  Where,
  With,
}

impl Kw {
  fn from_slice(raw: &str) -> Option<Self> {
    let byte_li = raw.as_bytes();
    if byte_li.is_empty() || byte_li.len() > 16 {
      return None;
    }
    let mut buf = [0_u8; 16];
    for (idx, &b) in byte_li.iter().enumerate() {
      buf[idx] = b.to_ascii_lowercase();
    }
    match &buf[..byte_li.len()] {
      b"alter" => Some(Self::Alter),
      b"and" => Some(Self::And),
      b"as" => Some(Self::As),
      b"asc" => Some(Self::Asc),
      b"bigint" | b"int8" => Some(Self::Bigint),
      b"bool" => Some(Self::Bool),
      b"boolean" => Some(Self::Boolean),
      b"brin" => Some(Self::Brin),
      b"btree" => Some(Self::Btree),
      b"by" => Some(Self::By),
      b"called" => Some(Self::Called),
      b"conflict" => Some(Self::Conflict),
      b"create" => Some(Self::Create),
      b"default" => Some(Self::Default),
      b"delete" => Some(Self::Delete),
      b"desc" => Some(Self::Desc),
      b"distinct" => Some(Self::Distinct),
      b"do" => Some(Self::Do),
      b"exists" => Some(Self::Exists),
      b"extension" => Some(Self::Extension),
      b"extract" => Some(Self::Extract),
      b"false" => Some(Self::False),
      b"first" => Some(Self::First),
      b"floor" => Some(Self::Floor),
      b"from" => Some(Self::From),
      b"function" => Some(Self::Function),
      b"grant" => Some(Self::Grant),
      b"greatest" => Some(Self::Greatest),
      b"group" => Some(Self::Group),
      b"if" => Some(Self::If),
      b"immutable" => Some(Self::Immutable),
      b"in" => Some(Self::In),
      b"include" => Some(Self::Include),
      b"index" => Some(Self::Index),
      b"input" => Some(Self::Input),
      b"insert" => Some(Self::Insert),
      b"into" => Some(Self::Into),
      b"is" => Some(Self::Is),
      b"join" => Some(Self::Join),
      b"key" => Some(Self::Key),
      b"language" => Some(Self::Language),
      b"last" => Some(Self::Last),
      b"limit" => Some(Self::Limit),
      b"max" => Some(Self::Max),
      b"not" => Some(Self::Not),
      b"nothing" => Some(Self::Nothing),
      b"null" => Some(Self::Null),
      b"nulls" => Some(Self::Nulls),
      b"offset" => Some(Self::Offset),
      b"on" => Some(Self::On),
      b"operator" => Some(Self::Operator),
      b"or" => Some(Self::Or),
      b"order" => Some(Self::Order),
      b"primary" => Some(Self::Primary),
      b"replace" => Some(Self::Replace),
      b"returning" => Some(Self::Returning),
      b"returns" => Some(Self::Returns),
      b"revoke" => Some(Self::Revoke),
      b"select" => Some(Self::Select),
      b"sequence" => Some(Self::Sequence),
      b"set" => Some(Self::Set),
      b"setof" => Some(Self::Setof),
      b"sql" => Some(Self::Sql),
      b"stable" => Some(Self::Stable),
      b"strict" => Some(Self::Strict),
      b"table" => Some(Self::Table),
      b"true" => Some(Self::True),
      b"unique" => Some(Self::Unique),
      b"update" => Some(Self::Update),
      b"using" => Some(Self::Using),
      b"values" => Some(Self::Values),
      b"void" => Some(Self::Void),
      b"volatile" => Some(Self::Volatile),
      b"where" => Some(Self::Where),
      b"with" => Some(Self::With),
      _ => None,
    }
  }
}

/// Compiler directive parsed from a `-- @...` comment line.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum DirectiveItem {
  Bounded,
  Stream,
  MaxLimit(u32),
}

/// Token emitted by the zero-regex byte DFA lexer.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum TokKind {
  Kw(Kw),
  Ident(String),
  Param(u32),
  Int(u128),
  Str(String),
  DollarBody { text: String, span: Span },
  Directive(DirectiveItem),
  Cast,
  Concat,
  LParen,
  RParen,
  Comma,
  Semi,
  Dot,
  Eq,
  Ne,
  Lt,
  Le,
  Gt,
  Ge,
  Plus,
  Minus,
  Star,
}

/// Token paired with its 1-based source location.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Token {
  pub kind: TokKind,
  pub span: Span,
}

/// Tokenize SQL source using a deterministic byte state machine starting at `(start_line, start_col)`.
pub fn tokenize(file: &str, src: &str, start_line: u32, start_col: u32) -> Result<Vec<Token>> {
  let byte_li = src.as_bytes();
  let len = byte_li.len();
  let mut idx = 0usize;
  let mut line = start_line;
  let mut col = start_col;
  let mut out_li = Vec::new();

  while idx < len {
    let b = byte_li[idx];
    if b == b' ' || b == b'\t' || b == b'\r' {
      idx += 1;
      col += 1;
      continue;
    }
    if b == b'\n' {
      idx += 1;
      line += 1;
      col = 1;
      continue;
    }

    // Single-line comment `-- ...`, extracting leading `@directive` annotations.
    if b == b'-' && idx + 1 < len && byte_li[idx + 1] == b'-' {
      let c_span = Span { line, col };
      idx += 2;
      let start = idx;
      while idx < len && byte_li[idx] != b'\n' {
        idx += 1;
      }
      if let Some(dir) = parse_line_directive(file, &src[start..idx], c_span)? {
        out_li.push(Token {
          kind: TokKind::Directive(dir),
          span: c_span,
        });
      }
      continue;
    }

    // Block comment `/* ... */`
    if b == b'/' && idx + 1 < len && byte_li[idx + 1] == b'*' {
      let c_span = Span { line, col };
      idx += 2;
      col += 2;
      let mut closed = false;
      while idx + 1 < len {
        if byte_li[idx] == b'*' && byte_li[idx + 1] == b'/' {
          idx += 2;
          col += 2;
          closed = true;
          break;
        }
        if byte_li[idx] == b'\n' {
          line += 1;
          col = 1;
          idx += 1;
        } else {
          let next_len = utf8_char_len(&byte_li[idx..]);
          col += 1;
          idx += next_len;
        }
      }
      if !closed {
        return Err(Error::Lex {
          file: file.to_owned(),
          line: c_span.line,
          col: c_span.col,
          msg: "unterminated block comment".to_owned(),
        });
      }
      continue;
    }

    let span = Span { line, col };

    // Positional parameter `$1..$N` or dollar-quoted body `$tag$ ... $tag$` / `$$ ... $$`
    if b == b'$' {
      if idx + 1 < len && byte_li[idx + 1].is_ascii_digit() {
        let mut end = idx + 1;
        while end < len && byte_li[end].is_ascii_digit() {
          end += 1;
        }
        let num: u32 = src[idx + 1..end].parse().map_err(|_| Error::Lex {
          file: file.to_owned(),
          line: span.line,
          col: span.col,
          msg: "invalid parameter index".to_owned(),
        })?;
        if num == 0 {
          return Err(Error::Lex {
            file: file.to_owned(),
            line: span.line,
            col: span.col,
            msg: "parameter index must be >= 1".to_owned(),
          });
        }
        col += (end - idx) as u32;
        idx = end;
        out_li.push(Token {
          kind: TokKind::Param(num),
          span,
        });
        continue;
      }

      if let Some(tag_end) = find_dollar_tag_end(byte_li, idx) {
        let tag = &byte_li[idx..=tag_end];
        let mut scan = tag_end + 1;
        let mut cur_line = line;
        let mut cur_col = col + (tag.len() as u32);
        let body_span = Span {
          line: cur_line,
          col: cur_col,
        };
        let body_start = scan;
        let mut found = None;

        while scan < len {
          if scan + tag.len() <= len && &byte_li[scan..scan + tag.len()] == tag {
            found = Some(scan);
            break;
          }
          if byte_li[scan] == b'\n' {
            cur_line += 1;
            cur_col = 1;
            scan += 1;
          } else {
            cur_col += 1;
            scan += utf8_char_len(&byte_li[scan..]);
          }
        }

        let Some(body_end) = found else {
          return Err(Error::Lex {
            file: file.to_owned(),
            line: span.line,
            col: span.col,
            msg: "unterminated dollar-quoted literal".to_owned(),
          });
        };

        let text = src[body_start..body_end].to_owned();
        idx = body_end + tag.len();
        line = cur_line;
        col = cur_col + (tag.len() as u32);
        out_li.push(Token {
          kind: TokKind::DollarBody {
            text,
            span: body_span,
          },
          span,
        });
        continue;
      }
    }

    // Single-quoted string literal (`''` escape) or double-quoted identifier (`""` escape)
    if b == b'\'' || b == b'"' {
      let quote = b;
      let mut text = String::new();
      idx += 1;
      col += 1;
      let mut seg_start = idx;
      let mut closed = false;
      while idx < len {
        let ch = byte_li[idx];
        if ch == quote {
          if idx + 1 < len && byte_li[idx + 1] == quote {
            text.push_str(&src[seg_start..=idx]);
            idx += 2;
            col += 2;
            seg_start = idx;
            continue;
          }
          text.push_str(&src[seg_start..idx]);
          idx += 1;
          col += 1;
          closed = true;
          break;
        }
        let next_len = utf8_char_len(&byte_li[idx..]);
        if ch == b'\n' {
          line += 1;
          col = 1;
        } else {
          col += 1;
        }
        idx += next_len;
      }
      if !closed {
        let msg = if quote == b'\'' {
          "unterminated string literal"
        } else {
          "unterminated quoted identifier"
        };
        return Err(Error::Lex {
          file: file.to_owned(),
          line: span.line,
          col: span.col,
          msg: msg.to_owned(),
        });
      }
      let kind = if quote == b'\'' {
        TokKind::Str(text)
      } else {
        TokKind::Ident(text)
      };
      out_li.push(Token { kind, span });
      continue;
    }

    // Integer literal
    if b.is_ascii_digit() {
      let mut end = idx;
      while end < len && byte_li[end].is_ascii_digit() {
        end += 1;
      }
      let val: u128 = src[idx..end].parse().map_err(|_| Error::Lex {
        file: file.to_owned(),
        line: span.line,
        col: span.col,
        msg: "integer literal overflows u128".to_owned(),
      })?;
      col += (end - idx) as u32;
      idx = end;
      out_li.push(Token {
        kind: TokKind::Int(val),
        span,
      });
      continue;
    }

    // Identifier or SQL keyword
    if b.is_ascii_alphabetic() || b == b'_' {
      let mut end = idx + 1;
      while end < len
        && (byte_li[end].is_ascii_alphanumeric() || byte_li[end] == b'_' || byte_li[end] == b'$')
      {
        end += 1;
      }
      let raw = &src[idx..end];
      let kind = match Kw::from_slice(raw) {
        Some(kw) => TokKind::Kw(kw),
        None => TokKind::Ident(raw.to_ascii_lowercase()),
      };
      col += (end - idx) as u32;
      idx = end;
      out_li.push(Token { kind, span });
      continue;
    }

    // Two-character and one-character operators & punctuation
    let two = if idx + 1 < len {
      Some((b, byte_li[idx + 1]))
    } else {
      None
    };
    let (kind, step) = match two {
      Some((b':', b':')) => (TokKind::Cast, 2),
      Some((b'|', b'|')) => (TokKind::Concat, 2),
      Some((b'<', b'=')) => (TokKind::Le, 2),
      Some((b'>', b'=')) => (TokKind::Ge, 2),
      Some((b'<', b'>')) | Some((b'!', b'=')) => (TokKind::Ne, 2),
      _ => match b {
        b'(' => (TokKind::LParen, 1),
        b')' => (TokKind::RParen, 1),
        b',' => (TokKind::Comma, 1),
        b';' => (TokKind::Semi, 1),
        b'.' => (TokKind::Dot, 1),
        b'=' => (TokKind::Eq, 1),
        b'<' => (TokKind::Lt, 1),
        b'>' => (TokKind::Gt, 1),
        b'+' => (TokKind::Plus, 1),
        b'-' => (TokKind::Minus, 1),
        b'*' => (TokKind::Star, 1),
        other => {
          return Err(Error::Lex {
            file: file.to_owned(),
            line: span.line,
            col: span.col,
            msg: format!("unexpected byte 0x{other:02x} ('{}')", other as char),
          });
        }
      },
    };
    idx += step;
    col += step as u32;
    out_li.push(Token { kind, span });
  }

  Ok(out_li)
}

fn find_dollar_tag_end(byte_li: &[u8], start: usize) -> Option<usize> {
  if start + 1 >= byte_li.len() {
    return None;
  }
  if byte_li[start + 1] == b'$' {
    return Some(start + 1);
  }
  if !(byte_li[start + 1].is_ascii_alphabetic() || byte_li[start + 1] == b'_') {
    return None;
  }
  let mut idx = start + 2;
  while idx < byte_li.len() {
    let b = byte_li[idx];
    if b == b'$' {
      return Some(idx);
    }
    if !(b.is_ascii_alphanumeric() || b == b'_') {
      return None;
    }
    idx += 1;
  }
  None
}

fn parse_line_directive(file: &str, raw: &str, span: Span) -> Result<Option<DirectiveItem>> {
  let trimmed = raw.trim();
  let Some(rest) = trimmed.strip_prefix('@') else {
    return Ok(None);
  };
  let (name, arg) = match rest.find(|c: char| c.is_ascii_whitespace() || c == '=') {
    Some(pos) => (&rest[..pos], rest[pos + 1..].trim()),
    None => (rest, ""),
  };
  let lex_err = |msg: String| Error::Lex {
    file: file.to_owned(),
    line: span.line,
    col: span.col,
    msg,
  };
  match name {
    "bounded" => {
      if !arg.is_empty() {
        return Err(lex_err(format!("unexpected argument after @{name}: {arg}")));
      }
      Ok(Some(DirectiveItem::Bounded))
    }
    "stream" => {
      if !arg.is_empty() {
        return Err(lex_err(format!("unexpected argument after @{name}: {arg}")));
      }
      Ok(Some(DirectiveItem::Stream))
    }
    "max_limit" => {
      let val: u32 = arg
        .parse()
        .ok()
        .filter(|&n| n > 0)
        .ok_or_else(|| lex_err(format!("@{name} requires a positive u32 integer")))?;
      Ok(Some(DirectiveItem::MaxLimit(val)))
    }
    _ => Err(lex_err(format!("unknown compiler directive @{name}"))),
  }
}

#[inline]
fn utf8_char_len(byte_li: &[u8]) -> usize {
  let first = byte_li[0];
  if first < 0x80 {
    1
  } else if first & 0xE0 == 0xC0 {
    2.min(byte_li.len())
  } else if first & 0xF0 == 0xE0 {
    3.min(byte_li.len())
  } else {
    4.min(byte_li.len())
  }
}
