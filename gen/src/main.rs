use std::{
  env,
  path::{Component, Path, PathBuf},
  process::exit,
};

use base0_gen::{
  ColRename, MigScope, Module, ModuleScope, Opt, UnboundedPolicy, compile_kv_dir, diff_workspace,
  gen_all_with_cfg, gen_pg, load_query_cfg, mig_workspace, write_if_changed,
};
use clap_args::{
  ArgAction, arg,
  clap::{ArgMatches, Command, value_parser},
  parse,
};

fn apply_query_flags(mut opt: Opt, m: &ArgMatches) -> Opt {
  if let Some(&v) = m.get_one::<u32>("max-limit") {
    opt = opt.with_max_limit(v);
  }
  if let Some(p) = m.get_one::<String>("unbounded").map(String::as_str) {
    let policy = match p {
      "error" => UnboundedPolicy::Error,
      "warn" => UnboundedPolicy::Warn,
      "allow" => UnboundedPolicy::Allow,
      _ => fail(&format!("invalid --unbounded policy `{p}`")),
    };
    opt = opt.with_unbounded(policy);
  }
  opt
}

fn main() {
  let Some(cli_match) = parse!(|cmd: Command| {
    cmd
      .about("Unified base0 PostgreSQL & Valkey SQL/KV code generator")
      .arg(
        arg!(--root <DIR> "Workspace root containing mod/, sql/, site_db/, trait/, pg/, and kv/")
          .default_value("."),
      )
      .arg(arg!(--"max-limit" <N> "Override max allowed LIMIT").value_parser(value_parser!(u32)))
      .arg(arg!(--unbounded <POLICY> "Policy for unbounded multi-row queries: error, warn, or allow"))
      .subcommand(
        Command::new("pg")
          .about("Generate only sql/src/lib.rs from mod/")
          .arg(arg!(--root <DIR> "Workspace root containing mod/ and sql/").default_value(".")),
      )
      .subcommand(
        Command::new("diff")
          .about("Compare current schema against sql/lock/{site,site0}.lock.nt")
          .arg(arg!(--root <DIR> "Workspace root containing mod/ and sql/").default_value("."))
          .arg(
            arg!(--rename <SPEC> "Explicit column rename hint: <table>.<old>=<new>")
              .action(ArgAction::Append),
          ),
      )
      .subcommand(
        Command::new("mig")
          .about("Generate PG .sql and Valkey .kv.nt migration files and update lockfiles")
          .arg(arg!(<NAME> "Migration name slug (e.g. add_user_bio)"))
          .arg(arg!(--root <DIR> "Workspace root containing mod/ and sql/").default_value("."))
          .arg(arg!(--scope <SCOPE> "Target scope: site, site0, or all").default_value("all"))
          .arg(
            arg!(--rename <SPEC> "Explicit column rename hint: <table>.<old>=<new>")
              .action(ArgAction::Append),
          )
          .arg(arg!(--force "Generate migration files even when layout_hash is unchanged").action(ArgAction::SetTrue)),
      )
      .subcommand(
        Command::new("plugin")
          .about("Generate standalone zero-driver Rust traits (<domain>Raw) for a plugin crate")
          .arg(arg!(<DIR> "Plugin module directory containing mod.nt and sql/{ddl,fn} (or ddl/ and fn/)"))
          .arg(arg!(--dep <DIR> "Dependency module directory (repeatable)").action(ArgAction::Append))
          .arg(arg!(--out <FILE> "Write generated trait module to FILE").required(true))
          .arg(arg!(--"max-limit" <N> "Override max allowed LIMIT").value_parser(value_parser!(u32)))
          .arg(arg!(--unbounded <POLICY> "Policy for unbounded multi-row queries: error, warn, or allow")),
      )
      .subcommand(
        Command::new("kv")
          .about("Compile SQL DDL/functions directly to Lua and/or hivk Rust bindings")
          .arg(arg!(--module <DIR> "Independent module root with ddl/ and fn/ (repeatable)").action(ArgAction::Append))
          .arg(arg!(--scope <SCOPE> "Optional scope filter when using --module: site, site0, or all").default_value("all"))
          .arg(
            arg!(--ddl <DIR> "SQL DDL file or directory (repeatable)")
              .action(ArgAction::Append)
              .required_unless_present("module").conflicts_with("module"),
          )
          .arg(
            arg!(--fn <DIR> "SQL function file or directory (repeatable)")
              .action(ArgAction::Append)
              .required_unless_present("module").conflicts_with("module"),
          )
          .arg(arg!(--lib <NAME> "Redis Function library name").default_value("site_db"))
          .arg(
            arg!(--ver <VER> "Redis Function library version")
              .value_parser(value_parser!(u32))
              .default_value("1"),
          )
          .arg(arg!(--lua <FILE> "Write generated Lua library to FILE"))
          .arg(arg!(--rs <FILE> "Write generated hivk Rust bindings to FILE"))
          .arg(arg!(--"max-limit" <N> "Override max allowed LIMIT").value_parser(value_parser!(u32)))
          .arg(arg!(--unbounded <POLICY> "Policy for unbounded multi-row queries: error, warn, or allow")),
      )
  }) else {
    return;
  };

  match cli_match.subcommand() {
    Some(("diff", sub)) => {
      let root_arg = sub.get_one::<String>("root").map_or(".", String::as_str);
      let root = resolve_root(root_arg);
      let renames = parse_renames(sub);
      match diff_workspace(&root, &renames) {
        Ok(diff_li) => {
          for d in &diff_li {
            print!("{}", d.format_report());
          }
        }
        Err(err) => fail(&err.to_string()),
      }
    }
    Some(("mig", sub)) => {
      let name = sub
        .get_one::<String>("NAME")
        .map(String::as_str)
        .unwrap_or_else(|| fail("missing migration name"));
      let root_arg = sub.get_one::<String>("root").map_or(".", String::as_str);
      let root = resolve_root(root_arg);
      let scope = match sub.get_one::<String>("scope").map_or("all", String::as_str) {
        "site" => MigScope::Site,
        "site0" => MigScope::Site0,
        "all" => MigScope::All,
        other => fail(&format!(
          "invalid --scope `{other}` (expected site, site0, or all)"
        )),
      };
      let renames = parse_renames(sub);
      let force = sub.get_flag("force");
      match mig_workspace(&root, name, scope, &renames, force) {
        Ok(rep_li) => {
          if rep_li.is_empty() {
            println!("no schema layout changes detected");
          } else {
            for r in rep_li {
              println!(
                "mig [{}] v{}: {} + {} (shadow_swap={}) -> lock {}",
                r.scope,
                r.version,
                r.sql_path.display(),
                r.kv_path.display(),
                r.requires_shadow_swap,
                r.lock_path.display()
              );
            }
          }
        }
        Err(err) => fail(&err.to_string()),
      }
    }
    Some(("pg", sub)) => {
      let root_arg = sub.get_one::<String>("root").map_or(".", String::as_str);
      let root = resolve_root(root_arg);
      match gen_pg(&root) {
        Ok(changed) => {
          if changed {
            println!("gen sql/src/lib.rs");
          }
        }
        Err(err) => fail(&err.to_string()),
      }
    }
    Some(("plugin", sub)) => {
      let dir = sub
        .get_one::<String>("DIR")
        .map(String::as_str)
        .unwrap_or_else(|| fail("missing plugin DIR"));
      let out_file = sub
        .get_one::<String>("out")
        .map(String::as_str)
        .unwrap_or_else(|| fail("missing --out FILE"));
      let dep_li: Vec<PathBuf> = sub
        .get_many::<String>("dep")
        .into_iter()
        .flatten()
        .map(PathBuf::from)
        .collect();
      let dep_ref_li: Vec<&Path> = dep_li.iter().map(PathBuf::as_path).collect();
      let opt = apply_query_flags(Opt::new("plugin", 1), sub);
      match Module::compile_plugin_trait(Path::new(dir), &dep_ref_li, &opt) {
        Ok(code) => {
          if let Err(err) = write_if_changed(Path::new(out_file), &code) {
            fail(&err.to_string());
          }
          println!("base0_gen plugin: {} -> {out_file} ({}B)", dir, code.len());
        }
        Err(err) => fail(&err.to_string()),
      }
    }
    Some(("kv", sub)) => {
      let ddl_li: Vec<PathBuf> = sub
        .get_many::<String>("ddl")
        .into_iter()
        .flatten()
        .map(PathBuf::from)
        .collect();
      let fn_li: Vec<PathBuf> = sub
        .get_many::<String>("fn")
        .into_iter()
        .flatten()
        .map(PathBuf::from)
        .collect();
      let ddl_ref_li: Vec<&Path> = ddl_li.iter().map(PathBuf::as_path).collect();
      let fn_ref_li: Vec<&Path> = fn_li.iter().map(PathBuf::as_path).collect();
      let lib = sub
        .get_one::<String>("lib")
        .map_or("site_db", String::as_str);
      let ver = sub.get_one::<u32>("ver").copied().unwrap_or(1);

      let lua_path = sub.get_one::<String>("lua");
      let rs_path = sub.get_one::<String>("rs");
      let mut opt = apply_query_flags(Opt::new(lib, ver), sub);
      if let (Some(lp), Some(rp)) = (lua_path, rs_path)
        && let Some(rel) = rel_include_path(Path::new(rp), Path::new(lp))
      {
        opt = opt.with_lua_include(rel);
      }

      let compiled = if let Some(dir_li) = sub.get_many::<String>("module") {
        let mut module = Module::default();
        for dir in dir_li {
          if let Err(err) = module.add(Path::new(dir)) {
            fail(&err.to_string());
          }
        }
        match sub.get_one::<String>("scope").map_or("all", String::as_str) {
          "site" => module.compile_scope(ModuleScope::Site, &opt),
          "site0" => module.compile_scope(ModuleScope::Site0, &opt),
          "all" => module.compile(&opt),
          other => fail(&format!(
            "invalid --scope `{other}` (expected site, site0, or all)"
          )),
        }
      } else {
        compile_kv_dir(&ddl_ref_li, &fn_ref_li, &opt)
      };
      let out = match compiled {
        Ok(out) => out,
        Err(err) => fail(&err.to_string()),
      };
      if let Some(path) = lua_path
        && let Err(err) = write_if_changed(Path::new(path), &out.lua)
      {
        fail(&err.to_string());
      }
      if let Some(path) = rs_path
        && let Err(err) = write_if_changed(Path::new(path), &out.rust)
      {
        fail(&err.to_string());
      }
      println!(
        "base0_gen kv: {} tables, {} functions -> lua={}B, rust={}B",
        out.table_cnt,
        out.fn_cnt,
        out.lua.len(),
        out.rust.len()
      );
    }
    _ => {
      let root_arg = cli_match
        .get_one::<String>("root")
        .map_or(".", String::as_str);
      let root = resolve_root(root_arg);
      let cfg = match load_query_cfg(&root) {
        Ok(base) => apply_query_flags(Opt::default().with_query(base), &cli_match).query,
        Err(err) => fail(&err.to_string()),
      };
      match gen_all_with_cfg(&root, cfg) {
        Ok(report) => {
          if report.sql_changed {
            println!("gen sql/src/lib.rs");
          }
          if report.site_db_changed {
            println!("gen site_db/src/{{kv_gen.lua,raw_gen.rs}}");
          }
          if report.trait_changed {
            println!("gen trait/src/site0_raw_gen.rs");
          }
          if report.base0_pg_changed {
            println!("gen pg/src/raw_gen.rs");
          }
          if report.base0_kv_changed {
            println!("gen kv/src/kv_gen.{{lua,rs}}");
          }
          println!(
            "base0_gen: site=({}t, {}f) base0=({}t, {}f) changed=(sql={}, site_db={}, trait={}, base0_pg={}, base0_kv={})",
            report.site_table_cnt,
            report.site_fn_cnt,
            report.base0_table_cnt,
            report.base0_fn_cnt,
            report.sql_changed,
            report.site_db_changed,
            report.trait_changed,
            report.base0_pg_changed,
            report.base0_kv_changed,
          );
        }
        Err(err) => fail(&err.to_string()),
      }
    }
  }
}

fn rel_include_path(rs_file: &Path, lua_file: &Path) -> Option<String> {
  let rs_abs = abs_clean(rs_file);
  let lua_abs = abs_clean(lua_file);
  let rs_dir = rs_abs.parent()?;
  let rs_comp: Vec<Component<'_>> = rs_dir.components().collect();
  let lua_comp: Vec<Component<'_>> = lua_abs.components().collect();
  let common = rs_comp
    .iter()
    .zip(lua_comp.iter())
    .take_while(|(a, b)| a == b)
    .count();
  if common == 0 {
    return None;
  }
  let mut part_li = Vec::new();
  for _ in common..rs_comp.len() {
    part_li.push("..".to_owned());
  }
  for comp in &lua_comp[common..] {
    part_li.push(comp.as_os_str().to_string_lossy().into_owned());
  }
  (!part_li.is_empty()).then(|| part_li.join("/"))
}

fn abs_clean(path: &Path) -> PathBuf {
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

fn resolve_root(root_arg: &str) -> PathBuf {
  if root_arg == "." {
    find_workspace_root().unwrap_or_else(|| PathBuf::from("."))
  } else {
    PathBuf::from(root_arg)
  }
}

fn parse_renames(m: &ArgMatches) -> Vec<ColRename> {
  m.get_many::<String>("rename")
    .into_iter()
    .flatten()
    .map(|spec| {
      let Some((table, rest)) = spec.split_once('.') else {
        fail(&format!(
          "invalid --rename `{spec}` (expected <table>.<old>=<new>)"
        ));
      };
      let Some((old, new)) = rest.split_once('=') else {
        fail(&format!(
          "invalid --rename `{spec}` (expected <table>.<old>=<new>)"
        ));
      };
      if table.is_empty() || old.is_empty() || new.is_empty() {
        fail(&format!("invalid --rename `{spec}` (empty identifier)"));
      }
      ColRename {
        table: table.to_owned(),
        old: old.to_owned(),
        new: new.to_owned(),
      }
    })
    .collect()
}

fn find_workspace_root() -> Option<PathBuf> {
  let mut cur = env::current_dir().ok()?;
  loop {
    if cur.join("mod").is_dir() || cur.join("base0_gen.nt").is_file() {
      return Some(cur);
    }
    if !cur.pop() {
      return None;
    }
  }
}

fn fail(msg: &str) -> ! {
  eprintln!("error: {msg}");
  exit(1);
}
