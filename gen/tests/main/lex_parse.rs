use std::path::Path;

use aok::{OK, Void};
use base0_gen::{Error, Module, Opt, compile_kv_str};

const MIN_DDL: &str = include_str!("../sql/min_ddl.sql");
const ERR_NO_LANG_SQL: &str = include_str!("../sql/err_no_lang.sql");

#[test]
fn test_lex_and_parse_ddl_and_fn_fixture() -> Void {
  let root = Path::new(env!("CARGO_MANIFEST_DIR"));
  let all = Module::scan(&root.join("../mod"))?;
  let out = all.compile(&Opt::new("all_site", 1))?;
  assert!(out.table_cnt > 0);
  assert!(out.lua.contains("reg_ro('fx_history'"));
  OK
}

#[test]
fn test_lex_and_parse_error_span() {
  let opt = Opt::new("bad", 1);

  let err = compile_kv_str(MIN_DDL, "SELECT\n  'unterminated", &opt).unwrap_err();
  assert!(matches!(
    err,
    Error::Lex {
      line: 2,
      col: 3,
      ..
    }
  ));

  let err = compile_kv_str(MIN_DDL, "CREATE FUNCTION f() AS $$ oops", &opt).unwrap_err();
  assert!(matches!(
    err,
    Error::Lex {
      line: 1,
      col: 24,
      ..
    }
  ));

  let parse_err = compile_kv_str(MIN_DDL, ERR_NO_LANG_SQL, &opt).unwrap_err();
  assert!(matches!(parse_err, Error::Parse { .. }));
}
