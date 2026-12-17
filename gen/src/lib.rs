//! Unified code generator producing PostgreSQL SQL constants (`sql/src/lib.rs`),
//! raw Rust traits/impls (`base0_trait`, `site_db`, `base0_pg`, `base0_kv`), and AOT-compiled
//! Valkey / Kvrocks Lua Redis Functions (`site_db/src/kv_gen.lua`, `kv/src/kv_gen.lua`)
//! from a single SQL AST pass.

use kv::{
  plan::{CountViewDef, FnPlan, count::CountViewSpec},
  schema::Catalog,
};
mod diff;
mod error;
mod fs;
mod kv;
mod lock;
mod module;
mod pg;
mod raw;
mod span;
mod sql;
mod trigger;

use std::{
  fs as std_fs,
  path::{Path, PathBuf},
};

pub use diff::{
  ColLayoutSpec, ColRename, KvMigPlan, PgMigCtx, SchemaDiff, TableRewrite, diff_locks,
  emit_kv_mig_nt, emit_pg_mig_sql,
};
pub use error::{Error, Result};
pub use fs::write_if_changed;
use ihash::{HashMap, HashMapExt, HashSet, HashSetExt};
pub use kv::{
  DEFAULT_MAX_LIMIT, Opt, Out, QueryCfg, UnboundedPolicy, compile_dir as compile_kv_dir,
  compile_mig_str as compile_kv_mig_str, compile_str as compile_kv_str,
};
pub use lock::{
  CountViewLock, IndexLock, LOCK_FORMAT_VER, ModuleLock, SchemaLock, TableLock,
  compute_layout_hash, load_lock, save_lock,
};
use module::{LoadedModules, ModuleSpec, SharedOwners, check_name, check_writes, load_spec_li};
pub use module::{Module, ModuleScope, RustPluginCfg};
pub use pg::PgCntSql;
use serde::Deserialize;
use sql::{ast::FnDecl, parse::ParsedBundle};

const CONFIG_FILE: &str = "base0_gen.nt";
const KV_LUA_FILE: &str = "kv_gen.lua";
const KV_MIG_LUA_FILE: &str = "kv_mig.lua";

#[derive(Default, Deserialize)]
#[serde(default, deny_unknown_fields)]
struct GenFileCfg {
  query: QueryFileCfg,
  modules: Vec<String>,
  out: OutFileCfg,
}

#[derive(Deserialize)]
#[serde(default, deny_unknown_fields)]
struct OutFileCfg {
  sql: String,
  site_db: String,
  base0_trait: String,
  base0_pg: String,
  base0_kv: String,
}

impl Default for OutFileCfg {
  fn default() -> Self {
    Self {
      sql: "sql".to_owned(),
      site_db: "site_db".to_owned(),
      base0_trait: "trait".to_owned(),
      base0_pg: "pg".to_owned(),
      base0_kv: "kv".to_owned(),
    }
  }
}

#[derive(Deserialize)]
#[serde(default, deny_unknown_fields)]
struct QueryFileCfg {
  max_limit: u32,
  unbounded: UnboundedPolicy,
}

impl Default for QueryFileCfg {
  #[inline]
  fn default() -> Self {
    Self {
      max_limit: DEFAULT_MAX_LIMIT,
      unbounded: UnboundedPolicy::default(),
    }
  }
}

struct LoadedGenCfg {
  query: QueryCfg,
  modules: Vec<String>,
  out: OutFileCfg,
}

fn default_modules() -> Vec<String> {
  vec!["mod/*".to_owned()]
}

fn load_gen_cfg(root: &Path) -> Result<LoadedGenCfg> {
  let path = root.join(CONFIG_FILE);
  if !path.is_file() {
    return Ok(LoadedGenCfg {
      query: QueryCfg::default(),
      modules: default_modules(),
      out: OutFileCfg::default(),
    });
  }
  let src = std_fs::read_to_string(&path)?;
  if src.lines().all(|l| {
    let t = l.trim();
    t.is_empty() || t.starts_with('#')
  }) {
    return Ok(LoadedGenCfg {
      query: QueryCfg::default(),
      modules: default_modules(),
      out: OutFileCfg::default(),
    });
  }
  let parsed: GenFileCfg =
    serde_nt::from_str(&src).map_err(|err| Error::Check(format!("{CONFIG_FILE}: {err}")))?;
  if parsed.query.max_limit == 0 {
    return Err(Error::Check(format!(
      "{CONFIG_FILE}: query.max_limit must be greater than 0"
    )));
  }
  for (field, val) in [
    ("out.sql", parsed.out.sql.as_str()),
    ("out.site_db", parsed.out.site_db.as_str()),
    ("out.base0_trait", parsed.out.base0_trait.as_str()),
    ("out.base0_pg", parsed.out.base0_pg.as_str()),
    ("out.base0_kv", parsed.out.base0_kv.as_str()),
  ] {
    if val.trim().is_empty() {
      return Err(Error::Check(format!(
        "{CONFIG_FILE}: {field} must not be empty"
      )));
    }
  }
  let modules = if parsed.modules.is_empty() {
    default_modules()
  } else {
    parsed.modules
  };
  Ok(LoadedGenCfg {
    query: QueryCfg {
      max_limit: parsed.query.max_limit,
      unbounded: parsed.query.unbounded,
    },
    modules,
    out: parsed.out,
  })
}

/// Scope target for `base0_gen mig`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum MigScope {
  Site,
  Site0,
  All,
}

/// Summary for one generated migration scope produced by [`mig_workspace`].
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct MigFileReport {
  pub scope: String,
  pub version: u32,
  pub sql_path: PathBuf,
  pub kv_path: PathBuf,
  pub lock_path: PathBuf,
  pub requires_shadow_swap: bool,
}

/// Summary returned by [`gen_all`] indicating which workspace files changed.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct GenReport {
  pub sql_changed: bool,
  pub site_db_changed: bool,
  pub trait_changed: bool,
  pub base0_pg_changed: bool,
  pub base0_kv_changed: bool,
  pub site_table_cnt: usize,
  pub site_fn_cnt: usize,
  pub base0_table_cnt: usize,
  pub base0_fn_cnt: usize,
}

/// Load `query` guardrail settings from `<root>/base0_gen.nt` if present.
pub fn load_query_cfg(root: &Path) -> Result<QueryCfg> {
  load_gen_cfg(root).map(|c| c.query)
}

/// Generate only the PG SQL constants crate file `sql/src/lib.rs` under `root`.
pub fn gen_pg(root: &Path) -> Result<bool> {
  let gen_cfg = load_gen_cfg(root)?;
  let ws = compile_workspace_bundle(root, &gen_cfg.modules, gen_cfg.query, &gen_cfg.out)?;
  let site_entry_li = build_plan_entries(
    &ws.site_loaded.fn_meta_li,
    &ws.site_bundle.fn_li,
    &ws.site_plan_li,
  );
  let site0_entry_li = build_plan_entries(
    &ws.site0_loaded.fn_meta_li,
    &ws.base0_bundle.fn_li,
    &ws.base0_plan_li,
  );
  pg::gen_with_plan_li(
    &ws.sql_dir,
    ws.up_meta,
    &pg::ScopePlan {
      loaded: &ws.site_loaded,
      catalog: &ws.site_catalog,
      entry_li: &site_entry_li,
    },
    &pg::ScopePlan {
      loaded: &ws.site0_loaded,
      catalog: &ws.base0_catalog,
      entry_li: &site0_entry_li,
    },
  )
}

/// Compile DDL and PG function source strings and emit materialized `_cnt_*` SQL + rewritten functions.
pub fn compile_pg_cnt_str(ddl_src: &str, fn_src: &str, cfg: &QueryCfg) -> Result<PgCntSql> {
  let mut bundle = ParsedBundle::default();
  bundle.add_str("ddl.sql", ddl_src)?;
  bundle.add_str("fn.sql", fn_src)?;
  let opt = Opt::new("pg_cnt", 1).with_query(*cfg);
  let (_, catalog, plan_li, _) = kv::compile_bundle_plan(&bundle, &opt, &[])?;
  let entry_li: Vec<pg::PlanEntry<'_>> = bundle
    .fn_li
    .iter()
    .zip(plan_li.iter())
    .map(|(decl, plan)| pg::PlanEntry {
      rel: decl.name.as_str(),
      decl,
      plan,
    })
    .collect();
  Ok(pg::emit_pg_cnt_sql(&catalog, &entry_li, &HashSet::new()))
}

struct CompiledWorkspace {
  sql_dir: PathBuf,
  out_cfg: OutFileCfg,
  up_meta: pg::UpMeta,
  site_bundle: ParsedBundle,
  site_loaded: LoadedModules,
  site_out: Out,
  site_catalog: Catalog,
  site_plan_li: Vec<FnPlan>,
  site_usage: kv::BundleUsage,
  base0_bundle: ParsedBundle,
  site0_loaded: LoadedModules,
  base0_out: Out,
  base0_catalog: Catalog,
  base0_plan_li: Vec<FnPlan>,
  base0_usage: kv::BundleUsage,
}

fn compile_workspace_bundle(
  root: &Path,
  module_pat_li: &[String],
  cfg: QueryCfg,
  out_cfg: &OutFileCfg,
) -> Result<CompiledWorkspace> {
  let sql_dir = root.join(&out_cfg.sql);
  let up_meta = pg::collect_up_meta(&sql_dir)?;
  let modules = Module::load_entries(root, module_pat_li)?;
  let sorted = modules.sorted_spec_li()?;
  let site_spec_li: Vec<&ModuleSpec> = sorted
    .iter()
    .copied()
    .filter(|s| s.scope == ModuleScope::Site)
    .collect();
  let site0_spec_li: Vec<&ModuleSpec> = sorted
    .iter()
    .copied()
    .filter(|s| s.scope == ModuleScope::Site0)
    .collect();

  let mut site_bundle = ParsedBundle::default();
  let site_loaded = load_spec_li(
    &site_spec_li,
    &mut site_bundle,
    &SharedOwners::default(),
    true,
    true,
  )?;
  let mut base0_bundle = ParsedBundle {
    table_li: site_bundle.table_li.clone(),
    seq_li: site_bundle.seq_li.clone(),
    index_li: site_bundle.index_li.clone(),
    fn_li: Vec::new(),
  };
  let site0_loaded = load_spec_li(
    &site0_spec_li,
    &mut base0_bundle,
    &SharedOwners {
      table: Some(&site_loaded.table_owner),
      seq: Some(&site_loaded.seq_owner),
      domain: Some(&site_loaded.domain_owner),
    },
    false,
    true,
  )?;

  check_name(site_bundle.fn_li.iter().chain(&base0_bundle.fn_li))?;

  let (site_out, site_catalog, site_plan_li, site_usage) = kv::compile_bundle_plan(
    &site_bundle,
    &Opt::new("site_db", up_meta.site_ver)
      .with_lua_include(KV_LUA_FILE)
      .with_query(cfg),
    &[],
  )?;
  check_writes(
    &site_spec_li,
    &site_loaded.table_owner,
    &site_loaded.fn_meta_li,
    &site_plan_li,
  )?;

  let (base0_out, base0_catalog, base0_plan_li, base0_usage) = kv::compile_bundle_plan(
    &base0_bundle,
    &Opt::new("base0", up_meta.site0_ver)
      .with_lua_include(KV_LUA_FILE)
      .with_query(cfg),
    &site_catalog.count_view_li,
  )?;
  check_writes(
    &site0_spec_li,
    &site0_loaded.table_owner,
    &site0_loaded.fn_meta_li,
    &base0_plan_li,
  )?;

  Ok(CompiledWorkspace {
    sql_dir,
    out_cfg: OutFileCfg {
      sql: out_cfg.sql.clone(),
      site_db: out_cfg.site_db.clone(),
      base0_trait: out_cfg.base0_trait.clone(),
      base0_pg: out_cfg.base0_pg.clone(),
      base0_kv: out_cfg.base0_kv.clone(),
    },
    up_meta,
    site_bundle,
    site_loaded,
    site_out,
    site_catalog,
    site_plan_li,
    site_usage,
    base0_bundle,
    site0_loaded,
    base0_out,
    base0_catalog,
    base0_plan_li,
    base0_usage,
  })
}

fn build_plan_entries<'a>(
  meta_li: &'a [module::FnMeta],
  fn_li: &'a [FnDecl],
  plan_li: &'a [FnPlan],
) -> Vec<pg::PlanEntry<'a>> {
  meta_li
    .iter()
    .zip(fn_li.iter())
    .zip(plan_li.iter())
    .map(|((meta, decl), plan)| pg::PlanEntry {
      rel: meta.rel.as_str(),
      decl,
      plan,
    })
    .collect()
}

/// Parse `mod/` once using `base0_gen.nt` (or defaults) and update generated files.
pub fn gen_all(root: &Path) -> Result<GenReport> {
  let gen_cfg = load_gen_cfg(root)?;
  gen_all_with_gen_cfg(root, &gen_cfg.modules, gen_cfg.query, &gen_cfg.out)
}

/// Parse `mod/` once with explicit [`QueryCfg`] and update generated files when changed.
pub fn gen_all_with_cfg(root: &Path, cfg: QueryCfg) -> Result<GenReport> {
  let gen_cfg = load_gen_cfg(root)?;
  gen_all_with_gen_cfg(root, &gen_cfg.modules, cfg, &gen_cfg.out)
}

fn gen_all_with_gen_cfg(
  root: &Path,
  module_pat_li: &[String],
  cfg: QueryCfg,
  out_cfg: &OutFileCfg,
) -> Result<GenReport> {
  let ws = compile_workspace_bundle(root, module_pat_li, cfg, out_cfg)?;
  let site_ver = ws.up_meta.site_ver;
  let site0_ver = ws.up_meta.site0_ver;
  let site_lock_path = ws.sql_dir.join("lock/site.lock.nt");
  let site0_lock_path = ws.sql_dir.join("lock/site0.lock.nt");
  let mut site_lock = lock::build_lock("site", site_ver, &ws.site_catalog, &ws.site_usage);
  site_lock.modules = ws.site_loaded.mod_lock_li.clone();
  let site_tbl_set: HashSet<&str> = ws
    .site_catalog
    .table_map
    .keys()
    .map(String::as_str)
    .collect();
  let site_view_set: HashSet<&str> = ws
    .site_catalog
    .count_view_li
    .iter()
    .map(|v| v.name.as_str())
    .collect();
  let mut site0_lock = lock::build_lock_filtered(
    "site0",
    site0_ver,
    &ws.base0_catalog,
    &ws.base0_usage,
    &site_tbl_set,
    &site_view_set,
    Some(&ws.site_usage),
  );
  site0_lock.modules = ws.site0_loaded.mod_lock_li.clone();

  for (path, next) in [
    (&site_lock_path, &site_lock),
    (&site0_lock_path, &site0_lock),
  ] {
    if let Some(prev) = load_lock(path)?
      && prev.layout_hash != next.layout_hash
      && prev.version == next.version
    {
      return Err(Error::Check(format!(
        "schema layout changed for `{}` (ver={}, {} -> {}); run `base0_gen diff` to inspect and `base0_gen mig <name>` to generate migration files",
        next.scope, next.version, prev.layout_hash, next.layout_hash
      )));
    }
  }
  save_lock(&site_lock_path, &site_lock)?;
  save_lock(&site0_lock_path, &site0_lock)?;

  let site_entry_li = build_plan_entries(
    &ws.site_loaded.fn_meta_li,
    &ws.site_bundle.fn_li,
    &ws.site_plan_li,
  );
  let site0_entry_li = build_plan_entries(
    &ws.site0_loaded.fn_meta_li,
    &ws.base0_bundle.fn_li,
    &ws.base0_plan_li,
  );
  let sql_changed = pg::gen_with_plan_li(
    &ws.sql_dir,
    ws.up_meta,
    &pg::ScopePlan {
      loaded: &ws.site_loaded,
      catalog: &ws.site_catalog,
      entry_li: &site_entry_li,
    },
    &pg::ScopePlan {
      loaded: &ws.site0_loaded,
      catalog: &ws.base0_catalog,
      entry_li: &site0_entry_li,
    },
  )?;

  let mut ext_plugin_map = HashMap::with_capacity(ws.site_loaded.fn_meta_li.len());
  for meta in &ws.site_loaded.fn_meta_li {
    if let Some(rcfg) = &meta.rust {
      ext_plugin_map.insert(meta.domain.as_str(), rcfg);
    }
  }
  let site_domain_fn_li: Vec<(&str, &FnPlan)> = ws
    .site_loaded
    .fn_meta_li
    .iter()
    .zip(ws.site_plan_li.iter())
    .map(|(meta, plan)| (meta.domain.as_str(), plan))
    .collect();
  let mut plugin_changed = false;
  for plugin in &ws.site_loaded.plugin_li {
    let code = raw::emit_plugin_trait_rs(
      &ws.site_catalog,
      &site_domain_fn_li[plugin.range.clone()],
      &plugin.module,
    );
    plugin_changed |= write_if_changed(&plugin.path, &code)?;
  }
  let (site_mig_lua, base0_mig_lua) = {
    let empty_excl = HashSet::new();
    let s_mig = kv::emit_mig_lua_lib(
      "site_db_mig",
      "s_mig",
      &ws.site_catalog,
      &ws.site_usage,
      &empty_excl,
      &empty_excl,
      None,
    );
    let b_mig = kv::emit_mig_lua_lib(
      "base0_mig",
      "b_mig",
      &ws.base0_catalog,
      &ws.base0_usage,
      &site_tbl_set,
      &site_view_set,
      Some(&ws.site_usage),
    );
    (s_mig, b_mig)
  };
  let site_raw_rs = raw::emit_site_raw_rs(
    &ws.site_catalog,
    &site_domain_fn_li,
    &raw::SiteRawOpt {
      ext_plugin_map: &ext_plugin_map,
      site_ver,
      layout_hash: &site_lock.layout_hash,
      lua_code: &ws.site_out.lua,
      lua_include: KV_LUA_FILE,
      mig_lib: Some(("site_db_mig", KV_MIG_LUA_FILE)),
    },
  );
  let site0_trait_rs = raw::emit_site0_trait_rs(&ws.base0_catalog, &ws.base0_plan_li);
  let site0_pg_rs = raw::emit_site0_pg_rs(&ws.base0_catalog, &ws.base0_plan_li);
  let base0_kv_rs = raw::emit_site0_kv_rs(
    &ws.base0_catalog,
    &ws.base0_plan_li,
    site0_ver,
    &site0_lock.layout_hash,
    &ws.base0_out.lua,
    KV_LUA_FILE,
    Some(("base0_mig", KV_MIG_LUA_FILE)),
  );

  let site_db_src = root.join(&ws.out_cfg.site_db).join("src");
  let site_lua_changed = write_if_changed(&site_db_src.join(KV_LUA_FILE), &ws.site_out.lua)?;
  let site_mig_lua_changed = write_if_changed(&site_db_src.join(KV_MIG_LUA_FILE), &site_mig_lua)?;
  let site_rs_changed = write_if_changed(&site_db_src.join("raw_gen.rs"), &site_raw_rs)?;
  let trait_changed = write_if_changed(
    &root
      .join(&ws.out_cfg.base0_trait)
      .join("src/site0_raw_gen.rs"),
    &site0_trait_rs,
  )?;
  let base0_pg_changed = write_if_changed(
    &root.join(&ws.out_cfg.base0_pg).join("src/raw_gen.rs"),
    &site0_pg_rs,
  )?;
  let base0_kv_src = root.join(&ws.out_cfg.base0_kv).join("src");
  let base0_lua_changed = write_if_changed(&base0_kv_src.join(KV_LUA_FILE), &ws.base0_out.lua)?;
  let base0_mig_lua_changed =
    write_if_changed(&base0_kv_src.join(KV_MIG_LUA_FILE), &base0_mig_lua)?;
  let base0_rs_changed = write_if_changed(&base0_kv_src.join("kv_gen.rs"), &base0_kv_rs)?;

  Ok(GenReport {
    sql_changed,
    site_db_changed: plugin_changed || site_lua_changed || site_mig_lua_changed || site_rs_changed,
    trait_changed,
    base0_pg_changed,
    base0_kv_changed: base0_lua_changed || base0_mig_lua_changed || base0_rs_changed,
    site_table_cnt: ws.site_out.table_cnt,
    site_fn_cnt: ws.site_out.fn_cnt,
    base0_table_cnt: ws.base0_out.table_cnt,
    base0_fn_cnt: ws.base0_out.fn_cnt,
  })
}

/// Compare current workspace schema layout against `<sql>/lock/{site,site0}.lock.nt`.
pub fn diff_workspace(root: &Path, rename_li: &[ColRename]) -> Result<Vec<SchemaDiff>> {
  let gen_cfg = load_gen_cfg(root)?;
  let ws = compile_workspace_bundle(root, &gen_cfg.modules, gen_cfg.query, &gen_cfg.out)?;
  let site_tbl_set: HashSet<&str> = ws
    .site_catalog
    .table_map
    .keys()
    .map(String::as_str)
    .collect();
  let site_view_set: HashSet<&str> = ws
    .site_catalog
    .count_view_li
    .iter()
    .map(|v| v.name.as_str())
    .collect();
  let empty = HashSet::new();

  let mut out = Vec::with_capacity(2);
  let mut matched_table_set: HashSet<String> = HashSet::new();
  for (scope, ver, mod_li, catalog, usage, excl_tbl, excl_view, excl_usage) in [
    (
      "site",
      ws.up_meta.site_ver,
      &ws.site_loaded.mod_lock_li,
      &ws.site_catalog,
      &ws.site_usage,
      &empty,
      &empty,
      None,
    ),
    (
      "site0",
      ws.up_meta.site0_ver,
      &ws.site0_loaded.mod_lock_li,
      &ws.base0_catalog,
      &ws.base0_usage,
      &site_tbl_set,
      &site_view_set,
      Some(&ws.site_usage),
    ),
  ] {
    let lock_path = ws.sql_dir.join(format!("lock/{scope}.lock.nt"));
    let mut next =
      lock::build_lock_filtered(scope, ver, catalog, usage, excl_tbl, excl_view, excl_usage);
    next.modules.clone_from(mod_li);
    let prev = load_lock(&lock_path)?.unwrap_or_else(|| SchemaLock {
      format: LOCK_FORMAT_VER,
      scope: scope.to_owned(),
      version: ver,
      layout_hash: String::new(),
      modules: Vec::new(),
      tables: Vec::new(),
      shared_pk_zsets: Vec::new(),
      indexes: Vec::new(),
      count_views: Vec::new(),
    });
    let tbl_set: HashSet<&str> = prev
      .tables
      .iter()
      .map(|t| t.name.as_str())
      .chain(next.tables.iter().map(|t| t.name.as_str()))
      .collect();
    let scoped_rename_li: Vec<ColRename> = rename_li
      .iter()
      .filter(|r| tbl_set.contains(r.table.as_str()))
      .cloned()
      .collect();
    for r in &scoped_rename_li {
      matched_table_set.insert(r.table.clone());
    }
    out.push(diff_locks(&prev, &next, &scoped_rename_li)?);
  }
  for r in rename_li {
    if !matched_table_set.contains(&r.table) {
      return Err(Error::Check(format!(
        "invalid --rename {}.{}: table `{}` not found in lock or current schema",
        r.table, r.old, r.table
      )));
    }
  }
  Ok(out)
}

/// Generate next PG `.sql` + Valkey `.kv.nt` migration files and update `sql/lock/*.lock.nt`.
pub fn mig_workspace(
  root: &Path,
  name: &str,
  scope: MigScope,
  renames: &[ColRename],
  force: bool,
) -> Result<Vec<MigFileReport>> {
  if name.is_empty()
    || !name
      .bytes()
      .all(|b| b.is_ascii_alphanumeric() || b == b'_' || b == b'-')
  {
    return Err(Error::Check(format!(
      "invalid migration name `{name}` (use ASCII alphanumeric, `_`, `-`)"
    )));
  }
  let gen_cfg = load_gen_cfg(root)?;
  let ws = compile_workspace_bundle(root, &gen_cfg.modules, gen_cfg.query, &gen_cfg.out)?;
  let site_entry_li = build_plan_entries(
    &ws.site_loaded.fn_meta_li,
    &ws.site_bundle.fn_li,
    &ws.site_plan_li,
  );
  let site0_entry_li = build_plan_entries(
    &ws.site0_loaded.fn_meta_li,
    &ws.base0_bundle.fn_li,
    &ws.base0_plan_li,
  );
  let site_view_specs: HashSet<CountViewSpec> = ws
    .site_catalog
    .count_view_li
    .iter()
    .map(CountViewDef::spec)
    .collect();

  let site_tbl_set: HashSet<&str> = ws
    .site_catalog
    .table_map
    .keys()
    .map(String::as_str)
    .collect();
  let site_view_names: HashSet<&str> = ws
    .site_catalog
    .count_view_li
    .iter()
    .map(|v| v.name.as_str())
    .collect();
  let empty_set = HashSet::new();

  let run_site = matches!(scope, MigScope::Site | MigScope::All);
  let run_site0 = matches!(scope, MigScope::Site0 | MigScope::All);
  if !renames.is_empty() {
    let mut known_tables: HashSet<String> = HashSet::new();
    let mut collect_known = |sc: &str, catalog: &Catalog, excl_tbl: &HashSet<&str>| -> Result<()> {
      let lock_path = ws.sql_dir.join(format!("lock/{sc}.lock.nt"));
      if let Some(prev) = load_lock(&lock_path)? {
        for t in prev.tables {
          known_tables.insert(t.name);
        }
      }
      for t in catalog.table_map.keys() {
        if !excl_tbl.contains(t.as_str()) {
          known_tables.insert(t.clone());
        }
      }
      Ok(())
    };
    if run_site {
      collect_known("site", &ws.site_catalog, &empty_set)?;
    }
    if run_site0 {
      collect_known("site0", &ws.base0_catalog, &site_tbl_set)?;
    }
    for r in renames {
      if !known_tables.contains(&r.table) {
        return Err(Error::Check(format!(
          "invalid --rename {}.{}: table `{}` not found in lock or current schema",
          r.table, r.old, r.table
        )));
      }
    }
  }
  let site_view_name_li: Vec<&str> = site_view_names.iter().copied().collect();
  let site_lock_prev = load_lock(&ws.sql_dir.join("lock/site.lock.nt"))?;
  let prev_site_tbl_li: Vec<TableLock> = site_lock_prev.map(|l| l.tables).unwrap_or_default();

  struct PendingMig {
    sql_path: PathBuf,
    pg_sql: String,
    kv_path: PathBuf,
    kv_nt: String,
    lock_path: PathBuf,
    next: SchemaLock,
    report: MigFileReport,
  }
  enum PendingAction {
    SaveInitLock(PathBuf, SchemaLock),
    WriteMig(PendingMig),
  }

  let mut pending = Vec::with_capacity(2);
  let mut handle_scope = |sc: &str,
                          cur_ver: u32,
                          mod_li: &[ModuleLock],
                          catalog: &Catalog,
                          usage: &kv::BundleUsage,
                          entries: &[pg::PlanEntry<'_>],
                          excl_tbl: &HashSet<&str>,
                          excl_view_names: &HashSet<&str>,
                          excl_usage: Option<&kv::BundleUsage>,
                          base_skip: Option<&HashSet<CountViewSpec>>|
   -> Result<()> {
    let lock_path = ws.sql_dir.join(format!("lock/{sc}.lock.nt"));
    let Some(prev) = load_lock(&lock_path)? else {
      let mut next = lock::build_lock_filtered(
        sc,
        cur_ver,
        catalog,
        usage,
        excl_tbl,
        excl_view_names,
        excl_usage,
      );
      next.modules = mod_li.to_vec();
      pending.push(PendingAction::SaveInitLock(lock_path, next));
      return Ok(());
    };
    let next_ver = prev.version.max(cur_ver) + 1;
    let mut next = lock::build_lock_filtered(
      sc,
      next_ver,
      catalog,
      usage,
      excl_tbl,
      excl_view_names,
      excl_usage,
    );
    next.modules = mod_li.to_vec();
    let tbl_set: HashSet<&str> = prev
      .tables
      .iter()
      .map(|t| t.name.as_str())
      .chain(next.tables.iter().map(|t| t.name.as_str()))
      .collect();
    let scoped_renames: Vec<ColRename> = renames
      .iter()
      .filter(|r| tbl_set.contains(r.table.as_str()))
      .cloned()
      .collect();
    let diff = diff_locks(&prev, &next, &scoped_renames)?;
    if diff.is_empty() && !force {
      return Ok(());
    }

    let rebuild_names: HashSet<&str> = diff
      .rebuild_count_views
      .iter()
      .map(|v| v.name.as_str())
      .collect();
    let mut skip_views: HashSet<CountViewSpec> = HashSet::new();
    for v in &catalog.count_view_li {
      if !rebuild_names.contains(v.name.as_str())
        || base_skip.is_some_and(|bs| bs.contains(&v.spec()))
      {
        skip_views.insert(v.spec());
      }
    }
    let pg_cnt = pg::emit_pg_cnt_sql(catalog, entries, &skip_views);
    let pg_ctx = if sc == "site0" {
      PgMigCtx {
        pg_cnt_ddl: &pg_cnt.ddl,
        extra_prev_tbl_li: &prev_site_tbl_li,
        skip_drop_view_li: &site_view_name_li,
      }
    } else {
      PgMigCtx {
        pg_cnt_ddl: &pg_cnt.ddl,
        ..Default::default()
      }
    };
    let pg_sql = diff::emit_pg_mig_sql(name, next_ver, &prev, &diff, &next, &pg_ctx);
    let kv_plan = diff.to_kv_mig_plan(next_ver);
    let kv_nt = diff::emit_kv_mig_nt(&kv_plan)?;

    let sql_path = ws.sql_dir.join(format!("up/{sc}/{next_ver}_{name}.sql"));
    let kv_path = ws.sql_dir.join(format!("up/{sc}/{next_ver}_{name}.kv.nt"));
    pending.push(PendingAction::WriteMig(PendingMig {
      sql_path: sql_path.clone(),
      pg_sql,
      kv_path: kv_path.clone(),
      kv_nt,
      lock_path: lock_path.clone(),
      next,
      report: MigFileReport {
        scope: sc.to_owned(),
        version: next_ver,
        sql_path,
        kv_path,
        lock_path,
        requires_shadow_swap: diff.requires_shadow_swap(),
      },
    }));
    Ok(())
  };

  if run_site {
    handle_scope(
      "site",
      ws.up_meta.site_ver,
      &ws.site_loaded.mod_lock_li,
      &ws.site_catalog,
      &ws.site_usage,
      &site_entry_li,
      &empty_set,
      &empty_set,
      None,
      None,
    )?;
  }
  if run_site0 {
    handle_scope(
      "site0",
      ws.up_meta.site0_ver,
      &ws.site0_loaded.mod_lock_li,
      &ws.base0_catalog,
      &ws.base0_usage,
      &site0_entry_li,
      &site_tbl_set,
      &site_view_names,
      Some(&ws.site_usage),
      Some(&site_view_specs),
    )?;
  }

  let mut reports = Vec::with_capacity(pending.len());
  for action in pending {
    match action {
      PendingAction::SaveInitLock(lock_path, next) => {
        save_lock(&lock_path, &next)?;
      }
      PendingAction::WriteMig(mig) => {
        write_if_changed(&mig.sql_path, &mig.pg_sql)?;
        write_if_changed(&mig.kv_path, &mig.kv_nt)?;
        save_lock(&mig.lock_path, &mig.next)?;
        reports.push(mig.report);
      }
    }
  }
  Ok(reports)
}
