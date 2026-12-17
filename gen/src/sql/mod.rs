pub(crate) mod ast;
pub(crate) mod lex;
pub(crate) mod parse;

use crate::{Error, Result};

/// Verify `<domain>/<op>.sql` matches function name `<domain>_<op>` with zero allocation on match.
pub(crate) fn check_fn_path(rel_path: &str, fn_name: &str) -> Result<()> {
  let stem = rel_path.strip_suffix(".sql").unwrap_or(rel_path);
  let matched = stem.len() == fn_name.len()
    && stem
      .bytes()
      .zip(fn_name.bytes())
      .all(|(a, b)| (if a == b'/' { b'_' } else { a }) == b);
  if !matched {
    let expected = stem.replace('/', "_");
    return Err(Error::Check(format!(
      "function name mismatch in {rel_path}: expected {expected}, got {fn_name}"
    )));
  }
  Ok(())
}
