# base0_gen

Unified PostgreSQL / Valkey SQL & KV code generator: a single lexical and AST parse of `sql/` simultaneously produces the PG SQL constants module [sql/src/lib.rs](https://atomgit.com/net3/base0/blob/main/sql/src/lib.rs) and the AOT-compiled standalone Valkey / Kvrocks Lua Function library with `hivk` Rust bindings ([site_db_kv/src/kv_gen.lua](https://atomgit.com/net3/base0/blob/main/site_db_kv/src/kv_gen.lua) / [site_db_kv/src/kv_gen.rs](https://atomgit.com/net3/base0/blob/main/site_db_kv/src/kv_gen.rs) and [kv/src/kv_gen.lua](https://atomgit.com/net3/base0/blob/main/kv/src/kv_gen.lua) / [kv/src/kv_gen.rs](https://atomgit.com/net3/base0/blob/main/kv/src/kv_gen.rs)).

## Usage & API

See [examples/basic.rs](https://atomgit.com/net3/base0/blob/main/gen/examples/basic.rs) for a full walkthrough.

```rust
use std::path::Path;

use base0_gen::{Opt, Result, compile_kv_dir};

fn main() -> Result<()> {
  let root = Path::new(env!("CARGO_MANIFEST_DIR"));
  let ddl_dir = root.join("../sql/ddl/site");
  let fn_dir = root.join("../sql/fn/site");

  // Compile from standalone DDL and single-function .sql file directories to generate the Lua function library and hivk Rust bindings
  let out = compile_kv_dir(&[&ddl_dir], &[&fn_dir], &Opt::new("site_db", 1))?;

  println!(
    "compiled {} tables and {} functions -> lua {} bytes, rust {} bytes",
    out.table_cnt,
    out.fn_cnt,
    out.lua.len(),
    out.rust.len()
  );
  // Print the header snippets of the generated Lua Function library and Rust bindings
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
```

### CLI

Running with no arguments performs dual-end code generation out of the box:

```bash
# Default: parse once and update sql/src/lib.rs, site_db_kv/src/kv_gen.{lua,rs}, and kv/src/kv_gen.{lua,rs} (no write if unchanged)
cargo run -q -p base0_gen

# Generate PG SQL constants only
cargo run -q -p base0_gen -- pg [--root .]

# Compile a specific DDL and function directory in isolation (when both --lua and --rs are specified, --rs automatically references --lua via include_str!)
cargo run -q -p base0_gen -- kv \
  --ddl sql/ddl/site \
  --fn sql/fn/site \
  --lib site_db \
  --ver 1 \
  --lua target/tmp/site_db.lua \
  --rs target/tmp/kv_gen.rs
```

### Programmatic API

- `gen_all(root) -> Result<GenReport>`: performs a single scan and parse of `sql/ddl/{site,site0}` and `sql/fn/{site,site0}`, validates that `<domain>/<op>.sql` matches the function name, and generates `sql/src/lib.rs` along with `site_db_kv/src/kv_gen.{lua,rs}` and `kv/src/kv_gen.{lua,rs}` (the Rust side pulls in the Lua file via `include_str!("kv_gen.lua")`).
- `gen_pg(root) -> Result<bool>`: generates `sql/src/lib.rs` only.
- `Opt::new(lib, ver).with_lua_include(path)`: makes the generated Rust bindings reference an external `.lua` file via `include_str!(path)`; when unset, the Lua code is inlined as a raw string literal.
- `compile_kv_dir(ddl_dir_li, fn_dir_li, &Opt::new(lib, ver)) -> Result<Out>`: scans the directories, compiles, and produces Lua code along with `hivk::{Func, FuncLib}` bindings.
- `compile_kv_str(ddl_src, fn_src, &Opt::new(lib, ver)) -> Result<Out>`: compiles from in-memory SQL strings.

### Compilation & Validation Rules

- A pure byte-level state-machine lexer and recursive-descent parser precisely track `(file, line, col)`, with zero regular expressions.
- Every query is strictly validated against primary keys, unique indexes, or the leading columns of composite/partial indexes (including partial-index `WHERE`-predicate subsumption checks); unindexed full-table scans and non-matching partial-index predicates are rejected with a compile-time error.
- `u64` / `u128` uniformly use big-endian fixed-length binary encoding with a `score = 0` ZSet lexicographic index (`DESC` columns are bit-inverted), avoiding 53-bit floating-point precision loss.
- Read-only functions automatically generate `Func::ro(...)` (`FCALL_RO` + `'no-writes'`); write functions generate `Func::rw(...)`.