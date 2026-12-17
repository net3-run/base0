use std::fmt::Write;

use crate::kv::plan::FnPlan;

pub(crate) struct KvConstSpec<'a> {
  pub lib: &'a str,
  pub ver: u32,
  pub layout_hash: &'a str,
  pub lua_code: &'a str,
  pub lua_include: Option<&'a str>,
  pub mig_lib: Option<(&'a str, &'a str)>,
}

pub(crate) fn emit_rust(spec: &KvConstSpec<'_>, fn_li: &[FnPlan]) -> String {
  let est_cap = if spec.lua_include.is_some() {
    fn_li.len() * 64 + 320
  } else {
    spec.lua_code.len() + fn_li.len() * 64 + 256
  };
  let mut out = String::with_capacity(est_cap);
  out.push_str("// DON'T EDIT , GEN BY base0_gen\n\nuse hivk::{Func, FuncLib};\n\n");
  emit_kv_const_body(&mut out, spec, fn_li, "");
  out
}

pub(crate) fn emit_kv_const_body<'a>(
  out: &mut String,
  spec: &KvConstSpec<'_>,
  fn_li: impl IntoIterator<Item = &'a FnPlan>,
  indent: &str,
) {
  let _ = writeln!(out, "{indent}pub const VER: u32 = {};\n", spec.ver);
  let _ = writeln!(
    out,
    "{indent}pub const LAYOUT_HASH: &str = \"{}\";\n",
    spec.layout_hash
  );
  if let Some(rel) = spec.lua_include {
    let escaped = rel.replace('\\', "\\\\").replace('"', "\\\"");
    let _ = writeln!(
      out,
      "{indent}pub const LIB: FuncLib = FuncLib::new(\"{}\", include_str!(\"{escaped}\"));\n",
      spec.lib
    );
  } else {
    let hash = raw_str_hash(spec.lua_code);
    let _ = writeln!(
      out,
      "{indent}pub const LIB: FuncLib = FuncLib::new(\"{}\", r{hash}\"{}\"{hash});\n",
      spec.lib, spec.lua_code
    );
  }
  if let Some((mig_name, mig_rel)) = spec.mig_lib {
    let escaped = mig_rel.replace('\\', "\\\\").replace('"', "\\\"");
    let _ = writeln!(
      out,
      "{indent}pub const MIG_LIB: FuncLib = FuncLib::new(\"{mig_name}\", include_str!(\"{escaped}\"));\n"
    );
  }
  for func in fn_li {
    let const_name = func.name.to_ascii_uppercase();
    let ctor = if func.read_only { "ro" } else { "rw" };
    let _ = writeln!(
      out,
      "{indent}pub const {const_name}: Func = Func::{ctor}(\"{}\");",
      func.name
    );
  }
}

fn raw_str_hash(text: &str) -> String {
  let mut rest = text.as_bytes();
  let mut max_run = 0usize;
  while let Some(pos) = rest.iter().position(|&b| b == b'"') {
    let tail = &rest[pos + 1..];
    let run = tail.iter().take_while(|&&b| b == b'#').count();
    max_run = max_run.max(run);
    rest = &tail[run..];
  }
  "#".repeat(max_run + 1)
}
