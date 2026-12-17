use std::{fs, path::Path};

use ihash::{HashSet, HashSetExt};
use itoa::Buffer;
use serde::{Deserialize, Serialize};

use crate::{
  Error, Result,
  fs::write_if_changed,
  kv::{
    BundleUsage,
    plan::{CountConst, CountPred, CountViewKind},
    schema::{Catalog, PartialPred, StorageSlot},
  },
  sql::ast::{BinOp, Expr, SqlType},
};

pub const LOCK_FORMAT_VER: u32 = 1;
const LOCK_HEADER: &str = "# DON'T EDIT , GEN BY base0_gen\n";

#[inline]
fn is_false(v: &bool) -> bool {
  !*v
}

/// Canonical column placement and type snapshot stored inside `<scope>.lock.nt`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ColLock {
  pub name: String,
  pub ty: String,
  pub not_null: bool,
  pub slot: String,
  #[serde(default, skip_serializing_if = "Option::is_none")]
  pub default_sql: Option<String>,
}

/// Canonical table layout snapshot stored inside `<scope>.lock.nt`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct TableLock {
  pub name: String,
  pub pk_col: String,
  pub pk_ty: String,
  pub fixed_bytes: usize,
  #[serde(default, skip_serializing_if = "is_false")]
  pub active_pk_zset: bool,
  #[serde(default, skip_serializing_if = "Vec::is_empty")]
  pub cols: Vec<ColLock>,
}

/// Canonical index key descriptor stored inside `<scope>.lock.nt`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct IndexColLock {
  pub name: String,
  pub asc: bool,
  pub nulls_first: bool,
}

/// Canonical secondary / unique index snapshot stored inside `<scope>.lock.nt`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct IndexLock {
  pub name: String,
  pub table: String,
  pub unique: bool,
  #[serde(default, skip_serializing_if = "Vec::is_empty")]
  pub key_cols: Vec<IndexColLock>,
  #[serde(default, skip_serializing_if = "Vec::is_empty")]
  pub include_cols: Vec<String>,
  #[serde(default, skip_serializing_if = "Vec::is_empty")]
  pub pg_include_cols: Vec<String>,
  #[serde(default, skip_serializing_if = "Vec::is_empty")]
  pub u_include_cols: Vec<String>,
  #[serde(default, skip_serializing_if = "Option::is_none")]
  pub partial: Option<String>,
  pub append_pk: bool,
  pub active_u: bool,
  pub active_z: bool,
}

/// Canonical materialized `count(...)` view snapshot stored inside `<scope>.lock.nt`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct CountViewLock {
  pub name: String,
  pub table: String,
  pub kind: String,
  #[serde(default, skip_serializing_if = "Vec::is_empty")]
  pub key_cols: Vec<String>,
  #[serde(default, skip_serializing_if = "Vec::is_empty")]
  pub preds: Vec<String>,
  pub include_null_key: bool,
  pub need_group_zset: bool,
  #[serde(default, skip_serializing_if = "Option::is_none")]
  pub reuse_index: Option<String>,
}

/// Canonical module DDL snapshot stored inside `<scope>.lock.nt`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ModuleLock {
  pub name: String,
  pub ddl_hash: String,
}

/// Deterministic NestedText schema & physical layout snapshot (`sql/lock/<scope>.lock.nt`).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct SchemaLock {
  pub format: u32,
  pub scope: String,
  pub version: u32,
  pub layout_hash: String,
  #[serde(default, skip_serializing_if = "Vec::is_empty")]
  pub modules: Vec<ModuleLock>,
  #[serde(default, skip_serializing_if = "Vec::is_empty")]
  pub tables: Vec<TableLock>,
  #[serde(default, skip_serializing_if = "Vec::is_empty")]
  pub shared_pk_zsets: Vec<String>,
  #[serde(default, skip_serializing_if = "Vec::is_empty")]
  pub indexes: Vec<IndexLock>,
  #[serde(default, skip_serializing_if = "Vec::is_empty")]
  pub count_views: Vec<CountViewLock>,
}

/// Build a [`SchemaLock`] restricted to tables and views owned by `scope`.
pub(crate) fn build_lock_filtered(
  scope: &str,
  version: u32,
  catalog: &Catalog,
  usage: &BundleUsage,
  exclude_tables: &HashSet<&str>,
  exclude_view_names: &HashSet<&str>,
  exclude_usage: Option<&BundleUsage>,
) -> SchemaLock {
  let mut tables = Vec::with_capacity(catalog.table_map.len());
  let mut shared_pk_zsets = Vec::new();
  let mut indexes = Vec::new();

  for tbl in catalog.table_map.values() {
    let tbl_usage = usage.table_usage(&tbl.name);
    if exclude_tables.contains(tbl.name.as_str()) {
      if let Some(eu) = exclude_usage {
        let eu_tbl = eu.table_usage(&tbl.name);
        if tbl_usage.pk_scan && !eu_tbl.pk_scan {
          shared_pk_zsets.push(tbl.name.clone());
        }
        for (pos, idx) in tbl.index_li.iter().enumerate() {
          let active_u = idx.unique && tbl_usage.any() && !eu_tbl.any();
          let active_z = tbl_usage.needs_zset(pos) && !eu_tbl.needs_zset(pos);
          if active_u || active_z {
            indexes.push(IndexLock {
              name: idx.name.clone(),
              table: tbl.name.clone(),
              unique: idx.unique,
              key_cols: idx
                .key_li
                .iter()
                .map(|k| IndexColLock {
                  name: k.name.clone(),
                  asc: k.asc,
                  nulls_first: k.nulls_first,
                })
                .collect(),
              include_cols: idx.include_li.clone(),
              pg_include_cols: idx.ddl_include_li.clone(),
              u_include_cols: idx.u_include_li.clone(),
              partial: idx.partial.as_ref().map(format_partial),
              append_pk: idx.append_pk,
              active_u,
              active_z,
            });
          }
        }
      }
      continue;
    }
    let pk_ty = tbl
      .col(&tbl.pk_col)
      .map_or("u64", |c| canonical_type_name(c.ty))
      .to_owned();
    let cols = tbl
      .col_li
      .iter()
      .map(|col| ColLock {
        name: col.name.clone(),
        ty: canonical_type_name(col.ty).to_owned(),
        not_null: col.not_null,
        slot: format_slot(col.slot),
        default_sql: col.default.as_ref().map(render_default_expr),
      })
      .collect();
    tables.push(TableLock {
      name: tbl.name.clone(),
      pk_col: tbl.pk_col.clone(),
      pk_ty,
      fixed_bytes: tbl.fixed_len,
      active_pk_zset: tbl_usage.pk_scan,
      cols,
    });

    for (pos, idx) in tbl.index_li.iter().enumerate() {
      indexes.push(IndexLock {
        name: idx.name.clone(),
        table: tbl.name.clone(),
        unique: idx.unique,
        key_cols: idx
          .key_li
          .iter()
          .map(|k| IndexColLock {
            name: k.name.clone(),
            asc: k.asc,
            nulls_first: k.nulls_first,
          })
          .collect(),
        include_cols: idx.include_li.clone(),
        pg_include_cols: idx.ddl_include_li.clone(),
        u_include_cols: idx.u_include_li.clone(),
        partial: idx.partial.as_ref().map(format_partial),
        append_pk: idx.append_pk,
        active_u: idx.unique && tbl_usage.any(),
        active_z: tbl_usage.needs_zset(pos),
      });
    }
  }
  shared_pk_zsets.sort();
  indexes.sort_by(|a, b| a.table.cmp(&b.table).then_with(|| a.name.cmp(&b.name)));

  let mut count_views: Vec<CountViewLock> = catalog
    .count_view_li
    .iter()
    .filter(|v| !exclude_view_names.contains(v.name.as_str()))
    .map(|v| {
      let reuse_index = v.reuse_index_idx.and_then(|pos| {
        catalog
          .table(&v.table)
          .and_then(|t| t.index_li.get(pos))
          .map(|i| i.name.clone())
      });
      CountViewLock {
        name: v.name.clone(),
        table: v.table.clone(),
        kind: format_view_kind(&v.kind),
        key_cols: v.key_col_li.clone(),
        preds: v.pred_li.iter().map(format_count_pred).collect(),
        include_null_key: v.include_null_key,
        need_group_zset: v.need_group_zset,
        reuse_index,
      }
    })
    .collect();
  count_views.sort_by(|a, b| a.table.cmp(&b.table).then_with(|| a.name.cmp(&b.name)));

  let layout_hash = compute_layout_hash(&tables, &shared_pk_zsets, &indexes, &count_views);
  SchemaLock {
    format: LOCK_FORMAT_VER,
    scope: scope.to_owned(),
    version,
    layout_hash,
    modules: Vec::new(),
    tables,
    shared_pk_zsets,
    indexes,
    count_views,
  }
}

/// Build a [`SchemaLock`] and deterministic `layout_hash` from a compiled KV catalog + pruned usage.
pub(crate) fn build_lock(
  scope: &str,
  version: u32,
  catalog: &Catalog,
  usage: &BundleUsage,
) -> SchemaLock {
  let empty = HashSet::new();
  build_lock_filtered(scope, version, catalog, usage, &empty, &empty, None)
}

/// Read an existing `<scope>.lock.nt` file, returning `None` when absent.
pub fn load_lock(path: &Path) -> Result<Option<SchemaLock>> {
  if !path.is_file() {
    return Ok(None);
  }
  let raw = fs::read_to_string(path)?;
  let lock = serde_nt::from_str::<SchemaLock>(&raw)
    .map_err(|err| Error::Check(format!("invalid lockfile {}: {err}", path.display())))?;
  if lock.format != LOCK_FORMAT_VER {
    return Err(Error::Check(format!(
      "unsupported lockfile format {} in {} (expected {LOCK_FORMAT_VER})",
      lock.format,
      path.display()
    )));
  }
  Ok(Some(lock))
}

/// Write a [`SchemaLock`] as NestedText if changed.
pub fn save_lock(path: &Path, lock: &SchemaLock) -> Result<bool> {
  let body = serde_nt::to_string(lock).map_err(|err| {
    Error::Check(format!(
      "failed to serialize lock {}: {err}",
      path.display()
    ))
  })?;
  let mut out = String::with_capacity(LOCK_HEADER.len() + body.len());
  out.push_str(LOCK_HEADER);
  out.push_str(&body);
  write_if_changed(path, &out)
}

/// Compute a 64-bit FNV-1a hex digest over raw bytes.
pub(crate) fn fnv1a_hex(data: &[u8]) -> String {
  let mut h = 0xcbf2_9ce4_8422_2325_u64;
  for &b in data {
    h ^= u64::from(b);
    h = h.wrapping_mul(0x0100_0000_01b3);
  }
  format!("{h:016x}")
}

/// Compute a 64-bit FNV-1a hex digest over physical tables, shared PK scans, indexes, and materialized count views.
pub fn compute_layout_hash(
  tables: &[TableLock],
  shared_pk_zsets: &[String],
  indexes: &[IndexLock],
  count_views: &[CountViewLock],
) -> String {
  struct Hasher(u64);
  impl Hasher {
    fn bytes(&mut self, data: &[u8]) {
      for &b in data {
        self.0 ^= u64::from(b);
        self.0 = self.0.wrapping_mul(0x0100_0000_01b3);
      }
      self.0 ^= 0xff;
      self.0 = self.0.wrapping_mul(0x0100_0000_01b3);
    }

    fn str(&mut self, s: &str) {
      self.usize(s.len());
      self.bytes(s.as_bytes());
    }

    fn opt_str(&mut self, s: Option<&str>) {
      match s {
        Some(v) => {
          self.bytes(&[1]);
          self.str(v);
        }
        None => self.bytes(&[0]),
      }
    }

    fn usize(&mut self, n: usize) {
      self.bytes(&(n as u64).to_le_bytes());
    }

    fn bool(&mut self, b: bool) {
      self.bytes(&[u8::from(b)]);
    }
  }

  let mut h = Hasher(0xcbf2_9ce4_8422_2325);
  h.usize(tables.len());
  for t in tables {
    h.str(&t.name);
    h.str(&t.pk_col);
    h.str(&t.pk_ty);
    h.usize(t.fixed_bytes);
    h.bool(t.active_pk_zset);
    h.usize(t.cols.len());
    for c in &t.cols {
      h.str(&c.name);
      h.str(&c.ty);
      h.bool(c.not_null);
      h.str(&c.slot);
      h.opt_str(c.default_sql.as_deref());
    }
  }
  h.usize(shared_pk_zsets.len());
  for tbl in shared_pk_zsets {
    h.str(tbl);
  }
  h.usize(indexes.len());
  for idx in indexes {
    h.str(&idx.name);
    h.str(&idx.table);
    h.bool(idx.unique);
    h.usize(idx.key_cols.len());
    for k in &idx.key_cols {
      h.str(&k.name);
      h.bool(k.asc);
      h.bool(k.nulls_first);
    }
    h.usize(idx.include_cols.len());
    for inc in &idx.include_cols {
      h.str(inc);
    }
    h.usize(idx.pg_include_cols.len());
    for inc in &idx.pg_include_cols {
      h.str(inc);
    }
    h.usize(idx.u_include_cols.len());
    for inc in &idx.u_include_cols {
      h.str(inc);
    }
    h.opt_str(idx.partial.as_deref());
    h.bool(idx.append_pk);
    h.bool(idx.active_u);
    h.bool(idx.active_z);
  }
  h.usize(count_views.len());
  for cv in count_views {
    h.str(&cv.name);
    h.str(&cv.table);
    h.str(&cv.kind);
    h.usize(cv.key_cols.len());
    for k in &cv.key_cols {
      h.str(k);
    }
    h.usize(cv.preds.len());
    for p in &cv.preds {
      h.str(p);
    }
    h.bool(cv.include_null_key);
    h.bool(cv.need_group_zset);
    h.opt_str(cv.reuse_index.as_deref());
  }
  format!("{:016x}", h.0)
}

#[inline]
pub(crate) fn count_view_slug(is_table_total: bool, name: &str) -> String {
  if is_table_total && name.len() > 36 {
    let mut h: u64 = 0xcbf2_9ce4_8422_2325;
    for b in name.as_bytes() {
      h ^= u64::from(*b);
      h = h.wrapping_mul(0x0100_0000_01b3);
    }
    let short = &name[..24];
    format!("{short}_{:010x}", h & 0x00ff_ffff_ffff)
  } else {
    name.to_owned()
  }
}

#[inline]
pub(crate) const fn canonical_type_name(ty: SqlType) -> &'static str {
  match ty {
    SqlType::U8 => "u8",
    SqlType::U32 => "u32",
    SqlType::U64 => "u64",
    SqlType::U128 => "u128",
    SqlType::I64 => "BIGINT",
    SqlType::I128 => "i128",
    SqlType::Bool => "BOOLEAN",
    SqlType::Text => "TEXT",
    SqlType::Bytea => "BYTEA",
    SqlType::Inet => "INET",
  }
}

fn format_slot(slot: StorageSlot) -> String {
  match slot {
    StorageSlot::Pk => "pk".to_owned(),
    StorageSlot::Fixed { off, len } => format!("fixed:{off}:{len}"),
    StorageSlot::Var { idx, nullable } => {
      if nullable {
        format!("var_opt:{idx}")
      } else {
        format!("var:{idx}")
      }
    }
  }
}

fn format_partial(p: &PartialPred) -> String {
  match p {
    PartialPred::GtZero(c) => format!("{c} > 0"),
    PartialPred::EqZero(c) => format!("{c} = 0"),
    PartialPred::NotNull(c) => format!("{c} IS NOT NULL"),
  }
}

fn format_view_kind(k: &CountViewKind) -> String {
  match k {
    CountViewKind::TableTotal => "table_total".to_owned(),
    CountViewKind::GlobalFiltered => "global_filtered".to_owned(),
    CountViewKind::GroupHash => "group_hash".to_owned(),
    CountViewKind::Range { range_col } => format!("range:{range_col}"),
    CountViewKind::Distinct { distinct_col } => format!("distinct:{distinct_col}"),
  }
}

fn format_count_const(c: &CountConst) -> String {
  let mut ibuf = Buffer::new();
  match c {
    CountConst::Bool(b) => if *b { "TRUE" } else { "FALSE" }.to_owned(),
    CountConst::Int(v) => ibuf.format(*v).to_owned(),
    CountConst::UInt(v) => ibuf.format(*v).to_owned(),
    CountConst::Str(s) => format!("'{}'", s.replace('\'', "''")),
  }
}

fn format_count_pred(p: &CountPred) -> String {
  match p {
    CountPred::Eq(c, v) => format!("{c} = {}", format_count_const(v)),
    CountPred::Ne(c, v) => format!("{c} <> {}", format_count_const(v)),
    CountPred::Lt(c, v) => format!("{c} < {}", format_count_const(v)),
    CountPred::Le(c, v) => format!("{c} <= {}", format_count_const(v)),
    CountPred::Gt(c, v) => format!("{c} > {}", format_count_const(v)),
    CountPred::Ge(c, v) => format!("{c} >= {}", format_count_const(v)),
    CountPred::IsNull(c) => format!("{c} IS NULL"),
    CountPred::IsNotNull(c) => format!("{c} IS NOT NULL"),
    CountPred::In(c, v_li) => {
      let vs: Vec<String> = v_li.iter().map(format_count_const).collect();
      format!("{c} IN ({})", vs.join(", "))
    }
    CountPred::NotIn(c, v_li) => {
      let vs: Vec<String> = v_li.iter().map(format_count_const).collect();
      format!("{c} NOT IN ({})", vs.join(", "))
    }
  }
}

pub(crate) fn render_default_expr(expr: &Expr) -> String {
  let mut out = String::new();
  push_default_expr(&mut out, expr);
  out
}

fn push_default_expr(out: &mut String, expr: &Expr) {
  match expr {
    Expr::Int(v) => {
      out.push_str(Buffer::new().format(*v));
    }
    Expr::Str(s) => {
      out.push('\'');
      for ch in s.chars() {
        if ch == '\'' {
          out.push_str("''");
        } else {
          out.push(ch);
        }
      }
      out.push('\'');
    }
    Expr::Bool(b) => out.push_str(if *b { "TRUE" } else { "FALSE" }),
    Expr::Null => out.push_str("NULL"),
    Expr::Neg(inner) => {
      out.push('-');
      push_default_expr(out, inner);
    }
    Expr::Not(inner) => {
      out.push_str("NOT ");
      push_default_expr(out, inner);
    }
    Expr::Cast { expr: inner, ty } => {
      let wrap = matches!(
        inner.as_ref(),
        Expr::Binary { .. } | Expr::Neg(_) | Expr::Not(_) | Expr::Cast { .. }
      );
      if wrap {
        out.push('(');
      }
      push_default_expr(out, inner);
      if wrap {
        out.push(')');
      }
      out.push_str("::");
      out.push_str(canonical_type_name(*ty));
    }
    Expr::Call { name, arg_li } => {
      out.push_str(name);
      out.push('(');
      for (i, a) in arg_li.iter().enumerate() {
        if i > 0 {
          out.push_str(", ");
        }
        push_default_expr(out, a);
      }
      out.push(')');
    }
    Expr::Binary { op, lhs, rhs } => {
      push_default_expr(out, lhs);
      out.push(' ');
      out.push_str(match op {
        BinOp::Eq => "=",
        BinOp::Ne => "<>",
        BinOp::Lt => "<",
        BinOp::Le => "<=",
        BinOp::Gt => ">",
        BinOp::Ge => ">=",
        BinOp::Add => "+",
        BinOp::Sub => "-",
        BinOp::Concat => "||",
        BinOp::And => "AND",
        BinOp::Or => "OR",
      });
      out.push(' ');
      push_default_expr(out, rhs);
    }
    Expr::NowEpoch => out.push_str("FLOOR(EXTRACT(EPOCH FROM now()))::BIGINT"),
    Expr::Col { name, .. } => out.push_str(name),
    _ => out.push_str("NULL"),
  }
}
