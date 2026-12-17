use std::{fmt::Write as _, net::IpAddr};

use ihash::{HashMap, HashMapExt, HashSet, HashSetExt};
use serde::{Deserialize, Serialize};

use crate::{
  Error, Result,
  lock::{
    ColLock, CountViewLock, IndexLock, LOCK_FORMAT_VER, SchemaLock, TableLock, count_view_slug,
  },
};

const KV_MIG_HEADER: &str = "# DON'T EDIT , GEN BY base0_gen\n";

/// Extra PostgreSQL context passed when emitting scoped migration SQL.
#[derive(Debug, Clone, Default)]
pub struct PgMigCtx<'a> {
  pub pg_cnt_ddl: &'a str,
  pub extra_prev_tbl_li: &'a [TableLock],
  pub skip_drop_view_li: &'a [&'a str],
}

/// Explicit column rename hint supplied via `--rename <table>.<old>=<new>`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ColRename {
  pub table: String,
  pub old: String,
  pub new: String,
}

/// Column added to an existing table.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ColAdd {
  pub name: String,
  pub ty: String,
  pub not_null: bool,
  pub default_sql: Option<String>,
}

/// Column type modification on an existing table.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ColAlterType {
  pub name: String,
  pub old_ty: String,
  pub new_ty: String,
  pub old_has_default: bool,
  pub new_default_sql: Option<String>,
}

/// Column default expression modification on an existing table.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ColAlterDefault {
  pub name: String,
  pub default_sql: Option<String>,
}

/// Column nullability change on an existing table.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ColAlterNull {
  pub name: String,
  pub not_null: bool,
  pub default_sql: Option<String>,
}

/// Per-table SQL schema alterations derived from lockfile comparison.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TableAlter {
  pub table: String,
  pub renamed_cols: Vec<ColRename>,
  pub added_cols: Vec<ColAdd>,
  pub dropped_cols: Vec<String>,
  pub type_changes: Vec<ColAlterType>,
  pub default_changes: Vec<ColAlterDefault>,
  pub null_changes: Vec<ColAlterNull>,
  pub slot_changed: bool,
  pub old_fixed_bytes: usize,
  pub new_fixed_bytes: usize,
}

impl TableAlter {
  fn needs_kv_rewrite(&self) -> bool {
    !self.renamed_cols.is_empty()
      || !self.added_cols.is_empty()
      || !self.dropped_cols.is_empty()
      || !self.type_changes.is_empty()
      || !self.null_changes.is_empty()
      || self.slot_changed
  }

  fn has_pg_ddl(&self) -> bool {
    !self.renamed_cols.is_empty()
      || !self.added_cols.is_empty()
      || !self.dropped_cols.is_empty()
      || !self.type_changes.is_empty()
      || !self.default_changes.is_empty()
      || !self.null_changes.is_empty()
  }
}

/// Canonical column layout entry embedded in [`TableRewrite`] for binary KV row migration.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ColLayoutSpec {
  pub name: String,
  pub ty: String,
  pub not_null: bool,
  pub slot: String,
  #[serde(default, skip_serializing_if = "Option::is_none")]
  pub default_hex: Option<String>,
}

/// Table physical-layout rebuild action stored inside `<ver>_<name>.kv.nt`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct TableRewrite {
  pub table: String,
  #[serde(default, skip_serializing_if = "Vec::is_empty")]
  pub renamed_cols: Vec<ColRename>,
  #[serde(default, skip_serializing_if = "Vec::is_empty")]
  pub added_cols: Vec<String>,
  #[serde(default, skip_serializing_if = "Vec::is_empty")]
  pub dropped_cols: Vec<String>,
  #[serde(default, skip_serializing_if = "Vec::is_empty")]
  pub altered_cols: Vec<String>,
  pub old_fixed_bytes: usize,
  pub new_fixed_bytes: usize,
  #[serde(default, skip_serializing_if = "Vec::is_empty")]
  pub old_cols: Vec<ColLayoutSpec>,
  #[serde(default, skip_serializing_if = "Vec::is_empty")]
  pub new_cols: Vec<ColLayoutSpec>,
}

/// NestedText migration plan artifact written to `sql/up/<scope>/<ver>_<name>.kv.nt`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct KvMigPlan {
  pub format: u32,
  pub scope: String,
  pub from_version: u32,
  pub to_version: u32,
  pub from_layout_hash: String,
  pub to_layout_hash: String,
  pub requires_shadow_swap: bool,
  #[serde(default, skip_serializing_if = "Vec::is_empty")]
  pub added_tables: Vec<String>,
  #[serde(default, skip_serializing_if = "Vec::is_empty")]
  pub dropped_tables: Vec<String>,
  #[serde(default, skip_serializing_if = "Vec::is_empty")]
  pub rewrite_tables: Vec<TableRewrite>,
  #[serde(default, skip_serializing_if = "Vec::is_empty")]
  pub rebuild_indexes: Vec<String>,
  #[serde(default, skip_serializing_if = "Vec::is_empty")]
  pub drop_indexes: Vec<String>,
  #[serde(default, skip_serializing_if = "Vec::is_empty")]
  pub rebuild_pk_scans: Vec<String>,
  #[serde(default, skip_serializing_if = "Vec::is_empty")]
  pub rebuild_count_views: Vec<String>,
  #[serde(default, skip_serializing_if = "Vec::is_empty")]
  pub drop_count_views: Vec<String>,
  #[serde(default, skip_serializing_if = "Vec::is_empty")]
  pub drop_keys: Vec<String>,
  #[serde(default, skip_serializing_if = "Vec::is_empty")]
  pub drop_global_cnt_fields: Vec<String>,
}

/// Structured diff between a locked snapshot and the current compiled schema.
#[derive(Debug, Clone)]
pub struct SchemaDiff {
  pub scope: String,
  pub from_version: u32,
  pub from_layout_hash: String,
  pub to_layout_hash: String,
  pub added_tables: Vec<TableLock>,
  pub dropped_tables: Vec<String>,
  pub table_alters: Vec<TableAlter>,
  pub rewrite_tables: Vec<TableRewrite>,
  pub rebuild_indexes: Vec<IndexLock>,
  pub drop_indexes: Vec<String>,
  pub rebuild_pk_scans: Vec<String>,
  pub rebuild_count_views: Vec<CountViewLock>,
  pub drop_count_views: Vec<String>,
  pub drop_keys: Vec<String>,
  pub drop_global_cnt_fields: Vec<String>,
}

impl SchemaDiff {
  #[inline]
  pub fn is_empty(&self) -> bool {
    self.from_layout_hash == self.to_layout_hash
      && self.added_tables.is_empty()
      && self.dropped_tables.is_empty()
      && self.table_alters.is_empty()
      && self.rewrite_tables.is_empty()
      && self.rebuild_indexes.is_empty()
      && self.drop_indexes.is_empty()
      && self.rebuild_pk_scans.is_empty()
      && self.rebuild_count_views.is_empty()
      && self.drop_count_views.is_empty()
      && self.drop_keys.is_empty()
      && self.drop_global_cnt_fields.is_empty()
  }

  #[inline]
  pub fn requires_shadow_swap(&self) -> bool {
    !self.rewrite_tables.is_empty() || !self.dropped_tables.is_empty()
  }

  /// Build the serializable NestedText Valkey migration descriptor.
  pub fn to_kv_mig_plan(&self, to_version: u32) -> KvMigPlan {
    KvMigPlan {
      format: LOCK_FORMAT_VER,
      scope: self.scope.clone(),
      from_version: self.from_version,
      to_version,
      from_layout_hash: self.from_layout_hash.clone(),
      to_layout_hash: self.to_layout_hash.clone(),
      requires_shadow_swap: self.requires_shadow_swap(),
      added_tables: self.added_tables.iter().map(|t| t.name.clone()).collect(),
      dropped_tables: self.dropped_tables.clone(),
      rewrite_tables: self.rewrite_tables.clone(),
      rebuild_indexes: self
        .rebuild_indexes
        .iter()
        .map(|i| i.name.clone())
        .collect(),
      drop_indexes: self.drop_indexes.clone(),
      rebuild_pk_scans: self.rebuild_pk_scans.clone(),
      rebuild_count_views: self
        .rebuild_count_views
        .iter()
        .map(|v| v.name.clone())
        .collect(),
      drop_count_views: self.drop_count_views.clone(),
      drop_keys: self.drop_keys.clone(),
      drop_global_cnt_fields: self.drop_global_cnt_fields.clone(),
    }
  }

  /// Human-readable classification summary for CLI `base0_gen diff`.
  pub fn format_report(&self) -> String {
    if self.is_empty() {
      return format!(
        "[{}] clean (ver={}, layout_hash={})\n",
        self.scope, self.from_version, self.to_layout_hash
      );
    }
    let mut out = String::new();
    let mode = if self.requires_shadow_swap() {
      "REBUILD REQUIRED (Shadow-Key Swap)"
    } else {
      "ONLINE ADDITIVE"
    };
    let _ = writeln!(
      out,
      "[{}] {mode}: {} -> {} (locked ver={})",
      self.scope, self.from_layout_hash, self.to_layout_hash, self.from_version
    );
    for t in &self.added_tables {
      let _ = writeln!(out, "  + table {} (online additive)", t.name);
    }
    for t in &self.dropped_tables {
      let _ = writeln!(out, "  - table {t} (drop + key cleanup)");
    }
    for rw in &self.rewrite_tables {
      let mut details = Vec::new();
      if !rw.renamed_cols.is_empty() {
        let items: Vec<String> = rw
          .renamed_cols
          .iter()
          .map(|r| format!("{}->{}", r.old, r.new))
          .collect();
        details.push(format!("rename=[{}]", items.join(", ")));
      }
      if !rw.added_cols.is_empty() {
        details.push(format!("add=[{}]", rw.added_cols.join(", ")));
      }
      if !rw.dropped_cols.is_empty() {
        details.push(format!("drop=[{}]", rw.dropped_cols.join(", ")));
      }
      if !rw.altered_cols.is_empty() {
        details.push(format!("alter=[{}]", rw.altered_cols.join(", ")));
      }
      if rw.old_fixed_bytes != rw.new_fixed_bytes {
        details.push(format!(
          "fixed_bytes={}->{}",
          rw.old_fixed_bytes, rw.new_fixed_bytes
        ));
      }
      let _ = writeln!(
        out,
        "  ~ rewrite table {} ({})",
        rw.table,
        details.join(" ")
      );
    }
    for idx in &self.rebuild_indexes {
      let _ = writeln!(out, "  + rebuild index {} on {}", idx.name, idx.table);
    }
    for idx in &self.drop_indexes {
      let _ = writeln!(out, "  - drop index {idx}");
    }
    for tbl in &self.rebuild_pk_scans {
      let _ = writeln!(out, "  + rebuild pk scan {tbl}");
    }
    for cv in &self.rebuild_count_views {
      let _ = writeln!(out, "  + rebuild count view {} on {}", cv.name, cv.table);
    }
    for cv in &self.drop_count_views {
      let _ = writeln!(out, "  - drop count view {cv}");
    }
    out
  }
}

/// Compare previous locked schema against current compiled schema and validate `--rename` hints.
pub fn diff_locks(
  prev: &SchemaLock,
  next: &SchemaLock,
  renames: &[ColRename],
) -> Result<SchemaDiff> {
  let prev_tables: HashMap<&str, &TableLock> =
    prev.tables.iter().map(|t| (t.name.as_str(), t)).collect();
  let next_tables: HashMap<&str, &TableLock> =
    next.tables.iter().map(|t| (t.name.as_str(), t)).collect();

  let mut rename_by_tbl: HashMap<&str, Vec<&ColRename>> = HashMap::new();
  let mut seen_old: HashSet<(&str, &str)> = HashSet::new();
  let mut seen_new: HashSet<(&str, &str)> = HashSet::new();
  for r in renames {
    let Some(pt) = prev_tables.get(r.table.as_str()) else {
      return Err(Error::Check(format!(
        "invalid --rename {}.{}: table does not exist in previous lock",
        r.table, r.old
      )));
    };
    let Some(nt) = next_tables.get(r.table.as_str()) else {
      return Err(Error::Check(format!(
        "invalid --rename {}.{}: table does not exist in current schema",
        r.table, r.new
      )));
    };
    if !pt.cols.iter().any(|c| c.name == r.old) {
      return Err(Error::Check(format!(
        "invalid --rename {}.{}: column `{}` does not exist in previous lock",
        r.table, r.old, r.old
      )));
    }
    if !nt.cols.iter().any(|c| c.name == r.new) {
      return Err(Error::Check(format!(
        "invalid --rename {}.{}: column `{}` does not exist in current schema",
        r.table, r.new, r.new
      )));
    }
    if r.old == r.new {
      return Err(Error::Check(format!(
        "invalid --rename {}.{}: source and target column names are identical",
        r.table, r.old
      )));
    }
    if !seen_old.insert((r.table.as_str(), r.old.as_str()))
      || !seen_new.insert((r.table.as_str(), r.new.as_str()))
    {
      return Err(Error::Check(format!(
        "duplicate --rename involving table `{}` ({} -> {})",
        r.table, r.old, r.new
      )));
    }
    rename_by_tbl.entry(r.table.as_str()).or_default().push(r);
  }

  let mut added_tables = Vec::new();
  for t in &next.tables {
    if !prev_tables.contains_key(t.name.as_str()) {
      added_tables.push(t.clone());
    }
  }
  let mut dropped_tables = Vec::new();
  for t in &prev.tables {
    if !next_tables.contains_key(t.name.as_str()) {
      dropped_tables.push(t.name.clone());
    }
  }

  let mut table_alters = Vec::new();
  let mut rewrite_tables = Vec::new();
  let mut rewritten_table_set = HashSet::new();

  for nt in &next.tables {
    let Some(&pt) = prev_tables.get(nt.name.as_str()) else {
      continue;
    };
    let tbl_renames = rename_by_tbl
      .get(nt.name.as_str())
      .map_or(&[][..], Vec::as_slice);
    let old_to_new: HashMap<&str, &str> = tbl_renames
      .iter()
      .map(|r| (r.old.as_str(), r.new.as_str()))
      .collect();
    let new_to_old: HashMap<&str, &str> = tbl_renames
      .iter()
      .map(|r| (r.new.as_str(), r.old.as_str()))
      .collect();

    let prev_cols: HashMap<&str, &ColLock> = pt.cols.iter().map(|c| (c.name.as_str(), c)).collect();
    let next_cols: HashMap<&str, &ColLock> = nt.cols.iter().map(|c| (c.name.as_str(), c)).collect();

    let mut renamed_cols = Vec::new();
    let mut added_cols = Vec::new();
    let mut dropped_cols = Vec::new();
    let mut type_changes = Vec::new();
    let mut default_changes = Vec::new();
    let mut null_changes = Vec::new();
    let mut altered_col_names = Vec::new();
    let mut slot_changed = pt.fixed_bytes != nt.fixed_bytes;

    let mapped_old_pk = old_to_new
      .get(pt.pk_col.as_str())
      .copied()
      .unwrap_or(pt.pk_col.as_str());
    if pt.pk_ty != nt.pk_ty || mapped_old_pk != nt.pk_col {
      return Err(Error::Check(format!(
        "unsupported primary key change on table `{}` (`{}:{}` -> `{}:{}`); drop and recreate the table instead",
        nt.name, pt.pk_col, pt.pk_ty, nt.pk_col, nt.pk_ty
      )));
    }

    for r in tbl_renames {
      renamed_cols.push((*r).clone());
    }
    for pc in &pt.cols {
      if !old_to_new.contains_key(pc.name.as_str())
        && (!next_cols.contains_key(pc.name.as_str()) || new_to_old.contains_key(pc.name.as_str()))
      {
        dropped_cols.push(pc.name.clone());
      }
    }
    for nc in &nt.cols {
      let prev_col = if let Some(&old) = new_to_old.get(nc.name.as_str()) {
        prev_cols.get(old).copied()
      } else if old_to_new.contains_key(nc.name.as_str()) {
        None
      } else {
        prev_cols.get(nc.name.as_str()).copied()
      };
      let Some(pc) = prev_col else {
        added_cols.push(ColAdd {
          name: nc.name.clone(),
          ty: nc.ty.clone(),
          not_null: nc.not_null,
          default_sql: nc.default_sql.clone(),
        });
        continue;
      };
      let mut altered = false;
      if pc.ty != nc.ty {
        if !is_supported_kv_type_cast(&pc.ty, &nc.ty) {
          return Err(Error::Check(format!(
            "unsupported column type change `{}.{}`: `{}` -> `{}` (KV rewrite supports integer->integer and TEXT<->BYTEA only)",
            nt.name, nc.name, pc.ty, nc.ty
          )));
        }
        type_changes.push(ColAlterType {
          name: nc.name.clone(),
          old_ty: pc.ty.clone(),
          new_ty: nc.ty.clone(),
          old_has_default: pc.default_sql.is_some(),
          new_default_sql: nc.default_sql.clone(),
        });
        altered = true;
      }
      if pc.default_sql != nc.default_sql {
        default_changes.push(ColAlterDefault {
          name: nc.name.clone(),
          default_sql: nc.default_sql.clone(),
        });
      }
      if pc.not_null != nc.not_null {
        null_changes.push(ColAlterNull {
          name: nc.name.clone(),
          not_null: nc.not_null,
          default_sql: nc.default_sql.clone(),
        });
        altered = true;
      }
      if pc.slot != nc.slot {
        slot_changed = true;
        altered = true;
      }
      if altered {
        altered_col_names.push(nc.name.clone());
      }
    }

    let alter = TableAlter {
      table: nt.name.clone(),
      renamed_cols: renamed_cols.clone(),
      added_cols: added_cols.clone(),
      dropped_cols: dropped_cols.clone(),
      type_changes,
      default_changes,
      null_changes,
      slot_changed,
      old_fixed_bytes: pt.fixed_bytes,
      new_fixed_bytes: nt.fixed_bytes,
    };

    if alter.needs_kv_rewrite() {
      rewritten_table_set.insert(nt.name.clone());
      let mut needs_def_set: HashSet<&str> =
        alter.added_cols.iter().map(|c| c.name.as_str()).collect();
      for nc in &alter.null_changes {
        if nc.not_null {
          needs_def_set.insert(nc.name.as_str());
        }
      }
      let old_cols = pt
        .cols
        .iter()
        .map(|col| to_col_layout_spec(col, false))
        .collect::<Result<Vec<_>>>()?;
      let new_cols = nt
        .cols
        .iter()
        .map(|col| to_col_layout_spec(col, needs_def_set.contains(col.name.as_str())))
        .collect::<Result<Vec<_>>>()?;
      rewrite_tables.push(TableRewrite {
        table: nt.name.clone(),
        renamed_cols,
        added_cols: added_cols.iter().map(|c| c.name.clone()).collect(),
        dropped_cols,
        altered_cols: altered_col_names,
        old_fixed_bytes: pt.fixed_bytes,
        new_fixed_bytes: nt.fixed_bytes,
        old_cols,
        new_cols,
      });
    }
    if alter.has_pg_ddl() {
      table_alters.push(alter);
    }
  }

  let prev_idx: HashMap<&str, &IndexLock> =
    prev.indexes.iter().map(|i| (i.name.as_str(), i)).collect();
  let next_idx: HashMap<&str, &IndexLock> =
    next.indexes.iter().map(|i| (i.name.as_str(), i)).collect();
  let mut rebuild_indexes = Vec::new();
  let mut drop_indexes = Vec::new();
  let mut drop_keys = Vec::new();
  let mut drop_global_cnt_fields = Vec::new();

  let dropped_tbl_set: HashSet<&str> = dropped_tables.iter().map(String::as_str).collect();
  for dt in &dropped_tables {
    drop_keys.push(format!("t:{dt}"));
    drop_keys.push(format!("s:{dt}"));
    drop_keys.push(format!("pk:{dt}"));
  }

  for ni in &next.indexes {
    let active_next = ni.active_u || ni.active_z;
    match prev_idx.get(ni.name.as_str()) {
      Some(&pi) => {
        let active_prev = pi.active_u || pi.active_z;
        if active_next && (pi != ni || rewritten_table_set.contains(ni.table.as_str())) {
          rebuild_indexes.push(ni.clone());
        } else if active_prev && !active_next {
          drop_indexes.push(ni.name.clone());
        }
        if pi.active_u && !ni.active_u {
          drop_keys.push(format!("u:{}", pi.name));
        }
        if pi.active_z && !ni.active_z {
          drop_keys.push(format!("i:{}", pi.name));
        }
      }
      None => {
        if active_next {
          rebuild_indexes.push(ni.clone());
        }
      }
    }
  }
  for pi in &prev.indexes {
    if !next_idx.contains_key(pi.name.as_str()) && (pi.active_u || pi.active_z) {
      if !dropped_tbl_set.contains(pi.table.as_str()) {
        drop_indexes.push(pi.name.clone());
      }
      if pi.active_u {
        drop_keys.push(format!("u:{}", pi.name));
      }
      if pi.active_z {
        drop_keys.push(format!("i:{}", pi.name));
      }
    }
  }
  drop_indexes.sort();

  let mut rebuild_pk_scans = Vec::new();
  for nt in &next.tables {
    if nt.active_pk_zset
      && let Some(&pt) = prev_tables.get(nt.name.as_str())
      && (!pt.active_pk_zset || rewritten_table_set.contains(nt.name.as_str()))
    {
      rebuild_pk_scans.push(nt.name.clone());
    }
    if !nt.active_pk_zset
      && let Some(&pt) = prev_tables.get(nt.name.as_str())
      && pt.active_pk_zset
    {
      drop_keys.push(format!("pk:{}", pt.name));
    }
  }
  let prev_shared_pk: HashSet<&str> = prev.shared_pk_zsets.iter().map(String::as_str).collect();
  let next_shared_pk: HashSet<&str> = next.shared_pk_zsets.iter().map(String::as_str).collect();
  for tbl in &next.shared_pk_zsets {
    if !prev_shared_pk.contains(tbl.as_str()) {
      rebuild_pk_scans.push(tbl.clone());
    }
  }
  for tbl in &prev.shared_pk_zsets {
    if !next_shared_pk.contains(tbl.as_str()) && !dropped_tbl_set.contains(tbl.as_str()) {
      drop_keys.push(format!("pk:{tbl}"));
    }
  }
  rebuild_pk_scans.sort();
  rebuild_pk_scans.dedup();

  let prev_cv: HashMap<&str, &CountViewLock> = prev
    .count_views
    .iter()
    .map(|v| (v.name.as_str(), v))
    .collect();
  let next_cv: HashMap<&str, &CountViewLock> = next
    .count_views
    .iter()
    .map(|v| (v.name.as_str(), v))
    .collect();
  let mut rebuild_count_views = Vec::new();
  let mut drop_count_views = Vec::new();
  for nv in &next.count_views {
    match prev_cv.get(nv.name.as_str()) {
      Some(&pv) => {
        if *pv != *nv || rewritten_table_set.contains(nv.table.as_str()) {
          if pv.need_group_zset && !nv.need_group_zset {
            drop_keys.push(format!("cg:{}", pv.name));
          }
          if pv.kind != nv.kind || (pv.reuse_index.is_none() && nv.reuse_index.is_some()) {
            push_count_view_drops(pv, &mut drop_keys, &mut drop_global_cnt_fields);
          }
          rebuild_count_views.push(nv.clone());
        }
      }
      None => rebuild_count_views.push(nv.clone()),
    }
  }
  for pv in &prev.count_views {
    if !next_cv.contains_key(pv.name.as_str()) {
      if !dropped_tbl_set.contains(pv.table.as_str()) {
        drop_count_views.push(pv.name.clone());
      }
      push_count_view_drops(pv, &mut drop_keys, &mut drop_global_cnt_fields);
    }
  }
  drop_count_views.sort();
  drop_keys.sort();
  drop_keys.dedup();
  drop_global_cnt_fields.sort();
  drop_global_cnt_fields.dedup();

  Ok(SchemaDiff {
    scope: next.scope.clone(),
    from_version: prev.version,
    from_layout_hash: prev.layout_hash.clone(),
    to_layout_hash: next.layout_hash.clone(),
    added_tables,
    dropped_tables,
    table_alters,
    rewrite_tables,
    rebuild_indexes,
    drop_indexes,
    rebuild_pk_scans,
    rebuild_count_views,
    drop_count_views,
    drop_keys,
    drop_global_cnt_fields,
  })
}

/// Emit deterministic PostgreSQL migration SQL for `sql/up/<scope>/<ver>_<name>.sql`.
pub fn emit_pg_mig_sql(
  mig_name: &str,
  to_ver: u32,
  prev_lock: &SchemaLock,
  diff: &SchemaDiff,
  next_lock: &SchemaLock,
  ctx: &PgMigCtx<'_>,
) -> String {
  let mut out = String::with_capacity(2048);
  let _ = writeln!(
    out,
    "-- base0_gen mig: {mig_name} ({}: v{} -> v{}, {} -> {})\n",
    diff.scope, diff.from_version, to_ver, diff.from_layout_hash, diff.to_layout_hash
  );

  // 1. Drop stale or affected materialized count triggers, functions, and tables BEFORE DDL changes.
  let dropped_tbl_set: HashSet<&str> = diff.dropped_tables.iter().map(String::as_str).collect();
  let schema_altered_tbl_set: HashSet<&str> = diff
    .table_alters
    .iter()
    .filter(|a| {
      !a.type_changes.is_empty() || !a.dropped_cols.is_empty() || !a.renamed_cols.is_empty()
    })
    .map(|a| a.table.as_str())
    .collect();
  let skip_views: HashSet<&str> = ctx.skip_drop_view_li.iter().copied().collect();
  let mut drop_view_names: HashSet<&str> = HashSet::new();
  for name in &diff.drop_count_views {
    drop_view_names.insert(name.as_str());
  }
  for v in &diff.rebuild_count_views {
    drop_view_names.insert(v.name.as_str());
  }
  for pv in &prev_lock.count_views {
    if !skip_views.contains(pv.name.as_str())
      && (drop_view_names.contains(pv.name.as_str())
        || dropped_tbl_set.contains(pv.table.as_str())
        || schema_altered_tbl_set.contains(pv.table.as_str()))
    {
      emit_drop_count_view_sql(&mut out, pv, prev_lock, ctx.extra_prev_tbl_li);
    }
  }

  // 2. Drop removed, changed, or alter-blocked PG indexes BEFORE ALTER TABLE.
  let prev_tbl_map: HashMap<&str, &TableLock> = prev_lock
    .tables
    .iter()
    .map(|t| (t.name.as_str(), t))
    .collect();
  let next_tbl_set: HashSet<&str> = next_lock.tables.iter().map(|t| t.name.as_str()).collect();
  let prev_idx_map: HashMap<&str, &IndexLock> = prev_lock
    .indexes
    .iter()
    .map(|i| (i.name.as_str(), i))
    .collect();
  let next_idx_map: HashMap<&str, &IndexLock> = next_lock
    .indexes
    .iter()
    .map(|i| (i.name.as_str(), i))
    .collect();
  let mut dropped_pg_idx_set: HashSet<&str> = HashSet::new();

  for pi in &prev_lock.indexes {
    if !prev_tbl_map.contains_key(pi.table.as_str()) || dropped_tbl_set.contains(pi.table.as_str())
    {
      continue;
    }
    let needs_drop = match next_idx_map.get(pi.name.as_str()) {
      None => true,
      Some(&ni) => !pg_index_eq(pi, ni) || schema_altered_tbl_set.contains(pi.table.as_str()),
    };
    if needs_drop {
      dropped_pg_idx_set.insert(pi.name.as_str());
      let _ = writeln!(out, "DROP INDEX IF EXISTS public.{};", pi.name);
    }
  }

  // 3. Create any nextval sequences required by added tables or columns BEFORE CREATE/ALTER TABLE.
  let mut emitted_seqs: HashSet<String> = HashSet::new();
  let mut seq_owners: Vec<(String, &str, &str)> = Vec::new();
  for tbl in &diff.added_tables {
    for col in &tbl.cols {
      if let Some(def) = &col.default_sql
        && let Some(seq) = extract_nextval_seq(def)
      {
        if emitted_seqs.insert(seq.clone()) {
          let _ = writeln!(out, "CREATE SEQUENCE IF NOT EXISTS public.{seq};");
        }
        seq_owners.push((seq, tbl.name.as_str(), col.name.as_str()));
      }
    }
  }
  for alter in &diff.table_alters {
    for ac in &alter.added_cols {
      if let Some(def) = &ac.default_sql
        && let Some(seq) = extract_nextval_seq(def)
      {
        if emitted_seqs.insert(seq.clone()) {
          let _ = writeln!(out, "CREATE SEQUENCE IF NOT EXISTS public.{seq};");
        }
        seq_owners.push((seq, alter.table.as_str(), ac.name.as_str()));
      }
    }
    for dc in &alter.default_changes {
      if let Some(def) = &dc.default_sql
        && let Some(seq) = extract_nextval_seq(def)
        && emitted_seqs.insert(seq.clone())
      {
        let _ = writeln!(out, "CREATE SEQUENCE IF NOT EXISTS public.{seq};");
      }
    }
  }

  // 4. Create new tables.
  for tbl in &diff.added_tables {
    emit_create_table_sql(&mut out, tbl);
  }

  // 5. Apply ordered column alterations on existing tables (DROP before RENAME so replaced columns clear first).
  for alter in &diff.table_alters {
    for dc in &alter.dropped_cols {
      let _ = writeln!(
        out,
        "ALTER TABLE public.{} DROP COLUMN IF EXISTS {dc};",
        alter.table
      );
    }
    let pt_cols = prev_tbl_map
      .get(alter.table.as_str())
      .map(|t| &t.cols[..])
      .unwrap_or(&[]);
    emit_ordered_renames(
      &mut out,
      &alter.table,
      pt_cols,
      &alter.dropped_cols,
      &alter.renamed_cols,
    );
    let mut dropped_def_for_type: HashSet<&str> = HashSet::new();
    let default_change_cols: HashSet<&str> = alter
      .default_changes
      .iter()
      .map(|d| d.name.as_str())
      .collect();
    for tc in &alter.type_changes {
      if tc.old_has_default {
        dropped_def_for_type.insert(tc.name.as_str());
        let _ = writeln!(
          out,
          "ALTER TABLE public.{} ALTER COLUMN {} DROP DEFAULT;",
          alter.table, tc.name
        );
      }
      let using_expr = pg_type_using_expr(&tc.name, &tc.old_ty, &tc.new_ty);
      let _ = writeln!(
        out,
        "ALTER TABLE public.{} ALTER COLUMN {} TYPE {} USING {using_expr};",
        alter.table, tc.name, tc.new_ty
      );
      if !default_change_cols.contains(tc.name.as_str())
        && let Some(def) = &tc.new_default_sql
      {
        let _ = writeln!(
          out,
          "ALTER TABLE public.{} ALTER COLUMN {} SET DEFAULT {def};",
          alter.table, tc.name
        );
      }
    }
    for ac in &alter.added_cols {
      let mut clause = format!("{} {}", ac.name, ac.ty);
      if let Some(def) = &ac.default_sql {
        let _ = write!(clause, " DEFAULT {def}");
      }
      if ac.not_null {
        clause.push_str(" NOT NULL");
      }
      let _ = writeln!(
        out,
        "ALTER TABLE public.{} ADD COLUMN IF NOT EXISTS {clause};",
        alter.table
      );
    }
    for dc in &alter.default_changes {
      if let Some(def) = &dc.default_sql {
        let _ = writeln!(
          out,
          "ALTER TABLE public.{} ALTER COLUMN {} SET DEFAULT {def};",
          alter.table, dc.name
        );
      } else if !dropped_def_for_type.contains(dc.name.as_str()) {
        let _ = writeln!(
          out,
          "ALTER TABLE public.{} ALTER COLUMN {} DROP DEFAULT;",
          alter.table, dc.name
        );
      }
    }
    for nc in &alter.null_changes {
      if nc.not_null {
        if let Some(def) = &nc.default_sql {
          let _ = writeln!(
            out,
            "UPDATE public.{} SET {} = {def} WHERE {} IS NULL;",
            alter.table, nc.name, nc.name
          );
        }
        let _ = writeln!(
          out,
          "ALTER TABLE public.{} ALTER COLUMN {} SET NOT NULL;",
          alter.table, nc.name
        );
      } else {
        let _ = writeln!(
          out,
          "ALTER TABLE public.{} ALTER COLUMN {} DROP NOT NULL;",
          alter.table, nc.name
        );
      }
    }
  }

  // 6. Bind created sequences to their owning table columns.
  for (seq, tbl, col) in seq_owners {
    let _ = writeln!(
      out,
      "ALTER SEQUENCE public.{seq} OWNED BY public.{tbl}.{col};"
    );
  }

  // 7. Create or recreate PG indexes AFTER CREATE TABLE / ALTER TABLE.
  for ni in &next_lock.indexes {
    if next_tbl_set.contains(ni.table.as_str())
      && (!prev_idx_map.contains_key(ni.name.as_str())
        || dropped_pg_idx_set.contains(ni.name.as_str()))
    {
      emit_create_index_sql(&mut out, ni);
    }
  }

  // 8. Drop removed tables.
  for dt in &diff.dropped_tables {
    let _ = writeln!(out, "DROP TABLE IF EXISTS public.{dt};");
  }

  // 9. Recreate materialized count views affected by this migration.
  if !diff.rebuild_count_views.is_empty() && !ctx.pg_cnt_ddl.trim().is_empty() {
    out.push('\n');
    out.push_str(ctx.pg_cnt_ddl);
  }

  if out.lines().count() <= 2 {
    out.push_str("-- No PostgreSQL DDL statements required.\n");
  }
  out
}

fn is_int_type(ty: &str) -> bool {
  matches!(ty, "u8" | "u32" | "u64" | "u128" | "BIGINT" | "i128")
}

fn is_supported_kv_type_cast(old_ty: &str, new_ty: &str) -> bool {
  (is_int_type(old_ty) && is_int_type(new_ty))
    || matches!((old_ty, new_ty), ("TEXT", "BYTEA") | ("BYTEA", "TEXT"))
}

fn emit_ordered_renames(
  out: &mut String,
  table: &str,
  prev_cols: &[ColLock],
  dropped_cols: &[String],
  renames: &[ColRename],
) {
  if renames.is_empty() {
    return;
  }
  let dropped_set: HashSet<&str> = dropped_cols.iter().map(String::as_str).collect();
  let mut present: HashSet<String> = prev_cols
    .iter()
    .filter(|c| !dropped_set.contains(c.name.as_str()))
    .map(|c| c.name.clone())
    .collect();
  let mut pending: Vec<(String, String)> = renames
    .iter()
    .map(|r| (r.old.clone(), r.new.clone()))
    .collect();
  let mut tmp_seq = 0usize;

  while !pending.is_empty() {
    if let Some(pos) = pending.iter().position(|(_, new)| !present.contains(new)) {
      let (old, new) = pending.remove(pos);
      present.remove(&old);
      present.insert(new.clone());
      let _ = writeln!(
        out,
        "ALTER TABLE public.{table} RENAME COLUMN {old} TO {new};"
      );
      continue;
    }
    // All remaining renames form at least one cycle; break the head via a temporary column.
    let (old, new) = pending.remove(0);
    let tmp = loop {
      let cand = format!("_b0_tmp_{tmp_seq}");
      tmp_seq += 1;
      if !present.contains(&cand)
        && !pending
          .iter()
          .any(|(src, dst)| src == &cand || dst == &cand)
      {
        break cand;
      }
    };
    present.remove(&old);
    present.insert(tmp.clone());
    let _ = writeln!(
      out,
      "ALTER TABLE public.{table} RENAME COLUMN {old} TO {tmp};"
    );
    pending.push((tmp, new));
  }
}

fn pg_index_eq(a: &IndexLock, b: &IndexLock) -> bool {
  a.unique == b.unique
    && a.table == b.table
    && a.key_cols == b.key_cols
    && a.pg_include_cols == b.pg_include_cols
    && a.partial == b.partial
}

fn pg_type_using_expr(col: &str, old_ty: &str, new_ty: &str) -> String {
  match (old_ty, new_ty) {
    ("TEXT", "BYTEA") => format!("convert_to({col}, 'UTF8')"),
    ("BYTEA", "TEXT") => format!("convert_from({col}, 'UTF8')"),
    _ => format!("{col}::{new_ty}"),
  }
}

fn extract_nextval_seq(def: &str) -> Option<String> {
  let lower = def.to_ascii_lowercase();
  let start = lower.find("nextval('")? + "nextval('".len();
  let rest = &def[start..];
  let end = rest.find('\'')?;
  let raw = rest[..end].trim();
  let seq = raw.strip_prefix("public.").unwrap_or(raw).trim();
  if seq.is_empty() {
    None
  } else {
    Some(seq.to_owned())
  }
}

fn emit_drop_count_view_sql(
  out: &mut String,
  pv: &CountViewLock,
  prev_lock: &SchemaLock,
  extra_prev_tbl_li: &[TableLock],
) {
  let slug = count_view_slug(pv.kind == "table_total", &pv.name);
  let tbl = &pv.table;
  if let Some(range_col_and_ty) = pv.kind.strip_prefix("range:") {
    let tg = format!("_cnt_rng_{slug}_tg");
    let fnp = format!("_cnt_rng_{slug}_fn");
    let fn_get = format!("_cnt_rng_get_{slug}");
    for sfx in ["i", "d", "u", "t"] {
      let _ = writeln!(out, "DROP TRIGGER IF EXISTS {tg}_{sfx} ON public.{tbl};");
    }
    for sfx in ["i", "d", "u", "t"] {
      let _ = writeln!(out, "DROP FUNCTION IF EXISTS {fnp}_{sfx}() CASCADE;");
    }
    let pt = prev_lock
      .tables
      .iter()
      .chain(extra_prev_tbl_li.iter())
      .find(|t| t.name == pv.table);
    let rc = pt.and_then(|t| t.cols.iter().find(|c| c.name == range_col_and_ty));
    if let (Some(pt), Some(rc)) = (pt, rc) {
      let mut args: Vec<&str> = Vec::with_capacity(pv.key_cols.len() + 6);
      let mut ok = true;
      for k in &pv.key_cols {
        if let Some(kc) = pt.cols.iter().find(|c| c.name == *k) {
          args.push(kc.ty.as_str());
        } else {
          ok = false;
        }
      }
      if ok {
        let rty = rc.ty.as_str();
        args.extend(["BOOLEAN", rty, "BOOLEAN", "BOOLEAN", rty, "BOOLEAN"]);
        let _ = writeln!(
          out,
          "DROP FUNCTION IF EXISTS {fn_get}({}) CASCADE;",
          args.join(", ")
        );
      }
    }
    let l0 = format!("_cnt_rng_{slug}_l0");
    let l1 = format!("_cnt_rng_{slug}_l1");
    let l2 = format!("_cnt_rng_{slug}_l2");
    if rc.is_none_or(|c| c.ty != "TEXT" && c.ty != "u8") {
      let _ = writeln!(out, "DROP TABLE IF EXISTS {l2} CASCADE;");
    }
    if rc.is_none_or(|c| c.ty != "TEXT") {
      let _ = writeln!(out, "DROP TABLE IF EXISTS {l1} CASCADE;");
    }
    let _ = writeln!(out, "DROP TABLE IF EXISTS {l0} CASCADE;");
    return;
  }

  if pv.kind.starts_with("distinct:") {
    let ct = format!("_cnt_{slug}");
    let rt = format!("_cnt_ref_{slug}");
    let tg = format!("{rt}_tg");
    let fnp = format!("_cnt_{slug}_fn");
    for sfx in ["i", "d", "u", "t"] {
      let _ = writeln!(out, "DROP TRIGGER IF EXISTS {tg}_{sfx} ON public.{tbl};");
    }
    for sfx in ["i", "d", "u", "t"] {
      let _ = writeln!(out, "DROP FUNCTION IF EXISTS {fnp}_{sfx}() CASCADE;");
    }
    let _ = writeln!(out, "DROP TABLE IF EXISTS {rt} CASCADE;");
    let _ = writeln!(out, "DROP TABLE IF EXISTS {ct} CASCADE;");
    return;
  }

  let ct = format!("_cnt_{slug}");
  let tg = format!("{ct}_tg");
  let fnp = format!("_cnt_{slug}_fn");
  for sfx in ["i", "d", "u", "t"] {
    let _ = writeln!(out, "DROP TRIGGER IF EXISTS {tg}_{sfx} ON public.{tbl};");
  }
  for sfx in ["i", "d", "u", "t"] {
    let _ = writeln!(out, "DROP FUNCTION IF EXISTS {fnp}_{sfx}() CASCADE;");
  }
  let _ = writeln!(out, "DROP TABLE IF EXISTS {ct} CASCADE;");
}

/// Serialize a [`KvMigPlan`] to NestedText for `sql/up/<scope>/<ver>_<name>.kv.nt`.
pub fn emit_kv_mig_nt(plan: &KvMigPlan) -> Result<String> {
  let body = serde_nt::to_string(plan)
    .map_err(|err| Error::Check(format!("failed to serialize kv migration plan: {err}")))?;
  let mut out = String::with_capacity(KV_MIG_HEADER.len() + body.len());
  out.push_str(KV_MIG_HEADER);
  out.push_str(&body);
  Ok(out)
}

fn emit_create_table_sql(out: &mut String, tbl: &TableLock) {
  let _ = writeln!(out, "CREATE TABLE IF NOT EXISTS public.{} (", tbl.name);
  for (i, col) in tbl.cols.iter().enumerate() {
    let comma = if i + 1 < tbl.cols.len() { "," } else { "" };
    let mut line = format!("  {} {}", col.name, col.ty);
    if col.not_null {
      line.push_str(" NOT NULL");
    }
    if let Some(def) = &col.default_sql {
      let _ = write!(line, " DEFAULT {def}");
    }
    if col.name == tbl.pk_col {
      line.push_str(" PRIMARY KEY");
    }
    let _ = writeln!(out, "{line}{comma}");
  }
  out.push_str(");\n");
}

fn emit_create_index_sql(out: &mut String, idx: &IndexLock) {
  let uq = if idx.unique { "UNIQUE " } else { "" };
  let cols: Vec<String> = idx
    .key_cols
    .iter()
    .map(|k| {
      let mut s = k.name.clone();
      if !k.asc {
        s.push_str(" DESC");
      }
      if k.nulls_first != !k.asc {
        s.push_str(if k.nulls_first {
          " NULLS FIRST"
        } else {
          " NULLS LAST"
        });
      }
      s
    })
    .collect();
  let mut stmt = format!(
    "CREATE {uq}INDEX IF NOT EXISTS {} ON public.{} ({})",
    idx.name,
    idx.table,
    cols.join(", ")
  );
  if !idx.pg_include_cols.is_empty() {
    let _ = write!(stmt, " INCLUDE ({})", idx.pg_include_cols.join(", "));
  }
  if let Some(p) = &idx.partial {
    let _ = write!(stmt, " WHERE {p}");
  }
  stmt.push(';');
  let _ = writeln!(out, "{stmt}");
}

fn push_count_view_drops(
  v: &CountViewLock,
  drop_keys: &mut Vec<String>,
  drop_global: &mut Vec<String>,
) {
  if v.reuse_index.is_some() || v.kind == "table_total" {
    return;
  }
  if v.kind == "global_filtered" {
    drop_global.push(v.name.clone());
  } else if v.kind == "group_hash" {
    drop_keys.push(format!("c:{}", v.name));
    if v.need_group_zset {
      drop_keys.push(format!("cg:{}", v.name));
    }
  } else if v.kind.starts_with("range:") {
    drop_keys.push(format!("cz:{}", v.name));
  } else if v.kind.starts_with("distinct:") {
    drop_keys.push(format!("cr:{}", v.name));
    if v.key_cols.is_empty() {
      drop_global.push(v.name.clone());
    } else {
      drop_keys.push(format!("c:{}", v.name));
      if v.need_group_zset {
        drop_keys.push(format!("cg:{}", v.name));
      }
    }
  }
}

fn to_col_layout_spec(col: &ColLock, include_default: bool) -> Result<ColLayoutSpec> {
  let default_hex = if !include_default || col.slot == "pk" {
    None
  } else {
    default_bytes_hex(&col.ty, col.not_null, col.default_sql.as_deref())?
  };
  Ok(ColLayoutSpec {
    name: col.name.clone(),
    ty: col.ty.clone(),
    not_null: col.not_null,
    slot: col.slot.clone(),
    default_hex,
  })
}

fn encode_hex(bytes: &[u8]) -> String {
  let mut out = String::with_capacity(bytes.len() * 2 + 2);
  out.push_str("0x");
  for &b in bytes {
    let _ = write!(out, "{b:02x}");
  }
  out
}

/// Parse a SQL single-quoted literal after unwrapping balanced parens and trailing `::type` casts.
fn parse_sql_str_lit(raw: &str) -> Option<String> {
  let s = unwrap_default_atom(raw);
  let bytes = s.as_bytes();
  if bytes.first() != Some(&b'\'') {
    return None;
  }
  let mut i = 1;
  while i < bytes.len() {
    if bytes[i] == b'\'' {
      if i + 1 < bytes.len() && bytes[i + 1] == b'\'' {
        i += 2;
        continue;
      }
      if i + 1 != bytes.len() {
        return None;
      }
      return Some(s[1..i].replace("''", "'"));
    }
    i += 1;
  }
  None
}

/// Validate that the text after top-level `::` is a pure trailing SQL type cast suffix.
fn is_sql_type_suffix(suffix: &str) -> bool {
  let s = suffix.trim();
  let Some(&first) = s.as_bytes().first() else {
    return false;
  };
  if !first.is_ascii_alphabetic() {
    return false;
  }
  if !s
    .chars()
    .all(|c| c.is_ascii_alphanumeric() || matches!(c, '_' | ' ' | '[' | ']'))
  {
    return false;
  }
  s.split_ascii_whitespace().all(|word| {
    !matches!(
      word.to_ascii_uppercase().as_str(),
      "AND"
        | "OR"
        | "IS"
        | "IN"
        | "NOT"
        | "LIKE"
        | "ILIKE"
        | "CASE"
        | "WHEN"
        | "THEN"
        | "ELSE"
        | "END"
        | "BETWEEN"
        | "SIMILAR"
        | "AT"
        | "AS"
    )
  })
}

/// Strip matching outer parentheses and pure trailing `::type` casts while preserving
/// quoted literals and rejecting compound binary expressions (e.g. `'a'::TEXT || 'b'`).
fn unwrap_default_atom(raw: &str) -> &str {
  let mut s = raw.trim();
  loop {
    let bytes = s.as_bytes();
    let mut depth = 0usize;
    let mut in_quote = false;
    let mut outer_wraps_all =
      bytes.len() >= 2 && bytes[0] == b'(' && bytes[bytes.len() - 1] == b')';
    let mut last_cast_pos = None;
    let mut i = 0;

    while i < bytes.len() {
      let b = bytes[i];
      if in_quote {
        if b == b'\'' {
          if i + 1 < bytes.len() && bytes[i + 1] == b'\'' {
            i += 2;
            continue;
          }
          in_quote = false;
        }
        i += 1;
        continue;
      }
      match b {
        b'\'' => in_quote = true,
        b'(' => depth += 1,
        b')' => {
          depth = depth.saturating_sub(1);
          if depth == 0 && i + 1 < bytes.len() {
            outer_wraps_all = false;
          }
        }
        b':' if depth == 0 && i + 1 < bytes.len() && bytes[i + 1] == b':' => {
          last_cast_pos = Some(i);
          i += 2;
          continue;
        }
        _ => {}
      }
      i += 1;
    }

    if let Some(pos) = last_cast_pos
      && is_sql_type_suffix(&s[pos + 2..])
    {
      s = s[..pos].trim();
      continue;
    }
    if outer_wraps_all && depth == 0 && !in_quote {
      s = s[1..bytes.len() - 1].trim();
      continue;
    }
    return s;
  }
}

fn is_now_epoch_default(atom: &str) -> bool {
  let compact: String = atom
    .chars()
    .filter(|c| !c.is_ascii_whitespace())
    .flat_map(char::to_lowercase)
    .collect();
  matches!(
    compact.as_str(),
    "floor(extract(epochfromnow()))" | "extract(epochfromnow())" | "now()"
  )
}

fn default_bytes_hex(
  ty: &str,
  not_null: bool,
  default_sql: Option<&str>,
) -> Result<Option<String>> {
  let Some(raw) = default_sql.map(str::trim) else {
    return Ok(None);
  };
  let atom = unwrap_default_atom(raw);
  if atom.eq_ignore_ascii_case("NULL") {
    if not_null {
      return Err(Error::Check(format!(
        "NOT NULL {ty} column cannot have NULL default during KV migration"
      )));
    }
    return Ok(None);
  }

  match ty {
    "BOOLEAN" => {
      if atom.eq_ignore_ascii_case("TRUE") {
        Ok(Some("0x01".to_owned()))
      } else if atom.eq_ignore_ascii_case("FALSE") {
        Ok(Some("0x00".to_owned()))
      } else {
        Err(Error::Check(format!(
          "unsupported BOOLEAN default `{raw}` during KV migration"
        )))
      }
    }
    "u8" | "u32" | "u64" | "u128" | "BIGINT" | "i128" => {
      if is_now_epoch_default(atom) && matches!(ty, "u64" | "BIGINT") {
        return Ok(Some("@now".to_owned()));
      }
      let unquoted = atom
        .strip_prefix('\'')
        .and_then(|t| t.strip_suffix('\''))
        .unwrap_or(atom)
        .trim();
      let encoded = match ty {
        "u8" => unquoted.parse::<u8>().ok().map(|v| encode_hex(&[v])),
        "u32" => unquoted
          .parse::<u32>()
          .ok()
          .map(|v| encode_hex(&v.to_be_bytes())),
        "u64" => unquoted
          .parse::<u64>()
          .ok()
          .map(|v| encode_hex(&v.to_be_bytes())),
        "u128" => unquoted
          .parse::<u128>()
          .ok()
          .map(|v| encode_hex(&v.to_be_bytes())),
        "BIGINT" => unquoted
          .parse::<i64>()
          .ok()
          .map(|v| encode_hex(&v.to_be_bytes())),
        "i128" => unquoted
          .parse::<i128>()
          .ok()
          .map(|v| encode_hex(&v.to_be_bytes())),
        _ => None,
      };
      encoded
        .ok_or_else(|| {
          Error::Check(format!(
            "unsupported or out-of-range default `{raw}` for {ty} column during KV migration"
          ))
        })
        .map(Some)
    }
    "TEXT" | "BYTEA" => {
      let txt = parse_sql_str_lit(raw).ok_or_else(|| {
        Error::Check(format!(
          "unsupported non-literal default `{raw}` for {ty} column during KV migration"
        ))
      })?;
      if ty == "BYTEA" {
        if let Some(hex_body) = txt.strip_prefix("\\x") {
          let norm = hex_body.to_ascii_lowercase();
          if !norm.len().is_multiple_of(2) || !norm.bytes().all(|b| b.is_ascii_hexdigit()) {
            return Err(Error::Check(format!(
              "invalid BYTEA hex default `{raw}` during KV migration"
            )));
          }
          return Ok(Some(format!("0x{norm}")));
        }
        if txt.contains('\\') {
          return Err(Error::Check(format!(
            "unsupported BYTEA escape default `{raw}` during KV migration; use \\x<hex> format"
          )));
        }
      }
      Ok(Some(encode_hex(txt.as_bytes())))
    }
    "INET" => {
      let txt = parse_sql_str_lit(raw).ok_or_else(|| {
        Error::Check(format!(
          "unsupported non-literal default `{raw}` for INET column during KV migration"
        ))
      })?;
      let ip = txt
        .parse::<IpAddr>()
        .map_err(|_| Error::Check(format!("invalid INET default `{raw}` during KV migration")))?;
      let mut bytes = Vec::with_capacity(17);
      match ip {
        IpAddr::V4(v4) => {
          bytes.push(4);
          bytes.extend_from_slice(&v4.octets());
        }
        IpAddr::V6(v6) => {
          bytes.push(16);
          bytes.extend_from_slice(&v6.octets());
        }
      }
      Ok(Some(encode_hex(&bytes)))
    }
    _ => Err(Error::Check(format!(
      "unsupported default `{raw}` for {ty} column during KV migration"
    ))),
  }
}
