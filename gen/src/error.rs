use std::{io, result};

use thiserror::Error;

use crate::span::Span;

/// Error returned by the SQL parser, KV planner/compiler, or PG/KV code generator.
#[derive(Error, Debug)]
pub enum Error {
  /// I/O error while reading SQL sources or writing generated artifacts.
  #[error(transparent)]
  Io(#[from] io::Error),

  /// Lexical error reported at an exact source location.
  #[error("{file}:{line}:{col}: lex error: {msg}")]
  Lex {
    file: String,
    line: u32,
    col: u32,
    msg: String,
  },

  /// Syntax error reported at an exact source location.
  #[error("{file}:{line}:{col}: parse error: {msg}")]
  Parse {
    file: String,
    line: u32,
    col: u32,
    msg: String,
  },

  /// Schema binding or index coverage rejection at an exact source location.
  #[error("{file}:{line}:{col}: plan error: {msg}")]
  Plan {
    file: String,
    line: u32,
    col: u32,
    msg: String,
  },

  /// Repository SQL layout, naming, or migration ordering invariant failure.
  #[error("{0}")]
  Check(String),
}

/// Crate result alias.
pub type Result<T> = result::Result<T, Error>;

impl Error {
  /// Construct a `Plan` error at `span`.
  #[inline]
  pub(crate) fn plan(file: &str, span: Span, msg: impl Into<String>) -> Self {
    Self::Plan {
      file: file.to_owned(),
      line: span.line,
      col: span.col,
      msg: msg.into(),
    }
  }
}
