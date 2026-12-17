use std::path::Path;

use base0_gen::{Module, ModuleScope, Opt, Result};

fn main() -> Result<()> {
  let root = Path::new(env!("CARGO_MANIFEST_DIR"));
  let site = Module::scan(&root.join("../mod"))?;

  let out = site.compile_scope(ModuleScope::Site, &Opt::new("site_db", 1))?;

  println!(
    "compiled {} tables and {} functions -> lua {} bytes, rust {} bytes",
    out.table_cnt,
    out.fn_cnt,
    out.lua.len(),
    out.rust.len()
  );
  println!(
    "--- lua head ---\n{}",
    out.lua.lines().take(20).collect::<Vec<_>>().join("\n")
  );
  println!(
    "--- rust head ---\n{}",
    out.rust.lines().take(20).collect::<Vec<_>>().join("\n")
  );
  Ok(())
}
