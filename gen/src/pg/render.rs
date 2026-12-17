use std::fmt::Write;

use crate::pg::{MigItem, ModItem, PgSpec};

const HEADER: &str = "// DON'T EDIT , GEN BY base0_gen\n";

pub(crate) fn render_sql_lib(spec: &PgSpec) -> String {
  let mut out = String::with_capacity(8192);
  out.push_str(HEADER);
  out.push_str(
    r#"
//! Unified PostgreSQL 19 DDL, functions, migrations, and call SQL constants.

use base0_trait::base::Mig;

const fn latest_ver(up_li: &[Mig]) -> u32 {
  if up_li.is_empty() {
    1
  } else {
    up_li[up_li.len() - 1].ver
  }
}

"#,
  );

  render_up_li(&mut out, "SITE_UP_LI", &spec.up_site_li);
  render_up_li(&mut out, "SITE0_UP_LI", &spec.up_site0_li);
  out.push_str(
    r#"
/// Current baseline schema version for every site database (`scope = 0`).
pub const SITE_VER: u32 = latest_ver(SITE_UP_LI);
/// Current baseline schema version for root site control-plane tables (`scope = 1`).
pub const SITE0_VER: u32 = latest_ver(SITE0_UP_LI);

"#,
  );

  render_concat(&mut out, "SITE_DDL_ALL", &spec.ddl_site_li);
  out.push('\n');
  render_concat(&mut out, "SITE_FN_ALL", &spec.fn_site_li);
  out.push('\n');
  render_concat(&mut out, "SITE0_DDL_ALL", &spec.ddl_site0_li);
  out.push('\n');
  render_concat(&mut out, "SITE0_FN_ALL", &spec.fn_site0_li);
  out.push('\n');

  render_mod(&mut out, "pg", &spec.pg_li);
  out.push('\n');
  render_mod(&mut out, "site", &spec.site_call_li);
  out.push('\n');
  render_mod(&mut out, "site0", &spec.site0_li);
  out
}

fn render_concat(out: &mut String, name: &str, item_li: &[String]) {
  if item_li.is_empty() {
    let _ = writeln!(out, "pub const {name}: &str = \"\";");
    return;
  }
  let _ = writeln!(out, "pub const {name}: &str = concat!(");
  for item in item_li {
    let _ = writeln!(out, "  include_str!(\"{item}\"),");
    out.push_str("  \"\\n\",\n");
  }
  out.push_str(");\n");
}

fn render_up_li(out: &mut String, name: &str, item_li: &[MigItem]) {
  if item_li.is_empty() {
    let _ = writeln!(out, "pub const {name}: &[Mig] = &[];");
    return;
  }
  let _ = writeln!(out, "pub const {name}: &[Mig] = &[");
  for item in item_li {
    if let Some(kv_inc) = &item.kv_inc {
      let _ = writeln!(
        out,
        "  Mig {{\n    ver: {},\n    sql: include_str!(\"{}\"),\n    kv: include_str!(\"{kv_inc}\"),\n  }},",
        item.ver, item.inc
      );
    } else {
      let _ = writeln!(
        out,
        "  Mig {{\n    ver: {},\n    sql: include_str!(\"{}\"),\n    kv: \"\",\n  }},",
        item.ver, item.inc
      );
    }
  }
  out.push_str("];\n");
}

fn render_mod(out: &mut String, mod_name: &str, item_li: &[ModItem]) {
  if item_li.is_empty() {
    let _ = writeln!(out, "pub mod {mod_name} {{}}");
    return;
  }
  let _ = writeln!(out, "pub mod {mod_name} {{");
  let mut prev_group: Option<&str> = None;
  for item in item_li {
    if let Some(prev) = prev_group
      && prev != item.group
    {
      out.push('\n');
    }
    if item.is_inc {
      let _ = writeln!(
        out,
        "  pub const {}: &str = include_str!(\"{}\");",
        item.name, item.val
      );
    } else {
      let _ = writeln!(
        out,
        "  pub const {}: &str = \"{}\";",
        item.name,
        item.val.escape_default()
      );
    }
    prev_group = Some(&item.group);
  }
  out.push_str("}\n");
}
