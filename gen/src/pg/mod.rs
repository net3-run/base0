use crate::kv::plan::count::CountViewSpec;
mod cnt_sql;
mod render;
pub(crate) mod stream_sql;

use std::{fmt::Write, path::Path};

pub use cnt_sql::PgCntSql;
use ihash::{HashSet, HashSetExt};
use itoa::Buffer as ItoaBuf;

use crate::{
  Error, Result,
  fs::{const_name, group_of, list_sql, walk_sql, write_if_changed},
  kv::{
    plan::{CountViewDef, FnPlan},
    schema::Catalog,
  },
  module::{DdlSourceFile, FnMeta, LoadedModules},
  sql::{ast::FnDecl, parse::func::FnSig},
};

pub(crate) struct MigItem {
  pub ver: u32,
  pub inc: String,
  pub kv_inc: Option<String>,
}

pub(crate) struct ModItem {
  pub group: String,
  pub name: String,
  pub val: String,
  pub is_inc: bool,
}

pub(crate) struct UpMeta {
  pub up_site_li: Vec<MigItem>,
  pub up_site0_li: Vec<MigItem>,
  pub site_ver: u32,
  pub site0_ver: u32,
}

pub(crate) struct PlanEntry<'a> {
  pub rel: &'a str,
  pub decl: &'a FnDecl,
  pub plan: &'a FnPlan,
}

pub(crate) struct PgSpec {
  pub up_site_li: Vec<MigItem>,
  pub up_site0_li: Vec<MigItem>,
  pub ddl_site_li: Vec<String>,
  pub fn_site_li: Vec<String>,
  pub ddl_site0_li: Vec<String>,
  pub fn_site0_li: Vec<String>,
  pub pg_li: Vec<ModItem>,
  pub site_call_li: Vec<ModItem>,
  pub site0_li: Vec<ModItem>,
}

/// Collect PG migration lists and resolve `(site_ver, site0_ver)`.
pub(crate) fn collect_up_meta(sql_dir: &Path) -> Result<UpMeta> {
  let up_dir = sql_dir.join("up");
  let up_site_li = collect_up(&up_dir.join("site"), "../up/site/")?;
  let up_site0_li = collect_up(&up_dir.join("site0"), "../up/site0/")?;
  let site_ver = up_site_li.last().map_or(1, |m| m.ver);
  let site0_ver = up_site0_li.last().map_or(1, |m| m.ver);
  Ok(UpMeta {
    up_site_li,
    up_site0_li,
    site_ver,
    site0_ver,
  })
}

fn concat_ddl(li: &[DdlSourceFile]) -> String {
  let cap = li.iter().map(|d| d.sql.len() + 32).sum();
  let mut out = String::with_capacity(cap);
  for d in li {
    let _ = writeln!(out, "-- module: {}", d.module);
    out.push_str(d.sql.trim_end());
    out.push_str("\n\n");
  }
  out
}

fn concat_fn(li: &[FnMeta]) -> String {
  let cap = li.iter().map(|f| f.src.len() + 48).sum();
  let mut out = String::with_capacity(cap);
  for f in li {
    let _ = writeln!(out, "-- {}/{}", f.module, f.rel);
    out.push_str(f.src.trim_end());
    out.push_str("\n\n");
  }
  out
}

fn entry_li_to_call_li(stream_ddl: &mut String, entry_li: &[PlanEntry<'_>]) -> Vec<ModItem> {
  let mut call_li = Vec::with_capacity(entry_li.len());
  for entry in entry_li {
    let group = group_of(entry.rel).to_owned();
    let base_name = const_name(entry.rel);
    if let Some(stream) = &entry.plan.stream {
      let (first_sql, next_sql) = stream_sql::render_stream_sql(entry.decl, stream, stream_ddl);
      call_li.push(ModItem {
        group: group.clone(),
        name: format!("{base_name}_FIRST"),
        val: first_sql,
        is_inc: false,
      });
      call_li.push(ModItem {
        group,
        name: format!("{base_name}_NEXT"),
        val: next_sql,
        is_inc: false,
      });
    } else {
      call_li.push(ModItem {
        group,
        name: base_name,
        val: format_call_sql(&FnSig::from_decl(entry.decl)),
        is_inc: false,
      });
    }
  }
  call_li
}

/// Per-scope pre-planned metadata passed to PostgreSQL code generation.
pub(crate) struct ScopePlan<'a> {
  pub loaded: &'a LoadedModules,
  pub catalog: &'a Catalog,
  pub entry_li: &'a [PlanEntry<'a>],
}

/// Generate `sql/src/lib.rs` and `sql/gen/{site,site0}_{ddl,fn,cnt,stream}*.sql` using pre-planned AST metadata.
pub(crate) fn gen_with_plan_li(
  sql_dir: &Path,
  up_meta: UpMeta,
  site: &ScopePlan<'_>,
  site0: &ScopePlan<'_>,
) -> Result<bool> {
  let ddl_dir = sql_dir.join("ddl");
  let gen_dir = sql_dir.join("gen");

  let empty_skip = HashSet::new();
  let site_cnt = cnt_sql::emit_pg_cnt_sql(site.catalog, site.entry_li, &empty_skip);
  let site0_skip = site
    .catalog
    .count_view_li
    .iter()
    .map(CountViewDef::spec)
    .collect();
  let site0_cnt = cnt_sql::emit_pg_cnt_sql(site0.catalog, site0.entry_li, &site0_skip);

  let mut site_stream = String::new();
  let site_call_li = entry_li_to_call_li(&mut site_stream, site.entry_li);
  let mut site0_stream = String::new();
  let site0_li = entry_li_to_call_li(&mut site0_stream, site0.entry_li);

  let site_ddl_sql = concat_ddl(&site.loaded.ddl_li);
  let site_fn_sql = concat_fn(&site.loaded.fn_meta_li) + &site.loaded.trigger_sql;
  let site0_ddl_sql = concat_ddl(&site0.loaded.ddl_li);
  let site0_fn_sql = concat_fn(&site0.loaded.fn_meta_li) + &site0.loaded.trigger_sql;

  let c_s_ddl = write_if_changed(&gen_dir.join("site_ddl.sql"), &site_ddl_sql)?;
  let c_s_fn = write_if_changed(&gen_dir.join("site_fn.sql"), &site_fn_sql)?;
  let c_s0_ddl = write_if_changed(&gen_dir.join("site0_ddl.sql"), &site0_ddl_sql)?;
  let c_s0_fn = write_if_changed(&gen_dir.join("site0_fn.sql"), &site0_fn_sql)?;
  let c1 = write_if_changed(&gen_dir.join("site_cnt.sql"), &site_cnt.ddl)?;
  let c2 = write_if_changed(&gen_dir.join("site_cnt_fn.sql"), &site_cnt.fn_sql)?;
  let c3 = write_if_changed(&gen_dir.join("site0_cnt.sql"), &site0_cnt.ddl)?;
  let c4 = write_if_changed(&gen_dir.join("site0_cnt_fn.sql"), &site0_cnt.fn_sql)?;
  let c6 = write_if_changed(&gen_dir.join("site_stream.sql"), &site_stream)?;
  let c7 = write_if_changed(&gen_dir.join("site0_stream.sql"), &site0_stream)?;

  let mut ddl_site_li = Vec::new();
  if ddl_dir.join("ext.sql").is_file() {
    ddl_site_li.push("../ddl/ext.sql".to_owned());
  }
  ddl_site_li.push("../gen/site_ddl.sql".to_owned());
  ddl_site_li.push("../gen/site_cnt.sql".to_owned());

  let fn_site_li = vec![
    "../gen/site_fn.sql".to_owned(),
    "../gen/site_stream.sql".to_owned(),
    "../gen/site_cnt_fn.sql".to_owned(),
  ];

  let ddl_site0_li = vec![
    "../gen/site0_ddl.sql".to_owned(),
    "../gen/site0_cnt.sql".to_owned(),
  ];

  let fn_site0_li = vec![
    "../gen/site0_fn.sql".to_owned(),
    "../gen/site0_stream.sql".to_owned(),
    "../gen/site0_cnt_fn.sql".to_owned(),
  ];

  let pg_li = collect_inc(&sql_dir.join("pg"), "../pg/")?;

  let spec = PgSpec {
    up_site_li: up_meta.up_site_li,
    up_site0_li: up_meta.up_site0_li,
    ddl_site_li,
    fn_site_li,
    ddl_site0_li,
    fn_site0_li,
    pg_li,
    site_call_li,
    site0_li,
  };
  let rendered = render::render_sql_lib(&spec);
  let c5 = write_if_changed(&sql_dir.join("src/lib.rs"), &rendered)?;
  Ok(c_s_ddl || c_s_fn || c_s0_ddl || c_s0_fn || c1 || c2 || c3 || c4 || c5 || c6 || c7)
}

pub(crate) fn emit_pg_cnt_sql(
  catalog: &Catalog,
  entry_li: &[PlanEntry<'_>],
  skip_views: &HashSet<CountViewSpec>,
) -> PgCntSql {
  cnt_sql::emit_pg_cnt_sql(catalog, entry_li, skip_views)
}

fn collect_up(dir: &Path, inc_prefix: &str) -> Result<Vec<MigItem>> {
  let name_li = list_sql(dir)?;
  let mut out_li = Vec::with_capacity(name_li.len());
  for name in name_li {
    let Some((ver_str, _)) = name.split_once('_') else {
      return Err(Error::Check(format!(
        "migration file must start with <ver>_: {name}"
      )));
    };
    if ver_str.is_empty() || !ver_str.bytes().all(|b| b.is_ascii_digit()) {
      return Err(Error::Check(format!(
        "migration file must start with <ver>_: {name}"
      )));
    }
    let ver: u32 = ver_str
      .parse()
      .map_err(|_| Error::Check(format!("migration version overflows u32: {name}")))?;
    if ver == 0 {
      return Err(Error::Check(format!(
        "migration version must be > 0: {name}"
      )));
    }
    let stem = name.strip_suffix(".sql").unwrap_or(&name);
    let kv_path = dir.join(format!("{stem}.kv.nt"));
    let kv_inc = kv_path
      .is_file()
      .then(|| format!("{inc_prefix}{stem}.kv.nt"));
    out_li.push(MigItem {
      ver,
      inc: format!("{inc_prefix}{name}"),
      kv_inc,
    });
  }
  out_li.sort_by(|a, b| a.ver.cmp(&b.ver).then_with(|| a.inc.cmp(&b.inc)));
  for win in out_li.windows(2) {
    if win[0].ver == win[1].ver {
      return Err(Error::Check(format!(
        "duplicate migration version {}: {} and {}",
        win[0].ver, win[0].inc, win[1].inc
      )));
    }
  }
  Ok(out_li)
}

fn collect_inc(dir: &Path, inc_prefix: &str) -> Result<Vec<ModItem>> {
  let rel_li = walk_sql(dir)?;
  Ok(
    rel_li
      .into_iter()
      .map(|rel| ModItem {
        group: group_of(&rel).to_owned(),
        name: const_name(&rel),
        val: format!("{inc_prefix}{rel}"),
        is_inc: true,
      })
      .collect(),
  )
}

fn format_call_sql(sig: &FnSig) -> String {
  let mut out = String::with_capacity(sig.name.len() + sig.n_param * 5 + 24);
  if sig.is_set {
    out.push_str("SELECT * FROM ");
  } else {
    out.push_str("SELECT ");
  }
  out.push_str(&sig.name);
  out.push('(');
  let mut buf = ItoaBuf::new();
  for idx in 1..=sig.n_param {
    if idx > 1 {
      out.push_str(", ");
    }
    out.push('$');
    out.push_str(buf.format(idx));
  }
  out.push_str(");");
  out
}
