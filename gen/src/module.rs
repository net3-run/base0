//! A module owns its DDL, function tree, and `mod.nt` manifest with strict naming prefixes.
use std::{
  cmp::Reverse,
  collections::BinaryHeap,
  fs,
  ops::Range,
  path::{Path, PathBuf},
};

use ihash::{HashMap, HashMapExt, HashSet, HashSetExt};
use serde::Deserialize;

use crate::{
  Error, Opt, Out, Result,
  fs::{abs_clean, walk_sql},
  kv::{
    self,
    plan::{BoundInsertSource, BoundStmt, FnPlan, TableStep},
  },
  lock::{ModuleLock, fnv1a_hex},
  raw,
  sql::{
    ast::{Expr, FnDecl},
    check_fn_path,
    parse::{ParsedBundle, single_fn},
  },
  trigger::{Trigger, protect},
};

const MANIFEST_FILE: &str = "mod.nt";

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum ModuleScope {
  #[default]
  Site,
  Site0,
}

#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct RustPluginCfg {
  #[serde(rename = "crate")]
  pub crate_name: String,
  pub trait_mod: String,
  /// Only a module that opts in lets the host write its generated contract.
  #[serde(default)]
  pub generate: bool,
}

#[derive(Debug, Default, Clone, Deserialize)]
#[serde(default, deny_unknown_fields)]
struct ModManifest {
  name: Option<String>,
  scope: ModuleScope,
  depends: Vec<String>,
  writes: Vec<String>,
  permanent: Vec<String>,
  rust: Option<RustPluginCfg>,
}

#[derive(Debug, Clone)]
pub struct ModuleSpec {
  pub name: String,
  pub scope: ModuleScope,
  pub dir: PathBuf,
  pub ddl_dir: Option<PathBuf>,
  pub fn_dir: Option<PathBuf>,
  pub depends: Vec<String>,
  pub writes: Vec<String>,
  pub permanent: Vec<String>,
  pub rust: Option<RustPluginCfg>,
}

#[derive(Default, Debug, Clone)]
pub struct Module {
  pub spec_li: Vec<ModuleSpec>,
  seen_dir_set: HashSet<PathBuf>,
}

pub(crate) struct DdlSourceFile {
  pub module: String,
  pub sql: String,
}

pub(crate) struct FnMeta {
  pub module: String,
  pub domain: String,
  pub rel: String,
  pub src: String,
  pub rust: Option<RustPluginCfg>,
}

pub(crate) struct PluginOutput {
  pub path: PathBuf,
  pub module: String,
  pub range: Range<usize>,
}

#[derive(Default)]
pub(crate) struct LoadedModules {
  pub plugin_li: Vec<PluginOutput>,
  pub ddl_li: Vec<DdlSourceFile>,
  pub trigger_sql: String,
  pub fn_meta_li: Vec<FnMeta>,
  pub mod_lock_li: Vec<ModuleLock>,
  pub table_owner: HashMap<String, String>,
  pub seq_owner: HashMap<String, String>,
  pub domain_owner: HashMap<String, String>,
}

#[inline]
pub(crate) fn has_prefix(ident: &str, pfx: &str) -> bool {
  ident == pfx || (ident.starts_with(pfx) && ident.as_bytes().get(pfx.len()) == Some(&b'_'))
}

pub(crate) fn check_ident(val: &str, kind: &str, src: &Path) -> Result<()> {
  let bytes = val.as_bytes();
  if bytes.is_empty()
    || !bytes[0].is_ascii_lowercase()
    || bytes[bytes.len() - 1] == b'_'
    || !bytes
      .iter()
      .all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || *b == b'_')
    || val.contains("__")
  {
    return Err(Error::Check(format!(
      "invalid {kind} `{val}` in {} (expected lowercase snake_case identifier)",
      src.display()
    )));
  }
  Ok(())
}

fn check_no_symlink(path: &Path) -> Result<()> {
  if path.is_symlink() {
    return Err(Error::Check(format!(
      "use a checkout (symlink not allowed): {}",
      path.display()
    )));
  }
  Ok(())
}

impl Module {
  /// Discover immediate module roots inside `scope_dir`. Never traverse arbitrary repository content.
  pub fn scan(scope_dir: &Path) -> Result<Self> {
    let mut out = Self::default();
    out.scan_into(scope_dir)?;
    Ok(out)
  }

  fn scan_into(&mut self, scope_dir: &Path) -> Result<()> {
    if !scope_dir.try_exists()? {
      return Ok(());
    }
    check_no_symlink(scope_dir)?;
    let mut dir_li = Vec::new();
    for entry in fs::read_dir(scope_dir)? {
      let entry = entry?;
      if entry.file_name().as_encoded_bytes().starts_with(b".") {
        continue;
      }
      let ty = entry.file_type()?;
      if ty.is_symlink() {
        return Err(Error::Check(format!(
          "use a checkout for {}",
          entry.path().display()
        )));
      }
      if ty.is_dir() {
        dir_li.push(entry.path());
      }
    }
    dir_li.sort();
    for dir in dir_li {
      self.add(&dir)?;
    }
    Ok(())
  }

  /// Resolve module globs (`mod/*`) and explicit checkout paths (`../ext_cms`) from `base0_gen.nt`.
  pub fn load_entries(root: &Path, entry_li: &[String]) -> Result<Self> {
    let mut out = Self::default();
    for pat in entry_li {
      let pat = pat.trim();
      if pat.is_empty() {
        return Err(Error::Check(
          "empty module entry in base0_gen.nt".to_owned(),
        ));
      }
      if pat == "*" {
        out.scan_into(root)?;
      } else if let Some(prefix) = pat.strip_suffix("/*") {
        out.scan_into(&root.join(prefix))?;
      } else {
        out.add(&root.join(pat))?;
      }
    }
    Ok(out)
  }

  /// Resolve the configured module list, including checkouts outside the host directory.
  pub fn workspace(root: &Path) -> Result<Self> {
    Self::load_entries(root, &crate::load_gen_cfg(root)?.modules)
  }

  /// Return the actual DDL source path of each table without loading application functions.
  pub fn table_file_li(&self) -> Result<Vec<(String, PathBuf)>> {
    let mut bundle = ParsedBundle::default();
    load_spec_li(
      &self.sorted_spec_li()?,
      &mut bundle,
      &SharedOwners::default(),
      false,
      false,
    )?;
    Ok(
      bundle
        .table_li
        .into_iter()
        .map(|table| (table.name, PathBuf::from(table.file)))
        .collect(),
    )
  }

  /// Explicit roots also work for independently checked out modules (`<dir>/sql/{ddl,fn}` or `<dir>/{ddl,fn}`).
  pub fn add(&mut self, dir: &Path) -> Result<()> {
    check_no_symlink(dir)?;
    if !dir.is_dir() {
      return Err(Error::Check(format!(
        "module directory not found: {}",
        dir.display()
      )));
    }
    let clean = abs_clean(dir);
    if !self.seen_dir_set.insert(clean) {
      return Ok(());
    }

    let manifest_path = dir.join(MANIFEST_FILE);
    check_no_symlink(&manifest_path)?;
    let manifest = if manifest_path.is_file() {
      let raw = fs::read_to_string(&manifest_path)?;
      if raw.lines().all(|l| {
        let t = l.trim();
        t.is_empty() || t.starts_with('#')
      }) {
        ModManifest::default()
      } else {
        serde_nt::from_str(&raw)
          .map_err(|err| Error::Check(format!("invalid {}: {err}", manifest_path.display())))?
      }
    } else {
      ModManifest::default()
    };

    let name = match manifest.name {
      Some(n) => n,
      None => dir
        .file_name()
        .and_then(|s| s.to_str())
        .map(str::to_owned)
        .ok_or_else(|| Error::Check(format!("invalid module dir name: {}", dir.display())))?,
    };
    check_ident(&name, "module name", dir)?;
    for dep in &manifest.depends {
      check_ident(dep, "depends entry", &manifest_path)?;
    }
    for tbl in &manifest.writes {
      check_ident(tbl, "writes table", &manifest_path)?;
    }
    if let Some(rcfg) = &manifest.rust {
      if manifest.scope == ModuleScope::Site0 {
        return Err(Error::Check(format!(
          "`rust` plugin config in {} is only supported for `site` scope modules",
          manifest_path.display()
        )));
      }
      check_ident(&rcfg.crate_name, "rust.crate", &manifest_path)?;
      check_ident(&rcfg.trait_mod, "rust.trait_mod", &manifest_path)?;
    }

    let root_ddl = dir.join("ddl");
    let root_fn = dir.join("fn");
    let sub_sql = dir.join("sql");
    let sub_ddl = sub_sql.join("ddl");
    let sub_fn = sub_sql.join("fn");
    let root_trigger = dir.join("trigger");
    let sub_trigger = sub_sql.join("trigger");
    for p in [
      &root_ddl,
      &root_fn,
      &sub_sql,
      &sub_ddl,
      &sub_fn,
      &root_trigger,
      &sub_trigger,
    ] {
      check_no_symlink(p)?;
    }

    let has_root = root_ddl.is_dir() || root_fn.is_dir() || root_trigger.is_dir();
    let has_sub = sub_ddl.is_dir() || sub_fn.is_dir() || sub_trigger.is_dir();
    if has_root && has_sub {
      return Err(Error::Check(format!(
        "ambiguous module layout (both root and sql/ exist): {}",
        dir.display()
      )));
    }
    if !has_root && !has_sub {
      return Err(Error::Check(format!(
        "module {} has no ddl/ or fn/ (nor sql/ddl or sql/fn)",
        dir.display()
      )));
    }

    let (ddl, func) = if has_sub {
      (sub_ddl, sub_fn)
    } else {
      (root_ddl, root_fn)
    };
    self.spec_li.push(ModuleSpec {
      name,
      scope: manifest.scope,
      dir: dir.to_path_buf(),
      ddl_dir: ddl.is_dir().then_some(ddl),
      fn_dir: (func.is_dir() || func.with_file_name("trigger").is_dir()).then_some(func),
      depends: manifest.depends,
      writes: manifest.writes,
      permanent: manifest.permanent,
      rust: manifest.rust,
    });
    Ok(())
  }

  /// Validate dependency graph (no missing deps, no `site -> site0` deps, no cycles)
  /// and return modules in deterministic Kahn topological order.
  pub(crate) fn sorted_spec_li(&self) -> Result<Vec<&ModuleSpec>> {
    let mut by_name: HashMap<&str, usize> = HashMap::with_capacity(self.spec_li.len());
    for (idx, spec) in self.spec_li.iter().enumerate() {
      if let Some(&prev_idx) = by_name.get(spec.name.as_str()) {
        return Err(Error::Check(format!(
          "duplicate module `{}`: {} and {}",
          spec.name,
          self.spec_li[prev_idx].dir.display(),
          spec.dir.display()
        )));
      }
      by_name.insert(spec.name.as_str(), idx);
    }

    let n = self.spec_li.len();
    let mut indeg = vec![0usize; n];
    let mut adj: Vec<Vec<usize>> = vec![Vec::new(); n];

    for (idx, spec) in self.spec_li.iter().enumerate() {
      let mut seen_dep = HashSet::new();
      for dep in &spec.depends {
        if dep == &spec.name {
          return Err(Error::Check(format!(
            "module `{}` cannot depend on itself",
            spec.name
          )));
        }
        if !seen_dep.insert(dep.as_str()) {
          continue;
        }
        let Some(&dep_idx) = by_name.get(dep.as_str()) else {
          return Err(Error::Check(format!(
            "module `{}` depends on missing module `{dep}`",
            spec.name
          )));
        };
        let dep_spec = &self.spec_li[dep_idx];
        if spec.scope == ModuleScope::Site && dep_spec.scope == ModuleScope::Site0 {
          return Err(Error::Check(format!(
            "site module `{}` cannot depend on site0 module `{dep}`",
            spec.name
          )));
        }
        adj[dep_idx].push(idx);
        indeg[idx] += 1;
      }
    }

    let mut ready: BinaryHeap<Reverse<(&str, usize)>> = BinaryHeap::new();
    for (idx, &deg) in indeg.iter().enumerate() {
      if deg == 0 {
        ready.push(Reverse((self.spec_li[idx].name.as_str(), idx)));
      }
    }

    let mut order = Vec::with_capacity(n);
    while let Some(Reverse((_, u))) = ready.pop() {
      order.push(&self.spec_li[u]);
      for &v in &adj[u] {
        indeg[v] -= 1;
        if indeg[v] == 0 {
          ready.push(Reverse((self.spec_li[v].name.as_str(), v)));
        }
      }
    }

    if order.len() != n {
      let mut cyc: Vec<&str> = indeg
        .iter()
        .enumerate()
        .filter(|&(_, deg)| *deg > 0)
        .map(|(idx, _)| self.spec_li[idx].name.as_str())
        .collect();
      cyc.sort_unstable();
      return Err(Error::Check(format!(
        "cyclic module dependency involving: {}",
        cyc.join(", ")
      )));
    }
    Ok(order)
  }

  /// Compile all loaded modules together into one Lua Redis Function library and Rust binding.
  pub fn compile(&self, opt: &Opt) -> Result<Out> {
    let sorted = self.sorted_spec_li()?;
    let mut bundle = ParsedBundle::default();
    let loaded = load_spec_li(&sorted, &mut bundle, &SharedOwners::default(), true, true)?;
    check_name(bundle.fn_li.iter())?;
    let (out, _, plan_li, _) = kv::compile_bundle_plan(&bundle, opt, &[])?;
    check_writes(&sorted, &loaded.table_owner, &loaded.fn_meta_li, &plan_li)?;
    Ok(out)
  }

  /// Compile modules of `scope` (`Site` or `Site0`, giving `Site0` visibility over `Site` DDLs).
  pub fn compile_scope(&self, scope: ModuleScope, opt: &Opt) -> Result<Out> {
    let sorted = self.sorted_spec_li()?;
    let site_spec_li: Vec<&ModuleSpec> = sorted
      .iter()
      .copied()
      .filter(|s| s.scope == ModuleScope::Site)
      .collect();

    let mut site_bundle = ParsedBundle::default();
    let site_loaded = load_spec_li(
      &site_spec_li,
      &mut site_bundle,
      &SharedOwners::default(),
      true,
      true,
    )?;

    if scope == ModuleScope::Site {
      check_name(site_bundle.fn_li.iter())?;
      let (out, _, plan_li, _) = kv::compile_bundle_plan(&site_bundle, opt, &[])?;
      check_writes(
        &site_spec_li,
        &site_loaded.table_owner,
        &site_loaded.fn_meta_li,
        &plan_li,
      )?;
      return Ok(out);
    }

    let site0_spec_li: Vec<&ModuleSpec> = sorted
      .iter()
      .copied()
      .filter(|s| s.scope == ModuleScope::Site0)
      .collect();
    let (_, site_catalog, ..) = kv::compile_bundle_plan(&site_bundle, opt, &[])?;
    let mut base0_bundle = ParsedBundle {
      table_li: site_bundle.table_li,
      seq_li: site_bundle.seq_li,
      index_li: site_bundle.index_li,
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
    let (out, _, plan_li, _) =
      kv::compile_bundle_plan(&base0_bundle, opt, &site_catalog.count_view_li)?;
    check_writes(
      &site0_spec_li,
      &site0_loaded.table_owner,
      &site0_loaded.fn_meta_li,
      &plan_li,
    )?;
    Ok(out)
  }

  /// Compile one target plugin directory (with `dep_li` dependencies for schema resolution)
  /// into a standalone zero-driver `<domain>Raw` Rust trait module.
  pub fn compile_plugin_trait(target_dir: &Path, dep_li: &[&Path], opt: &Opt) -> Result<String> {
    let mut m = Self::default();
    for dep in dep_li {
      m.add(dep)?;
    }
    m.add(target_dir)?;
    let target_clean = abs_clean(target_dir);
    let sorted = m.sorted_spec_li()?;
    let target_spec = sorted
      .iter()
      .copied()
      .find(|s| abs_clean(&s.dir) == target_clean)
      .ok_or_else(|| Error::Check(format!("target plugin missing: {}", target_dir.display())))?;

    let mut bundle = ParsedBundle::default();
    let loaded = load_spec_li_filtered(
      &sorted,
      &mut bundle,
      &SharedOwners::default(),
      target_spec.scope == ModuleScope::Site,
      |s| s.name == target_spec.name,
    )?;
    check_name(bundle.fn_li.iter())?;
    let (_, catalog, plan_li, _) = kv::compile_bundle_plan(&bundle, opt, &[])?;
    check_writes(&sorted, &loaded.table_owner, &loaded.fn_meta_li, &plan_li)?;
    let domain_fn_li: Vec<(&str, &FnPlan)> = loaded
      .fn_meta_li
      .iter()
      .zip(plan_li.iter())
      .map(|(meta, plan)| (meta.domain.as_str(), plan))
      .collect();
    Ok(raw::emit_plugin_trait_rs(
      &catalog,
      &domain_fn_li,
      &target_spec.name,
    ))
  }
}

/// Pre-existing symbol ownership imported from an upstream scope (e.g. `site` into `site0`).
#[derive(Default)]
pub(crate) struct SharedOwners<'a> {
  pub table: Option<&'a HashMap<String, String>>,
  pub seq: Option<&'a HashMap<String, String>>,
  pub domain: Option<&'a HashMap<String, String>>,
}

pub(crate) fn load_spec_li(
  spec_li: &[&ModuleSpec],
  bundle: &mut ParsedBundle,
  shared: &SharedOwners<'_>,
  check_reserved_site: bool,
  load_fn: bool,
) -> Result<LoadedModules> {
  load_spec_li_filtered(spec_li, bundle, shared, check_reserved_site, |_| load_fn)
}

fn load_spec_li_filtered(
  spec_li: &[&ModuleSpec],
  bundle: &mut ParsedBundle,
  shared: &SharedOwners<'_>,
  check_reserved_site: bool,
  should_load_fn: impl Fn(&ModuleSpec) -> bool,
) -> Result<LoadedModules> {
  let mut loaded = LoadedModules::default();
  if let Some(prev) = shared.table {
    loaded.table_owner.clone_from(prev);
  }
  if let Some(prev) = shared.seq {
    loaded.seq_owner.clone_from(prev);
  }
  if let Some(prev) = shared.domain {
    loaded.domain_owner.clone_from(prev);
  }

  let mut idx_check_li: Vec<(String, usize, usize)> = Vec::with_capacity(spec_li.len());
  for spec in spec_li {
    let mut mod_ddl_buf = Vec::new();
    let table_start = bundle.table_li.len();
    let idx_start = bundle.index_li.len();
    if let Some(dir) = &spec.ddl_dir {
      for rel in walk_sql(dir)? {
        let path = dir.join(&rel);
        let src = fs::read_to_string(&path)?;
        let prev_tbl = bundle.table_li.len();
        let prev_seq = bundle.seq_li.len();
        let prev_idx = bundle.index_li.len();
        let prev_fn = bundle.fn_li.len();
        bundle.add_str(&path.to_string_lossy(), &src)?;
        if bundle.fn_li.len() != prev_fn {
          return Err(Error::Check(format!("function in DDL: {}", path.display())));
        }

        for tbl in &bundle.table_li[prev_tbl..] {
          if !has_prefix(&tbl.name, &spec.name) {
            return Err(Error::Check(format!(
              "table `{}` in module `{}` must match `{}` or start with `{}_`",
              tbl.name, spec.name, spec.name, spec.name
            )));
          }
          if let Some(old_mod) = loaded
            .table_owner
            .insert(tbl.name.clone(), spec.name.clone())
          {
            return Err(Error::Check(format!(
              "duplicate table `{}`: module `{old_mod}` and module `{}`",
              tbl.name, spec.name
            )));
          }
        }

        for seq in &bundle.seq_li[prev_seq..] {
          if !has_prefix(&seq.name, &spec.name) {
            return Err(Error::Check(format!(
              "{}:{}:{}: sequence `{}` in module `{}` must start with `{}_`",
              seq.file, seq.span.line, seq.span.col, seq.name, spec.name, spec.name
            )));
          }
          if let Some(old_mod) = loaded.seq_owner.insert(seq.name.clone(), spec.name.clone()) {
            return Err(Error::Check(format!(
              "duplicate sequence declaration `{}`: module `{old_mod}` and module `{}`",
              seq.name, spec.name
            )));
          }
        }

        for idx in &bundle.index_li[prev_idx..] {
          if !has_prefix(&idx.name, &spec.name) {
            return Err(Error::Check(format!(
              "index `{}` in module `{}` must start with `{}_`",
              idx.name, spec.name, spec.name
            )));
          }
        }

        mod_ddl_buf.extend_from_slice(src.as_bytes());
        mod_ddl_buf.push(b'\n');
        loaded.ddl_li.push(DdlSourceFile {
          module: spec.name.clone(),
          sql: src,
        });
      }
    }
    for name in &spec.permanent {
      check_ident(name, "permanent table", &spec.dir)?;
      let tbl = bundle.table_li[table_start..]
        .iter_mut()
        .find(|t| &t.name == name && !t.permanent)
        .ok_or_else(|| {
          Error::Check(format!(
            "unknown or duplicate permanent table {name} in {}",
            spec.name
          ))
        })?;
      tbl.permanent = true;
      protect(&mut loaded.trigger_sql, tbl)?;
    }
    let idx_end = bundle.index_li.len();
    if idx_end > idx_start {
      idx_check_li.push((spec.name.clone(), idx_start, idx_end));
    }
    loaded.mod_lock_li.push(ModuleLock {
      name: spec.name.clone(),
      ddl_hash: fnv1a_hex(&mod_ddl_buf),
    });
  }

  for (mod_name, start, end) in idx_check_li {
    for idx in &bundle.index_li[start..end] {
      if let Some(tbl_owner) = loaded.table_owner.get(&idx.table)
        && tbl_owner != &mod_name
      {
        return Err(Error::Check(format!(
          "index `{}` in module `{mod_name}` targets foreign table `{}` (owned by `{tbl_owner}`)",
          idx.name, idx.table
        )));
      }
    }
  }

  for spec in spec_li {
    if !should_load_fn(spec) {
      continue;
    }
    let Some(dir) = &spec.fn_dir else {
      continue;
    };
    let start = loaded.fn_meta_li.len();
    let trigger_dir = dir.with_file_name("trigger");
    let mut files = Vec::new();
    for (root, audited) in [(dir, false), (&trigger_dir, true)] {
      if root.is_dir() {
        for rel in walk_sql(root)? {
          files.push((rel, audited));
        }
      }
    }
    files.sort_unstable();
    for (rel, audited) in files {
      let path = if audited { &trigger_dir } else { dir }.join(&rel);
      let mut src = fs::read_to_string(&path)?;
      let mut decl = single_fn(&path.to_string_lossy(), &src)?;
      if audited {
        if !spec.depends.iter().any(|d| d == "audit") {
          return Err(Error::Check(format!("{} must depend on audit", spec.name)));
        }
        let trigger = Trigger::bind(&mut decl, &src)?;
        trigger.emit_pg(&mut src, &decl);
        decl.trigger = Some(trigger);
      }
      check_fn_path(&rel, &decl.name)?;
      if rel.split('/').count() != 2 {
        return Err(Error::Check(format!(
          "expected fn/<domain>/<op>.sql: {}",
          path.display()
        )));
      }
      let domain = rel.split('/').next().unwrap_or("");
      if !has_prefix(domain, &spec.name) {
        return Err(Error::Check(format!(
          "domain `{domain}` in module `{}` must match `{}` or start with `{}_`",
          spec.name, spec.name, spec.name
        )));
      }
      if check_reserved_site
        && spec.scope == ModuleScope::Site
        && matches!(domain, "site" | "pg" | "kv" | "any" | "raw")
      {
        return Err(Error::Check(format!("reserved site_db domain: {rel}")));
      }
      if let Some(old_mod) = loaded.domain_owner.get(domain) {
        if old_mod != &spec.name {
          return Err(Error::Check(format!(
            "domain `{domain}` is claimed by both module `{old_mod}` and module `{}`",
            spec.name
          )));
        }
      } else {
        loaded
          .domain_owner
          .insert(domain.to_owned(), spec.name.clone());
      }

      bundle.fn_li.push(decl);
      loaded.fn_meta_li.push(FnMeta {
        module: spec.name.clone(),
        domain: domain.to_owned(),
        rel,
        src,
        rust: spec.rust.clone(),
      });
    }
    if let Some(cfg) = &spec.rust
      && cfg.generate
    {
      let dir = spec.dir.join("src");
      check_no_symlink(&dir)?;
      let path = dir.join(format!("{}_gen.rs", cfg.trait_mod));
      check_no_symlink(&path)?;
      loaded.plugin_li.push(PluginOutput {
        path,
        module: spec.name.clone(),
        range: start..loaded.fn_meta_li.len(),
      });
    }
  }

  Ok(loaded)
}

// These functions bootstrap a site or maintain the audit trail itself.
// Match the module and every target, including writes nested inside CTEs.
fn unaudited(module: &str, cmd: &str, table: &str) -> bool {
  matches!(
    (module, cmd, table),
    ("audit", "audit_log_action_id", "audit_action")
      | ("audit", "audit_log_add", "audit_log" | "audit_action")
      | ("audit", "audit_log_purge_before", "audit_log")
      | ("mig", "mig_record", "mig")
      | ("site", "site_seed", "site")
      | ("fx", "fx_currency_seed", "fx_currency")
  )
}

/// Enforce command dispatch for audited bundles and explicit cross-module writes.
pub(crate) fn check_writes(
  spec_li: &[&ModuleSpec],
  table_owner: &HashMap<String, String>,
  fn_meta_li: &[FnMeta],
  plan_li: &[FnPlan],
) -> Result<()> {
  let mut allowed_map: HashMap<&str, HashSet<&str>> = HashMap::with_capacity(spec_li.len());
  for spec in spec_li {
    let mut set = HashSet::with_capacity(spec.writes.len());
    for tbl in &spec.writes {
      set.insert(tbl.as_str());
    }
    allowed_map.insert(spec.name.as_str(), set);
  }

  // The control bundle inherits site tables, but compiles only its own functions.
  let audited = table_owner
    .get("audit_log")
    .is_some_and(|owner| owner == "audit");
  let mut target_li = Vec::new();
  for (meta, plan) in fn_meta_li.iter().zip(plan_li.iter()) {
    target_li.clear();
    collect_stmt_write_tables(&plan.body, &mut target_li);
    if plan.trigger.is_some() {
      if target_li.is_empty()
        || target_li
          .iter()
          .any(|t| *t == "audit_log" || *t == "audit_action")
      {
        return Err(Error::Check(format!(
          "expected business writes in {}",
          plan.name
        )));
      }
      target_li.extend(["audit_log", "audit_action"]);
    } else if audited
      && let Some(tbl) = target_li
        .iter()
        .find(|tbl| !unaudited(&meta.module, &plan.name, tbl))
    {
      return Err(Error::Check(format!(
        "module `{}` function `{}` writes `{tbl}` outside trigger/; move the write to a private _apply handler",
        meta.module, plan.name
      )));
    }
    for tbl in &target_li {
      let Some(owner) = table_owner.get(*tbl) else {
        continue;
      };
      if owner == &meta.module {
        continue;
      }
      let ok = allowed_map
        .get(meta.module.as_str())
        .is_some_and(|set| set.contains(*tbl));
      if !ok {
        return Err(Error::Check(format!(
          "module `{}` function `{}` writes foreign table `{tbl}` (owned by `{owner}`); declare `{tbl}` in mod.nt `writes` to allow",
          meta.module, plan.name
        )));
      }
    }
  }
  Ok(())
}

fn collect_expr_write_tables<'a>(expr: &'a Expr<BoundStmt>, out: &mut Vec<&'a str>) {
  use crate::sql::ast::Expr;
  match expr {
    Expr::Subquery(sub) | Expr::Exists(sub) => collect_stmt_write_tables(sub, out),
    Expr::Cast { expr, .. }
    | Expr::Neg(expr)
    | Expr::Not(expr)
    | Expr::CountDistinct(expr)
    | Expr::IsNull { expr, .. } => collect_expr_write_tables(expr, out),
    Expr::Binary { lhs, rhs, .. } => {
      collect_expr_write_tables(lhs, out);
      collect_expr_write_tables(rhs, out);
    }
    Expr::Call { arg_li, .. } | Expr::Tuple(arg_li) => {
      for a in arg_li {
        collect_expr_write_tables(a, out);
      }
    }
    Expr::In { expr, list, .. } => {
      collect_expr_write_tables(expr, out);
      for item in list {
        collect_expr_write_tables(item, out);
      }
    }
    Expr::Int(_)
    | Expr::Str(_)
    | Expr::Bool(_)
    | Expr::Null
    | Expr::Param(_)
    | Expr::Col { .. }
    | Expr::NowEpoch => {}
  }
}

fn collect_step_li_write_tables<'a>(step_li: &'a [TableStep], out: &mut Vec<&'a str>) {
  for step in step_li {
    for pf in &step.post_filter_li {
      collect_expr_write_tables(pf, out);
    }
  }
}

fn collect_stmt_write_tables<'a>(stmt: &'a BoundStmt, out: &mut Vec<&'a str>) {
  match stmt {
    BoundStmt::With { cte_li, main } => {
      for cte in cte_li {
        collect_stmt_write_tables(&cte.stmt, out);
      }
      collect_stmt_write_tables(main, out);
    }
    BoundStmt::Insert(ins) => {
      out.push(ins.table.as_str());
      match &ins.source {
        BoundInsertSource::Values(val_li) => {
          for val in val_li {
            collect_expr_write_tables(val, out);
          }
        }
        BoundInsertSource::CteSelect { proj_li, .. } => {
          for val in proj_li {
            collect_expr_write_tables(val, out);
          }
        }
      }
      for item in &ins.returning_li {
        collect_expr_write_tables(&item.expr, out);
      }
    }
    BoundStmt::Update(upd) => {
      out.push(upd.table.as_str());
      for (_, val) in &upd.set_li {
        collect_expr_write_tables(val, out);
      }
      collect_step_li_write_tables(&upd.step_li, out);
    }
    BoundStmt::Delete(del) => {
      out.push(del.table.as_str());
      collect_step_li_write_tables(&del.step_li, out);
    }
    BoundStmt::Select(sel) => {
      for item in &sel.proj_li {
        collect_expr_write_tables(&item.expr, out);
      }
      for cf in &sel.const_filter_li {
        collect_expr_write_tables(cf, out);
      }
      collect_step_li_write_tables(&sel.step_li, out);
    }
  }
}

/// PostgreSQL installs both scopes in the control database. Reserve generated names too.
pub(crate) fn check_name<'a>(fn_li: impl Iterator<Item = &'a FnDecl>) -> Result<()> {
  let mut seen = HashMap::new();
  for decl in fn_li {
    let suffix_li: &[&str] = if decl.directive.stream {
      &["", "_first", "_next"]
    } else {
      &[""]
    };
    for suffix in suffix_li {
      let name = format!("{}{suffix}", decl.name);
      if name.len() > 63 {
        return Err(Error::Check(format!(
          "function name too long: {name} in {}",
          decl.file
        )));
      }
      if let Some(old) = seen.insert(name.clone(), decl.file.as_str()) {
        return Err(Error::Check(format!(
          "duplicate function {name}: {old} and {}",
          decl.file
        )));
      }
    }
  }
  Ok(())
}
