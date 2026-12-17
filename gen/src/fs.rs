use std::{
  env, fs,
  path::{Component, Path, PathBuf},
};

use crate::{Error, Result};

pub(crate) fn abs_clean(path: &Path) -> PathBuf {
  let joined = if path.is_absolute() {
    path.to_path_buf()
  } else if let Ok(cwd) = env::current_dir() {
    cwd.join(path)
  } else {
    path.to_path_buf()
  };
  let mut out = PathBuf::new();
  for comp in joined.components() {
    match comp {
      Component::CurDir => {}
      Component::ParentDir => {
        if !matches!(
          out.components().next_back(),
          Some(Component::RootDir | Component::Prefix(_)) | None
        ) {
          out.pop();
        }
      }
      other => out.push(other),
    }
  }
  out
}

pub(crate) const EXT_SQL: &str = ".sql";

#[inline]
pub(crate) fn is_sql_name(name: &str) -> bool {
  name.ends_with(EXT_SQL)
}

/// Collect direct `.sql` filenames inside `dir` in deterministic lexicographic order.
pub(crate) fn list_sql(dir: &Path) -> Result<Vec<String>> {
  if !dir.is_dir() {
    return Ok(Vec::new());
  }
  let mut out_li = Vec::new();
  for entry in fs::read_dir(dir)? {
    let entry = entry?;
    if entry.file_type()?.is_file()
      && let Some(name) = entry.file_name().to_str()
      && is_sql_name(name)
    {
      out_li.push(name.to_owned());
    }
  }
  out_li.sort();
  Ok(out_li)
}

/// Recursively collect relative `.sql` paths (`/`-separated) under `dir` in sorted order.
pub(crate) fn walk_sql(dir: &Path) -> Result<Vec<String>> {
  if !dir.exists() {
    return Ok(Vec::new());
  }
  if dir.is_file() {
    let Some(name) = dir.file_name().and_then(|s| s.to_str()) else {
      return Ok(Vec::new());
    };
    return Ok(if is_sql_name(name) {
      vec![name.to_owned()]
    } else {
      Vec::new()
    });
  }
  let mut out_li = Vec::new();
  walk_dir(dir, "", &mut out_li)?;
  Ok(out_li)
}

fn walk_dir(dir: &Path, prefix: &str, out_li: &mut Vec<String>) -> Result<()> {
  let mut entry_li = Vec::new();
  for entry in fs::read_dir(dir)? {
    let entry = entry?;
    if entry.file_name().as_encoded_bytes().starts_with(b".") {
      continue;
    }
    let ft = entry.file_type()?;
    if ft.is_symlink() {
      return Err(Error::Check(format!(
        "symlink not allowed in module: {}",
        entry.path().display()
      )));
    }
    if let Some(name) = entry.file_name().to_str() {
      entry_li.push((name.to_owned(), ft.is_dir(), ft.is_file()));
    }
  }
  entry_li.sort_by(|a, b| a.0.cmp(&b.0));

  for (name, is_dir, is_file) in entry_li {
    let rel = if prefix.is_empty() {
      name.clone()
    } else {
      let mut s = String::with_capacity(prefix.len() + 1 + name.len());
      s.push_str(prefix);
      s.push('/');
      s.push_str(&name);
      s
    };
    if is_dir {
      walk_dir(&dir.join(&name), &rel, out_li)?;
    } else if is_file && is_sql_name(&name) {
      out_li.push(rel);
    }
  }
  Ok(())
}

/// Format a `.sql` relative path into an uppercase Rust constant identifier (e.g. `site/host_bind.sql` -> `SITE_HOST_BIND`).
pub(crate) fn const_name(rel: &str) -> String {
  let stem = rel.strip_suffix(EXT_SQL).unwrap_or(rel);
  let mut out = String::with_capacity(stem.len());
  let mut prev_sep = false;
  for b in stem.bytes() {
    if b.is_ascii_alphanumeric() {
      out.push(b.to_ascii_uppercase() as char);
      prev_sep = false;
    } else if !prev_sep {
      out.push('_');
      prev_sep = true;
    }
  }
  out
}

/// Zero-copy directory group prefix before the last `/` in a relative path.
#[inline]
pub(crate) fn group_of(rel: &str) -> &str {
  match rel.rfind('/') {
    Some(idx) => &rel[..idx],
    None => "",
  }
}

/// Write `next` to `path` only when content changed, preserving Cargo incremental mtimes.
pub fn write_if_changed(path: &Path, next: &str) -> Result<bool> {
  if let Ok(prev) = fs::read_to_string(path)
    && prev == next
  {
    return Ok(false);
  }
  if let Some(parent) = path.parent()
    && !parent.as_os_str().is_empty()
  {
    fs::create_dir_all(parent)?;
  }
  fs::write(path, next)?;
  Ok(true)
}
