/// Byte-accurate source position inside a SQL file.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Hash)]
pub struct Span {
  pub line: u32,
  pub col: u32,
}
