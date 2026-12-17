use ihash::{HashSet, HashSetExt};

use crate::{Error, lock::build_lock, trigger::check_layout};
pub(crate) mod lua;
mod lua_rt;
pub(crate) mod plan;
pub(crate) mod rust;
pub(crate) mod schema;

use std::{fs, path::Path};

pub(crate) use lua::{mig::emit_mig_lua_lib, usage::BundleUsage};
use plan::plan_fn;
use schema::Catalog;
use serde::{Deserialize, Serialize};

use crate::{
  Result,
  fs::walk_sql,
  sql::{check_fn_path, parse::ParsedBundle},
};

pub const DEFAULT_MAX_LIMIT: u32 = 1000;

/// Policy when a multi-row query omits `LIMIT`, `-- @bounded`, and `-- @stream`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum UnboundedPolicy {
  #[default]
  Error,
  Warn,
  Allow,
}

/// Query guardrail settings applied during planning and code generation.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct QueryCfg {
  pub max_limit: u32,
  pub unbounded: UnboundedPolicy,
}

impl Default for QueryCfg {
  #[inline]
  fn default() -> Self {
    Self {
      max_limit: DEFAULT_MAX_LIMIT,
      unbounded: UnboundedPolicy::default(),
    }
  }
}

/// Compilation options for generated Lua Redis Function library and Rust bindings.
#[derive(Debug, Clone)]
pub struct Opt {
  pub lib: String,
  pub ver: u32,
  pub lua_include: Option<String>,
  pub query: QueryCfg,
}

impl Default for Opt {
  #[inline]
  fn default() -> Self {
    Self {
      lib: String::new(),
      ver: 0,
      lua_include: None,
      query: QueryCfg::default(),
    }
  }
}

impl Opt {
  /// Create KV compilation options with library name `lib` and integer version `ver`.
  #[inline]
  pub fn new(lib: impl Into<String>, ver: u32) -> Self {
    Self {
      lib: lib.into(),
      ver,
      lua_include: None,
      query: QueryCfg::default(),
    }
  }

  /// Emit `include_str!(path)` in the generated Rust binding instead of inline Lua source.
  #[inline]
  pub fn with_lua_include(mut self, path: impl Into<String>) -> Self {
    self.lua_include = Some(path.into());
    self
  }

  /// Override query guardrail settings (`max_limit`, `unbounded`).
  #[inline]
  pub fn with_query(mut self, query: QueryCfg) -> Self {
    self.query = query;
    self
  }

  /// Override the default maximum allowed `LIMIT` value.
  #[inline]
  pub fn with_max_limit(mut self, max_limit: u32) -> Self {
    self.query.max_limit = max_limit;
    self
  }

  /// Override the policy applied when a multi-row query has no `LIMIT`, `-- @bounded`, or `-- @stream`.
  #[inline]
  pub fn with_unbounded(mut self, policy: UnboundedPolicy) -> Self {
    self.query.unbounded = policy;
    self
  }
}

/// Generated Redis Function Lua library and `hivk` Rust binding module.
#[derive(Debug, Clone)]
pub struct Out {
  pub lua: String,
  pub rust: String,
  pub table_cnt: usize,
  pub fn_cnt: usize,
}

/// Compile a pre-parsed [`ParsedBundle`] into Lua, `hivk` Rust bindings, catalog, planned functions, and usage masks.
pub(crate) fn compile_bundle_plan(
  bundle: &ParsedBundle,
  opt: &Opt,
  extra_view_li: &[plan::CountViewDef],
) -> Result<(Out, Catalog, Vec<plan::FnPlan>, BundleUsage)> {
  let mut catalog = Catalog::build(bundle)?;
  let mut fn_plan_li = Vec::with_capacity(bundle.fn_li.len());
  let mut seen_fn = HashSet::new();
  for decl in &bundle.fn_li {
    if !seen_fn.insert(decl.name.as_str()) {
      return Err(Error::plan(
        &decl.file,
        decl.span,
        format!("duplicate function declaration: {}", decl.name),
      ));
    }
    fn_plan_li.push(plan_fn(&catalog, decl, opt.query)?);
  }
  if fn_plan_li.iter().any(|f| f.trigger.is_some()) {
    check_layout(&catalog)?;
  }
  for plan in &fn_plan_li {
    if plan.trigger.is_some() {
      for suffix in ["_apply", "_trigger", "_audit"] {
        let reserved = format!("{}{suffix}", plan.name);
        if seen_fn.contains(reserved.as_str()) || catalog.table(&reserved).is_some() {
          return Err(Error::Check(format!("reserved audit name {reserved}")));
        }
      }
    }
  }
  plan::optimize_bundle(&mut catalog, &mut fn_plan_li, extra_view_li)?;

  let (lua, usage) = lua::emit_lua_lib(&opt.lib, &mut catalog, &fn_plan_li)?;
  let lock = build_lock(&opt.lib, opt.ver, &catalog, &usage);
  let rust = rust::emit_rust(
    &rust::KvConstSpec {
      lib: &opt.lib,
      ver: opt.ver,
      layout_hash: &lock.layout_hash,
      lua_code: &lua,
      lua_include: opt.lua_include.as_deref(),
      mig_lib: None,
    },
    &fn_plan_li,
  );

  let out = Out {
    lua,
    rust,
    table_cnt: catalog.table_map.len(),
    fn_cnt: fn_plan_li.len(),
  };
  Ok((out, catalog, fn_plan_li, usage))
}

/// Compile a pre-parsed [`ParsedBundle`] into Lua and `hivk` Rust bindings.
pub(crate) fn compile_bundle(bundle: &ParsedBundle, opt: &Opt) -> Result<Out> {
  compile_bundle_plan(bundle, opt, &[]).map(|(out, ..)| out)
}

/// Compile DDL and PostgreSQL function source strings into a maintenance/migration Lua library.
pub fn compile_mig_str(
  ddl_src: &str,
  fn_src: &str,
  lib_name: &str,
  fn_pfx: &str,
  opt: &Opt,
) -> Result<(String, crate::SchemaLock)> {
  let mut bundle = ParsedBundle::default();
  bundle.add_str("ddl.sql", ddl_src)?;
  bundle.add_str("fn.sql", fn_src)?;
  let (_, catalog, _, usage) = compile_bundle_plan(&bundle, opt, &[])?;
  let empty = HashSet::new();
  let lua = emit_mig_lua_lib(lib_name, fn_pfx, &catalog, &usage, &empty, &empty, None);
  let lock = build_lock(&opt.lib, opt.ver, &catalog, &usage);
  Ok((lua, lock))
}

/// Compile DDL and PostgreSQL function source strings directly.
pub fn compile_str(ddl_src: &str, fn_src: &str, opt: &Opt) -> Result<Out> {
  let mut bundle = ParsedBundle::default();
  bundle.add_str("ddl.sql", ddl_src)?;
  bundle.add_str("fn.sql", fn_src)?;
  compile_bundle(&bundle, opt)
}

pub(crate) fn load_sql_dir(bundle: &mut ParsedBundle, dir: &Path, check_fn: bool) -> Result<()> {
  let is_file = dir.is_file();
  for rel in walk_sql(dir)? {
    let path = if is_file {
      dir.to_path_buf()
    } else {
      dir.join(&rel)
    };
    let src = fs::read_to_string(&path)?;
    let prev_len = bundle.fn_li.len();
    bundle.add_str(&path.to_string_lossy(), &src)?;
    if check_fn && !is_file && bundle.fn_li.len() == prev_len + 1 {
      check_fn_path(&rel, &bundle.fn_li[prev_len].name)?;
    }
  }
  Ok(())
}

/// Recursively scan `ddl_dir_li` and `fn_dir_li` (sorted deterministically) and compile
/// into one Lua Redis Function library and one `hivk` binding file.
pub fn compile_dir(ddl_dir_li: &[&Path], fn_dir_li: &[&Path], opt: &Opt) -> Result<Out> {
  let mut bundle = ParsedBundle::default();
  for dir in ddl_dir_li {
    load_sql_dir(&mut bundle, dir, false)?;
  }
  for dir in fn_dir_li {
    load_sql_dir(&mut bundle, dir, true)?;
  }
  compile_bundle(&bundle, opt)
}
