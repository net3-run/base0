use std::{
  fs, io,
  path::{Path, PathBuf},
};

use aok::{OK, Void};
use base0_gen::{
  ColRename, Error, KvMigPlan, MigScope, Module, ModuleScope, Opt, PgMigCtx, QueryCfg,
  UnboundedPolicy, compile_kv_str, diff_locks, diff_workspace, emit_pg_mig_sql, gen_all, gen_pg,
  load_lock, load_query_cfg, mig_workspace,
};

use super::{
  TestDir,
  lua_exec::{COUNT_DDL, run_lua_suite},
};

const SAMPLE_DDL: &str = include_str!("../sql/sample_ddl.sql");
const UNINDEXED_NAME_SQL: &str = include_str!("../sql/unindexed_name.sql");
const MISSING_PARTIAL_SQL: &str = include_str!("../sql/missing_partial.sql");
const MUTATE_STABLE_SQL: &str = include_str!("../sql/mutate_stable.sql");
const BAD_CONFLICT_SQL: &str = include_str!("../sql/bad_conflict.sql");
const U64_MAX_LIT_SQL: &str = include_str!("../sql/u64_max_lit.sql");
const UID_SEED_SQL: &str = include_str!("../sql/uid_seed.sql");
const ITEM_DEFAULT_DDL: &str = include_str!("../sql/item_default_ddl.sql");
const ITEM_DEFAULT_FN: &str = include_str!("../sql/item_default_fn.sql");
const DUP_EQ_SQL: &str = include_str!("../sql/dup_eq.sql");
const COMPILER_REG_DDL: &str = include_str!("../sql/compiler_reg_ddl.sql");
const COMPILER_REG_FN: &str = include_str!("../sql/compiler_reg_fn.sql");
const BAD_PART_OC_SQL: &str = include_str!("../sql/bad_part_oc.sql");
const BAD_INS_CNT_SQL: &str = include_str!("../sql/bad_ins_cnt.sql");
const M_NOOP_SQL: &str = include_str!("../sql/m_noop.sql");
const BAD_BATCH_EXTRA_FILTER_SQL: &str = include_str!("../sql/bad_batch_extra_filter.sql");
const BAD_CTE_WHERE_SQL: &str = include_str!("../sql/bad_cte_where.sql");
const BAD_INS_SELECT_WHERE_SQL: &str = include_str!("../sql/bad_ins_select_where.sql");
const BAD_BATCH_SHADOW_SQL: &str = include_str!("../sql/bad_batch_shadow.sql");
const BAD_DML_RETURNING_SQL: &str = include_str!("../sql/bad_dml_returning.sql");

fn migration_fixture(name: &str, module: &str, domain: &str) -> io::Result<TestDir> {
  let tmp = TestDir::new(name)?;
  let dir = tmp.join("mod").join(module);
  fs::create_dir_all(dir.join("ddl"))?;
  fs::create_dir_all(dir.join("fn").join(domain))?;
  fs::create_dir_all(tmp.join("mod/s0/ddl"))?;
  fs::create_dir_all(tmp.join("mod/s0/fn"))?;
  fs::create_dir_all(tmp.join("sql/up/site"))?;
  fs::create_dir_all(tmp.join("sql/up/site0"))?;
  fs::write(tmp.join("mod/s0/mod.nt"), "scope: site0\n")?;
  Ok(tmp)
}

#[test]
fn iam_uses_private_audit_triggers() -> Void {
  let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../mod");
  let opt = Opt::new("standalone", 1);
  let mut iam = Module::default();
  iam.add(&root.join("audit"))?;
  iam.add(&root.join("iam"))?;
  let standalone = iam.compile(&opt)?;
  assert!(standalone.lua.contains("reg_rw('iam_uid_add'"));
  assert!(!standalone.lua.contains("org_uid_rm"));
  assert!(
    standalone
      .lua
      .contains("function T_audit_log.iam_uid_add_apply")
  );
  assert!(!standalone.lua.contains("reg_rw('iam_uid_add_apply'"));
  assert!(!standalone.rust.contains("IAM_UID_ADD_APPLY"));

  let mut audit = Module::default();
  audit.add(&root.join("audit"))?;
  let logs = audit.compile(&opt)?;
  assert!(logs.lua.contains("reg_rw('audit_log_add'"));
  assert!(!logs.lua.contains("T_iam_uid"));

  iam.add(&root.join("org"))?;
  let joined = iam.compile(&opt)?;
  assert!(!joined.lua.contains("reg_rw('org_uid_rm'"));
  assert!(!joined.lua.contains("reg_rw('iam_uid_rm'"));
  assert!(joined.lua.contains("row_conflict(T_org_db_request,"));
  let handler = lua_body(&joined.lua, "reg_rw('org_project_request',");
  let (guard, _) = handler.split_once("row_ins(T_audit_log, event)").unwrap();
  assert!(guard.contains("result.err then return result end"));
  assert!(joined.lua.contains("uidx_exists('u:org_db_request_name'"));
  assert!(joined.lua.contains("uidx_exists('u:org_project_db_ticket'"));
  OK
}

fn lua_body<'a>(lua: &'a str, marker: &str) -> &'a str {
  let (_, tail) = lua.split_once(marker).expect(marker);
  tail.split_once("\nend)").expect(marker).0
}

#[test]
fn test_compile_all_site_db_fn() -> Void {
  let root = Path::new(env!("CARGO_MANIFEST_DIR"));
  let all = Module::scan(&root.join("../mod"))?;

  let out = all.compile_scope(ModuleScope::Site, &Opt::new("site_db", 1))?;

  let inventory = lua_body(&out.lua, "reg_ro('bill_inventory',");
  assert!(inventory.contains("hmget_map(T_org_db_request,"));
  assert!(!inventory.contains("row_get(T_org_db_request,"));
  assert!(out.lua.contains("T_bill_loss"));
  assert!(out.lua.contains("reg_ro('fx_history'"));
  assert!(out.lua.starts_with("#!lua name=site_db\n"));
  assert!(out.rust.starts_with("// DON'T EDIT , GEN BY base0_gen\n"));
  assert!(out.rust.contains("use hivk::{Func, FuncLib};"));
  assert!(out.rust.contains("pub const VER: u32 = 1;"));
  assert!(
    out
      .rust
      .contains("pub const LIB: FuncLib = FuncLib::new(\"site_db\",")
  );
  assert!(
    out
      .rust
      .contains("pub const IAM_ADMIN_LI: Func = Func::ro(\"iam_admin_li\");")
  );
  assert!(
    out
      .rust
      .contains("pub const IAM_UID_ADD: Func = Func::rw(\"iam_uid_add\");")
  );
  assert!(out.lua.contains("flags = { 'no-writes' }"));

  // Every business write must pass through its private handler in both backends.
  let pg = fs::read_to_string(root.join("../sql/gen/site_fn.sql"))?;
  for (name, body) in out
    .lua
    .split("reg_rw('")
    .skip(1)
    .filter_map(|s| s.split_once("', function(keys, args)"))
  {
    let body = body.split_once("\nend)").unwrap().0;
    let audited = !matches!(
      name,
      "audit_log_action_id"
        | "audit_log_add"
        | "audit_log_purge_before"
        | "mig_record"
        | "fx_currency_seed"
    );
    assert_eq!(
      body.contains(&format!("T_audit_log.{name}_apply(keys, args)")),
      audited,
      "{name}"
    );
    assert_eq!(
      pg.contains(&format!("INSTEAD OF INSERT ON public.{name}_audit")),
      audited,
      "{name}"
    );
    assert!(!out.lua.contains(&format!("reg_rw('{name}_apply'")));
  }
  assert!(out.lua.contains("i:audit_log_uid_ts_idx"));

  // A large denied page must not scan a single data row. Correlated projections remain inside.
  for name in [
    "org_project_roster",
    "bill_history",
    "bill_by_org",
    "bill_by_project",
  ] {
    let body = lua_body(&out.lua, &format!("reg_ro('{name}',"));
    let (guard, scan) = body.split_once("ZRANGE(").unwrap();
    assert!(guard.contains("u:org_member_key"), "{name}");
    assert!(!scan.contains("u:org_member_key"), "{name}");
    if name == "org_project_roster" {
      assert!(scan.contains("T_iam_uid") || scan.contains("t:iam_uid"));
    }
  }

  // Standalone include_str! Rust binding option.
  let inc_out = all.compile_scope(
    ModuleScope::Site,
    &Opt::new("site_db", 1).with_lua_include("kv_gen.lua"),
  )?;
  assert!(
    inc_out.rust.contains(
      "pub const LIB: FuncLib = FuncLib::new(\"site_db\", include_str!(\"kv_gen.lua\"));"
    )
  );
  assert!(!inc_out.rust.contains("#!lua name="));

  // Verify Phase 2/3 compiler optimizations on site_db:
  // - Dead ZSets omitted on UNIQUE-only indexes (`iam_host_val_uidx`, `iam_device_token_uidx`, `iam_mail_host_prefix_uidx`).
  assert!(!out.lua.contains("i:iam_host_val_uidx"));
  assert!(!out.lua.contains("i:iam_device_token_uidx"));
  assert!(!out.lua.contains("i:iam_mail_host_prefix_uidx"));
  // - Batching, covering, and i64 limit decoding emitted cleanly.
  assert!(out.lua.contains("hmget_rows("));
  assert!(out.lua.contains("zdel_batch("));
  assert!(out.lua.contains("be8_i64_dec("));
  assert!(out.lua.contains("uidx_pk("));
  // The bounded currency directory uses primary-key order without a sort.
  assert!(out.lua.contains("pk_scan('pk:fx_currency'"));
  assert!(!out.lua.contains("local function sort_vals("));
  assert!(out.lua.contains("local function var_dec("));
  // Ignore local numbering, which depends on the number of ownership checks.
  assert!(out.lua.split("int_cmp(").any(|expr| {
    let Some((cur, ins)) = expr.split_once(".as_of_ms, ins_") else {
      return false;
    };
    cur.strip_prefix("cur_").is_some_and(|id| {
      ins
        .strip_prefix(id)
        .is_some_and(|s| s.starts_with(".as_of_ms) < 0"))
    })
  }));
  // Membership revocation deletes through the unique composite keys.
  assert!(
    out
      .lua
      .contains("uidx_get(T_org_member, 'u:org_member_key'")
  );
  let revoke = out
    .lua
    .split_once("function T_audit_log.org_project_revoke_apply")
    .unwrap()
    .1
    .split_once("\nend\n")
    .unwrap()
    .0;
  assert!(revoke.contains("uidx_get(T_org_project_member, 'u:org_project_member_key'"));
  assert!(revoke.contains("zdel_batch(T_org_project_member,"));
  assert!(!revoke.contains("zscan("));
  // The site library needs reverse timestamps for audit indexes.
  assert!(out.lua.contains("local function inv8("));
  // - Table & function bodies call uppercase wrappers (`HGET`/`HSET`/...), never raw `redis.call(`.
  let body_after_preamble = out
    .lua
    .split("local T_audit_action =")
    .nth(1)
    .expect("T_audit_action marker");
  assert!(!body_after_preamble.contains("redis.call("));
  // - `iam_signed_device_li` & `iam_signed_history_uid_li` use ordered covering indexes without `sort_vals`.
  for name in ["iam_signed_device_li", "iam_signed_history_uid_li"] {
    let body = lua_body(&out.lua, &format!("'{name}'"));
    assert!(!body.contains("sort_vals"), "{name}");
  }
  // - `iam_uid_rename` avoids untouched index churn (`T_iam_uid.idx_del`).
  assert!(!out.lua.contains("T_iam_uid.idx_del"));
  // - `iam_device_by_token` covers via `u:iam_device_token_uidx`; `iam_device_set_agent` updates its payload
  //   directly without probing `HEXISTS`.
  let dev_tok_slice = lua_body(&out.lua, "'iam_device_by_token'");
  assert!(dev_tok_slice.contains("uidx_pk('u:iam_device_token_uidx'"));
  assert!(!dev_tok_slice.contains("row_get"));
  let dev_upd_slice = lua_body(&out.lua, "function T_audit_log.iam_device_set_agent_apply(");
  assert!(dev_upd_slice.contains("HSET('u:iam_device_token_uidx'"));
  assert!(!dev_upd_slice.contains("HEXISTS('u:iam_device_token_uidx'"));
  assert!(!out.lua.contains("i:iam_signed_device_uid_uidx"));
  // - `iam_mail_unbind` uses O(1) UniqueGet -> PkGet join order.
  let body = lua_body(&out.lua, "function T_audit_log.iam_mail_unbind_apply(");
  assert!(!body.contains("zscan("), "iam_mail_unbind");
  // - Regression tests: default value emission & duplicate equality predicate preservation.
  let def_out = compile_kv_str(ITEM_DEFAULT_DDL, ITEM_DEFAULT_FN, &Opt::new("def_test", 1))?;
  assert!(def_out.lua.contains("role = '\\007'"));
  let pred_out = compile_kv_str(SAMPLE_DDL, DUP_EQ_SQL, &Opt::new("pred_test", 1))?;
  assert!(pred_out.lua.contains("args[2]"));
  let reg_out = compile_kv_str(
    COMPILER_REG_DDL,
    COMPILER_REG_FN,
    &Opt::new("compiler_reg", 1),
  )?;
  // Leading pg_advisory_xact_lock is ignored by KV Lua codegen without error.
  assert!(!reg_out.lua.contains("pg_advisory_xact_lock"));

  // Exercise exactly the bundles whose generated code was inspected above.
  run_lua_suite("site_db", &out.lua, include_str!("../lua/site_db.lua"))?;
  run_lua_suite(
    "compiler_reg",
    &reg_out.lua,
    include_str!("../lua/compiler_reg.lua"),
  )
}

#[test]
fn test_reject_unindexed_and_invalid_plan() -> Void {
  let opt = Opt::new("t", 1);

  for sql in [
    UNINDEXED_NAME_SQL,
    MISSING_PARTIAL_SQL,
    MUTATE_STABLE_SQL,
    BAD_CONFLICT_SQL,
    BAD_PART_OC_SQL,
    BAD_INS_CNT_SQL,
    BAD_BATCH_EXTRA_FILTER_SQL,
    BAD_CTE_WHERE_SQL,
    BAD_INS_SELECT_WHERE_SQL,
    BAD_BATCH_SHADOW_SQL,
    BAD_DML_RETURNING_SQL,
    "CREATE FUNCTION bad_pk_upd(p_id u64, p_new u64) RETURNS BOOL LANGUAGE sql AS $$ UPDATE uid SET id = p_new WHERE id = p_id; $$;",
    "CREATE FUNCTION bad_w(p_id u64) RETURNS u64 LANGUAGE sql STABLE AS $$ SELECT id FROM uid WHERE missing_col = p_id; $$;",
    "CREATE FUNCTION bad_o(p_id u64) RETURNS u64 LANGUAGE sql STABLE AS $$ SELECT id FROM uid WHERE id = p_id ORDER BY missing_col; $$;",
    "CREATE FUNCTION bad_sub(p_id u64) RETURNS BOOL LANGUAGE sql STABLE AS $$ SELECT EXISTS(SELECT 1 FROM uid WHERE missing_col = p_id); $$;",
    "CREATE FUNCTION bad_del_using(p_id u64) RETURNS u64 LANGUAGE sql AS $$ WITH c AS (SELECT id FROM uid WHERE id = p_id) DELETE FROM uid USING c WHERE uid.name = 'x' RETURNING 1; $$;",
  ] {
    let result = compile_kv_str(SAMPLE_DDL, sql, &opt);
    assert!(
      matches!(result, Err(Error::Plan { .. })),
      "{sql}: {result:?}"
    );
  }

  // High-bit u64::MAX literal compiles to exact byte literal without Lua 53-bit float truncation.
  let max_out =
    compile_kv_str(SAMPLE_DDL, U64_MAX_LIT_SQL, &opt).expect("compile u64::MAX literal");
  assert!(
    max_out
      .lua
      .contains("return '\\255\\255\\255\\255\\255\\255\\255\\255'")
  );
  assert!(!max_out.lua.contains("local function HGET"));
  assert!(!max_out.lua.contains("local function HSET"));
  assert!(!max_out.lua.contains("local function ZADD"));
  assert!(!max_out.lua.contains("local function ZREM"));
  assert!(!max_out.lua.contains("local function row_get"));
  assert!(!max_out.lua.contains("redis.call"));

  // ON CONFLICT DO NOTHING returning VOID uses row_ins_nx and returns nothing when conflicted.
  let do_nothing_out =
    compile_kv_str(SAMPLE_DDL, UID_SEED_SQL, &opt).expect("compile ON CONFLICT DO NOTHING");
  assert!(do_nothing_out.lua.contains("row_ins_nx(T_uid"));
  assert!(do_nothing_out.lua.contains("if not ins_1 then return end"));

  // More than 64 indexes must be rejected.
  let mut many_idx_ddl =
    String::from("CREATE TABLE m_t (id u64 NOT NULL PRIMARY KEY, v u64 NOT NULL);\n");
  for i in 0..65 {
    many_idx_ddl.push_str(&format!("CREATE INDEX m_t_idx_{i} ON m_t (v ASC);\n"));
  }
  let err = compile_kv_str(&many_idx_ddl, M_NOOP_SQL, &opt).unwrap_err();
  assert!(matches!(err, Error::Plan { .. }));

  // Reject $0 in the lexer, before planning.
  let err = compile_kv_str(
    SAMPLE_DDL,
    "CREATE FUNCTION bad_p0() RETURNS u64 LANGUAGE sql STABLE AS $$ SELECT $0::u64; $$;",
    &opt,
  )
  .unwrap_err();
  assert!(matches!(err, Error::Lex { .. }));

  let ambig_ddl = "CREATE TABLE a1 (id u64 NOT NULL PRIMARY KEY, v u64 NOT NULL);\nCREATE TABLE a2 (id u64 NOT NULL PRIMARY KEY, v u64 NOT NULL);\nCREATE INDEX a2_v_idx ON a2 (v ASC);";
  let err = compile_kv_str(
    ambig_ddl,
    "CREATE FUNCTION bad_amb(p_id u64) RETURNS u64 LANGUAGE sql STABLE AS $$ SELECT a1.id FROM a1 JOIN a2 ON a2.id = a1.id WHERE a1.id = p_id AND v = 1; $$;",
    &opt,
  )
  .unwrap_err();
  assert!(matches!(err, Error::Plan { .. }));

  // DDL accepts both WITH ... INCLUDE ... and INCLUDE ... WITH ..., deduplicates INCLUDE,
  //     folds u128 > i128::MAX, handles truncated tuple is_const_empty & GtZero tuple partial_implied.
  let idx_ddl = "
CREATE TABLE ix_t (
  id u64 NOT NULL PRIMARY KEY,
  a u32 NOT NULL,
  b u32 NOT NULL,
  c u32 NOT NULL,
  extra TEXT NOT NULL DEFAULT ''
);
CREATE INDEX ix_with_inc ON ix_t (a ASC, b ASC) WITH (fillfactor = 90) INCLUDE (c, c);
CREATE INDEX ix_inc_with ON ix_t (b ASC, c ASC) INCLUDE (a) WITH (fillfactor = 90);
CREATE INDEX ix_part_tuple ON ix_t (a ASC, b ASC) WHERE a > 0;
";
  let idx_fn_sql = "
CREATE FUNCTION ix_ins(p_id u64, p_a u32, p_b u32, p_c u32) RETURNS u64 LANGUAGE sql AS $$
  INSERT INTO ix_t (id, a, b, c) VALUES (p_id, p_a, p_b, p_c) RETURNING id;
$$;
CREATE FUNCTION ix_u128_fold() RETURNS BOOL LANGUAGE sql IMMUTABLE AS $$
  SELECT 170141183460469231731687303715884105729::u128 = 170141183460469231731687303715884105729::u128;
$$;
-- @bounded
CREATE FUNCTION ix_cover_c(p_a u32, p_b u32) RETURNS SETOF u32 LANGUAGE sql STABLE AS $$
  SELECT c FROM ix_t WHERE a = p_a AND b = p_b ORDER BY a, b, id;
$$;
-- @bounded
CREATE FUNCTION ix_trunc_tuple(p_a u32) RETURNS SETOF u64 LANGUAGE sql STABLE AS $$
  SELECT id FROM ix_t WHERE a = p_a AND (b, extra) > (5::u32, 'a') AND b <= 5::u32 ORDER BY a, b, id;
$$;
-- @bounded
CREATE FUNCTION ix_part_gtzero_unsafe(p_b u32) RETURNS SETOF u64 LANGUAGE sql STABLE AS $$
  SELECT id FROM ix_t WHERE (a, b) > (0::u32, p_b) ORDER BY a, b, id;
$$;
-- @bounded
CREATE FUNCTION ix_part_gtzero_safe(p_b u32) RETURNS SETOF u64 LANGUAGE sql STABLE AS $$
  SELECT id FROM ix_t WHERE (a, b) > (1::u32, p_b) ORDER BY a, b, id;
$$;
";
  let ix_out = compile_kv_str(idx_ddl, idx_fn_sql, &opt)
    .expect("compile INCLUDE/WITH dedup, u128 fold, tuple ranges");
  let zadd_with_inc = ix_out
    .lua
    .lines()
    .find(|l| l.contains("ZADD('i:ix_with_inc'"))
    .expect("ZADD for ix_with_inc");
  assert!(zadd_with_inc.ends_with("r.c)"));
  assert!(!zadd_with_inc.contains("r.c .. r.c"));
  assert!(ix_out.lua.contains("reg_ro('ix_u128_fold'"));
  let unsafe_start = ix_out.lua.find("reg_ro('ix_part_gtzero_unsafe'").unwrap();
  let safe_start = ix_out.lua.find("reg_ro('ix_part_gtzero_safe'").unwrap();
  assert!(!ix_out.lua[unsafe_start..safe_start].contains("i:ix_part_tuple"));
  assert!(ix_out.lua[safe_start..].contains("zscan('i:ix_part_tuple'"));
  assert!(ix_out.lua.contains("zscan('i:ix_with_inc'"));

  // Verify raw.rs Option<T> inference on nullable scalar paths via gen_all.
  let tmp_raw = migration_fixture("base0_gen_raw_nullable", "rt", "rt")?;
  fs::write(tmp_raw.join("sql/up/site/01_init.sql"), "-- init")?;
  fs::write(tmp_raw.join("sql/up/site0/01_init.sql"), "-- init")?;
  fs::write(
    tmp_raw.join("mod/rt/ddl/rt.sql"),
    "CREATE TABLE rt (id u64 NOT NULL PRIMARY KEY, opt TEXT, opt_u TEXT);\nCREATE UNIQUE INDEX rt_u_uidx ON rt (opt_u);\n",
  )?;
  for (file, sql) in [
    (
      "cnt_off.sql",
      "CREATE FUNCTION rt_cnt_off(p_off BIGINT) RETURNS u64 LANGUAGE sql STABLE AS $$ SELECT count(*)::u64 FROM rt OFFSET p_off; $$;",
    ),
    (
      "exists_filt.sql",
      "CREATE FUNCTION rt_exists_filt(p_id u64) RETURNS BOOL LANGUAGE sql STABLE AS $$ SELECT EXISTS(SELECT 1 FROM rt WHERE id = p_id) FROM rt WHERE id = p_id; $$;",
    ),
    (
      "strict_ip.sql",
      "CREATE FUNCTION rt_strict_ip(p_ip INET) RETURNS BOOL LANGUAGE sql IMMUTABLE STRICT AS $$ SELECT true; $$;",
    ),
    (
      "oc_sel_opt.sql",
      "CREATE FUNCTION rt_oc_sel_opt(p_id u64, p_u TEXT) RETURNS TEXT LANGUAGE sql AS $$ INSERT INTO rt (id, opt, opt_u) VALUES (p_id, 'hi', p_u) ON CONFLICT (opt_u) DO SELECT RETURNING opt; $$;",
    ),
    (
      "empty_ins_cte.sql",
      "CREATE FUNCTION rt_empty_ins_cte(p_id u64, p_u TEXT) RETURNS u64 LANGUAGE sql AS $$ WITH ins1 AS (INSERT INTO rt (id, opt_u) VALUES (p_id, p_u) ON CONFLICT (opt_u) DO NOTHING RETURNING id AS x), ins2 AS (INSERT INTO rt (id, opt) SELECT ins1.x, 'v' FROM ins1 RETURNING id AS y) SELECT ins2.y FROM ins2; $$;",
    ),
    (
      "lim_param.sql",
      "CREATE FUNCTION rt_lim_param(p_lim BIGINT) RETURNS u64 LANGUAGE sql STABLE AS $$ SELECT 1::u64 LIMIT p_lim; $$;",
    ),
    (
      "lim_zero.sql",
      "CREATE FUNCTION rt_lim_zero() RETURNS u64 LANGUAGE sql STABLE AS $$ SELECT 1::u64 LIMIT 0; $$;",
    ),
    (
      "off_param.sql",
      "CREATE FUNCTION rt_off_param(p_off BIGINT) RETURNS u64 LANGUAGE sql STABLE AS $$ SELECT 1::u64 OFFSET p_off; $$;",
    ),
  ] {
    fs::write(tmp_raw.join("mod/rt/fn/rt").join(file), sql)?;
  }
  gen_all(&tmp_raw)?;
  let raw_rs = fs::read_to_string(tmp_raw.join("site_db/src/raw_gen.rs"))?;
  assert!(
    raw_rs.contains("fn rt_cnt_off(&self, off: i64) -> impl Future<Output = Result<Option<u64>")
  );
  assert!(
    raw_rs
      .contains("fn rt_exists_filt(&self, id: u64) -> impl Future<Output = Result<Option<bool>")
  );
  assert!(raw_rs.contains(
    "fn rt_strict_ip(&self, ip: Option<IpAddr>) -> impl Future<Output = Result<Option<bool>"
  ));
  assert!(raw_rs.contains(
    "fn rt_oc_sel_opt(&self, id: u64, u: &str) -> impl Future<Output = Result<Option<String>"
  ));
  assert!(raw_rs.contains(
    "fn rt_empty_ins_cte(&self, id: u64, u: &str) -> impl Future<Output = Result<Option<u64>"
  ));
  assert!(
    raw_rs.contains("fn rt_lim_param(&self, lim: i64) -> impl Future<Output = Result<Option<u64>")
  );
  assert!(raw_rs.contains("fn rt_lim_zero(&self) -> impl Future<Output = Result<Option<u64>"));
  assert!(
    raw_rs.contains("fn rt_off_param(&self, off: i64) -> impl Future<Output = Result<Option<u64>")
  );
  OK
}

#[test]
fn test_gen_pg_and_fn_path_validation() -> Void {
  let tmp_root = TestDir::new("base0_gen_pg_check")?;
  fs::create_dir_all(tmp_root.join("mod/uid/ddl"))?;
  fs::create_dir_all(tmp_root.join("mod/uid/fn/uid"))?;
  fs::create_dir_all(tmp_root.join("sql/up/site"))?;
  fs::write(
    tmp_root.join("sql/up/site/02_init.sql"),
    "-- mock migration",
  )?;
  fs::write(
    tmp_root.join("mod/uid/fn/uid/wrong.sql"),
    "CREATE FUNCTION uid_other(p_x u64) RETURNS u64 LANGUAGE sql STABLE AS $$ SELECT p_x; $$;",
  )?;
  let err = gen_pg(&tmp_root).unwrap_err();
  assert!(matches!(err, Error::Check(_)));
  OK
}

#[test]
fn test_raw_signature_inference_for_site_and_site0() -> Void {
  let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("..");
  let tmp_raw = TestDir::new("base0_raw_site_infer")?;
  fs::create_dir_all(tmp_raw.join("sql"))?;
  // The host also emits opted-in module contracts. Never rewrite a developer's checkout.
  fn copy_input(src: &Path, dest: &Path) -> io::Result<()> {
    fs::create_dir_all(dest)?;
    for entry in fs::read_dir(src)? {
      let entry = entry?;
      let target = dest.join(entry.file_name());
      if entry.file_type()?.is_dir() {
        copy_input(&entry.path(), &target)?;
      } else if entry.file_type()?.is_file() {
        fs::copy(entry.path(), target)?;
      }
    }
    Ok(())
  }
  for name in ["iam", "audit", "mig"] {
    let src = root.join("mod").join(name);
    let dest = tmp_raw.join("mod").join(name);
    for dir in ["ddl", "fn", "trigger"] {
      if !src.join(dir).exists() {
        continue;
      }
      copy_input(&src.join(dir), &dest.join(dir))?;
    }
    fs::copy(src.join("mod.nt"), dest.join("mod.nt"))?;
  }
  fs::create_dir_all(tmp_raw.join("mod/ctl/ddl"))?;
  fs::create_dir_all(tmp_raw.join("mod/ctl/fn/ctl"))?;
  fs::create_dir_all(tmp_raw.join("mod/ctl/fn/ctl_user"))?;
  fs::create_dir_all(tmp_raw.join("mod/ctl/trigger/ctl_user"))?;
  fs::write(
    tmp_raw.join("mod/ctl/mod.nt"),
    "name: ctl\nscope: site0\ndepends:\n  - audit\nwrites:\n  - audit_log\n  - audit_action\n",
  )?;
  fs::write(
    tmp_raw.join("mod/ctl/ddl/ctl.sql"),
    "CREATE SEQUENCE ctl_id_seq AS BIGINT;\nCREATE TABLE ctl (id u64 NOT NULL DEFAULT (nextval('ctl_id_seq')::u64) PRIMARY KEY, owner_uid u64 NOT NULL, tier u32 NOT NULL, name TEXT NOT NULL);\nCREATE TABLE ctl_user (id u64 NOT NULL PRIMARY KEY, ctl_id u64 NOT NULL, uid u64 NOT NULL, role u8 NOT NULL);\nCREATE UNIQUE INDEX ctl_user_uidx ON ctl_user (ctl_id, uid);\n",
  )?;
  fs::write(
    tmp_raw.join("mod/ctl/fn/ctl/get.sql"),
    "CREATE FUNCTION ctl_get(p_id u64) RETURNS TABLE(id u64, owner_uid u64, tier u32, name TEXT) LANGUAGE sql AS $$ SELECT id, owner_uid, tier, name FROM ctl WHERE id = p_id; $$;",
  )?;
  fs::write(
    tmp_raw.join("mod/ctl/fn/ctl_user/get.sql"),
    "CREATE FUNCTION ctl_user_get(p_ctl_id u64, p_uid u64) RETURNS u8 LANGUAGE sql AS $$ SELECT role FROM ctl_user WHERE ctl_id = p_ctl_id AND uid = p_uid; $$;",
  )?;
  fs::write(
    tmp_raw.join("mod/ctl/trigger/ctl_user/rm.sql"),
    "CREATE FUNCTION ctl_user_rm_apply(p_ctl_id u64, p_uid u64) RETURNS bool LANGUAGE sql AS $$ WITH r AS (DELETE FROM ctl_user WHERE ctl_id = p_ctl_id AND uid = p_uid RETURNING 1) SELECT EXISTS(SELECT 1 FROM r); $$;",
  )?;
  gen_all(&tmp_raw)?;
  let host = fs::read_to_string(tmp_raw.join("site_db/src/raw_gen.rs"))?;
  let mut site_rs = String::new();
  for name in ["iam", "audit", "mig"] {
    assert!(host.contains(&format!("pub use base0_{name}_raw::raw::")));
    site_rs.push_str(&fs::read_to_string(
      tmp_raw.join(format!("mod/{name}/src/raw_gen.rs")),
    )?);
  }
  let site0_rs = fs::read_to_string(tmp_raw.join("trait/src/site0_raw_gen.rs"))?;
  let pg = fs::read_to_string(tmp_raw.join("sql/gen/site_fn.sql"))?;
  assert!(pg.contains("NEW.result := public.iam_uid_add_apply(NEW.p_name)"));
  assert!(!site_rs.contains("iam_uid_add_apply"));
  assert!(site_rs.contains("fn iam_uid_rename(&self, uid: u64, name: &str) -> impl Future<Output = Result<bool, Self::Err>>;"));
  let delete = tmp_raw.join("mod/iam/fn/iam_uid/rm.sql");
  fs::write(
    &delete,
    "CREATE FUNCTION iam_uid_rm(p_uid u64) RETURNS void LANGUAGE sql AS $$ DELETE FROM iam_uid WHERE id=p_uid; $$;",
  )?;
  assert!(
    gen_all(&tmp_raw)
      .unwrap_err()
      .to_string()
      .contains("permanent table iam_uid")
  );
  fs::remove_file(delete)?;
  // A CTE hidden under a read-shaped result still mutates business data.
  let bypass = tmp_raw.join("mod/iam/fn/iam_uid/bypass.sql");
  fs::write(
    &bypass,
    "CREATE FUNCTION iam_uid_bypass(p_uid u64) RETURNS bool LANGUAGE sql AS $$
       WITH r AS (UPDATE iam_uid SET name = 'x' WHERE id = p_uid RETURNING 1)
       SELECT EXISTS(SELECT 1 FROM r); $$;",
  )?;
  let err = gen_all(&tmp_raw).unwrap_err().to_string();
  assert!(
    err.contains("outside trigger/") && err.contains("iam_uid_bypass"),
    "{err}"
  );
  fs::remove_file(bypass)?;
  // A bootstrap function name cannot exempt writes to unrelated tables.
  let record = tmp_raw.join("mod/mig/fn/mig/record.sql");
  let init = fs::read_to_string(&record)?;
  fs::write(
    &record,
    "CREATE FUNCTION mig_record(p_scope u8, p_ver u32) RETURNS void LANGUAGE sql AS $$
       UPDATE iam_uid SET name = 'x' WHERE id = 1::u64; $$;",
  )?;
  let err = gen_all(&tmp_raw).unwrap_err().to_string();
  assert!(
    err.contains("outside trigger/") && err.contains("iam_uid"),
    "{err}"
  );
  fs::write(record, init)?;
  // A conditional write must report whether a row was affected.
  let rm = tmp_raw.join("mod/ctl/trigger/ctl_user/rm.sql");
  let original = fs::read_to_string(&rm)?;
  fs::write(
    &rm,
    "CREATE FUNCTION ctl_user_rm_apply(p_ctl_id u64, p_uid u64) RETURNS void LANGUAGE sql AS $$
       DELETE FROM ctl_user WHERE ctl_id = p_ctl_id AND uid = p_uid; $$;",
  )?;
  assert!(
    gen_all(&tmp_raw)
      .unwrap_err()
      .to_string()
      .contains("invalid audit handler")
  );
  fs::write(rm, original)?;
  let handler = tmp_raw.join("mod/iam/trigger/iam_uid/rename.sql");
  let valid = fs::read_to_string(&handler)?;
  fs::write(
    &handler,
    valid.replace("SELECT EXISTS(SELECT 1 FROM r)", "SELECT false"),
  )?;
  assert!(
    gen_all(&tmp_raw)
      .unwrap_err()
      .to_string()
      .contains("invalid audit handler")
  );
  fs::write(
    &handler,
    valid.replace("iam_uid_rename_apply", "iam_uid_rename"),
  )?;
  assert!(
    gen_all(&tmp_raw)
      .unwrap_err()
      .to_string()
      .contains("invalid audit handler")
  );

  assert!(site_rs.contains(
    "fn iam_uid_get(&self, uid: u64) -> impl Future<Output = Result<Option<(u64, String)>, Self::Err>>;"
  ));
  assert!(site_rs.contains("pub type IamAdminLiRow = (u64, u64, u64, u8);"));
  assert!(site_rs.contains(
    "fn iam_admin_li(&self) -> impl Future<Output = Result<Vec<IamAdminLiRow>, Self::Err>>;"
  ));
  assert!(
    site_rs.contains("fn iam_mail_bind(&self, uid: u64, host: &str, prefix: &str) -> impl Future<Output = Result<Option<u64>, Self::Err>>;")
  );
  assert!(
    site_rs.contains("fn iam_signed_sign_in(&self, device_id: u64, uid: u64) -> impl Future<Output = Result<u64, Self::Err>>;")
  );
  assert!(site_rs.contains(
    "pub type AuditLogByUidRow = (u64, u64, u64, u64, String, u64, u64, Option<IpAddr>, Vec<u8>, u8, u64, u64, u64);"
  ));
  assert!(site_rs.contains("pub type AuditLogByUidCursor = (u64, u64);"));
  assert!(site_rs.contains(
    "fn audit_log_by_uid(&self, uid: u64, after: Option<AuditLogByUidCursor>, limit: u32) -> impl Future<Output = Result<Page<AuditLogByUidRow, AuditLogByUidCursor>, Self::Err>>;"
  ));
  assert!(site_rs.contains(
    "fn mig_record(&self, scope: u8, ver: u32) -> impl Future<Output = Result<(), Self::Err>>;"
  ));
  assert!(
    site_rs.contains("fn audit_log_purge_before(&self, before_ts: u64, limit: i64) -> impl Future<Output = Result<u64, Self::Err>>;")
  );
  assert!(site0_rs.contains("pub type CtlGetRow = (u64, u64, u32, String);"));
  assert!(site0_rs.contains(
    "fn ctl_get(&self, id: u64) -> impl Future<Output = Result<Option<CtlGetRow>, Self::Err>>;"
  ));
  assert!(
    site0_rs.contains("fn ctl_user_get(&self, ctl_id: u64, uid: u64) -> impl Future<Output = Result<Option<u8>, Self::Err>>;")
  );
  OK
}

#[test]
fn test_rejects_ordered_pkin_batch_cte_and_dml_cte_insert_select() -> Void {
  let ddl = "CREATE TABLE t (id u64 NOT NULL PRIMARY KEY, v u64 NOT NULL);";
  let opt = Opt::new("test_plan_guard", 1);

  let guarded = "CREATE FUNCTION guarded(p_id u64) RETURNS bool LANGUAGE sql AS $$
    WITH g AS (SELECT p_id AS id WHERE p_id > 0::u64),
    w AS (INSERT INTO t (id, v) SELECT g.id, p_id FROM g RETURNING id)
    SELECT EXISTS(SELECT 1 FROM w); $$;";
  compile_kv_str(ddl, guarded, &opt)?;
  let shadow = format!("{ddl} CREATE TABLE g (id u64 NOT NULL PRIMARY KEY);");
  assert!(compile_kv_str(&shadow, &guarded.replace("FROM g", "FROM public.g"), &opt).is_err());
  for invalid in [
    guarded.replace("SELECT g.id, p_id FROM g", "VALUES (p_id, p_id)"),
    guarded.replace("FROM w", "FROM t"),
    guarded.replace("SELECT EXISTS", "SELECT NOT EXISTS"),
    guarded.replace("FROM w);", "FROM w) WHERE p_id > 1::u64;"),
  ] {
    assert!(compile_kv_str(ddl, &invalid, &opt).is_err(), "{invalid}");
  }
  let ord_pkin_sql =
    "CREATE FUNCTION f_bad_pkin_ord(p_a u64, p_b u64) RETURNS u64 LANGUAGE sql AS $$
    WITH b AS (SELECT id FROM t WHERE id IN (p_a, p_b) ORDER BY id DESC LIMIT 1),
    d AS (DELETE FROM t USING b WHERE t.id = b.id RETURNING 1)
    SELECT count(*)::u64 FROM d;
  $$;";
  assert!(compile_kv_str(ddl, ord_pkin_sql, &opt).is_err());

  let dml_ins_sql = "CREATE FUNCTION f_bad_ins_dml_cte(p_id u64) RETURNS u64 LANGUAGE sql AS $$
    WITH u AS (UPDATE t SET v = v + 1::u64 WHERE id = p_id RETURNING 1),
    ins AS (INSERT INTO t (id, v) SELECT p_id + 1::u64, 1::u64 FROM u RETURNING id)
    SELECT ins.id FROM ins;
  $$;";
  assert!(compile_kv_str(ddl, dml_ins_sql, &opt).is_err());
  OK
}

#[test]
fn test_query_guardrails_directives_and_stream_validation() -> Void {
  let ddl = "
CREATE TABLE st (
  id u64 NOT NULL PRIMARY KEY,
  a u32 NOT NULL,
  b u32 NOT NULL,
  opt_col u32,
  ip_col INET NOT NULL DEFAULT '127.0.0.1'::inet,
  tag TEXT NOT NULL DEFAULT ''
);
CREATE TABLE child (
  id u64 NOT NULL PRIMARY KEY,
  st_id u64 NOT NULL,
  label TEXT NOT NULL
);
CREATE INDEX child_st_idx ON child (st_id ASC, id ASC);
CREATE INDEX st_a_b_idx ON st (a ASC, b DESC, id ASC);
CREATE INDEX st_opt_idx ON st (opt_col ASC, id ASC);
CREATE INDEX st_ip_idx ON st (ip_col ASC, id ASC);
CREATE INDEX st_b_idx ON st (b ASC);
CREATE INDEX st_inc_idx ON st (a ASC, id ASC) INCLUDE (b);
";
  let opt = Opt::new("test_guard", 1);

  // 1. Unbounded multi-row rejection under default Policy::Error; allowed under Policy::Allow or directives.
  let unb_sql = "CREATE FUNCTION f_unb() RETURNS SETOF u64 LANGUAGE sql STABLE AS $$ SELECT id FROM st ORDER BY id; $$;";
  assert!(matches!(
    compile_kv_str(ddl, unb_sql, &opt),
    Err(Error::Plan { .. })
  ));
  assert!(
    compile_kv_str(
      ddl,
      unb_sql,
      &opt.clone().with_unbounded(UnboundedPolicy::Allow)
    )
    .is_ok()
  );
  assert!(
    compile_kv_str(
      ddl,
      "-- @bounded\nCREATE FUNCTION f_unb() RETURNS SETOF u64 LANGUAGE sql STABLE AS $$ SELECT id FROM st ORDER BY id; $$;",
      &opt
    )
    .is_ok()
  );

  // 2. Compile-time LIMIT / OFFSET constant bounds & overrides.
  let over_lim = "CREATE FUNCTION f_lim() RETURNS SETOF u64 LANGUAGE sql STABLE AS $$ SELECT id FROM st ORDER BY id LIMIT 1001; $$;";
  assert!(matches!(
    compile_kv_str(ddl, over_lim, &opt),
    Err(Error::Plan { .. })
  ));
  let over_lim_override = "-- @max_limit 2000\nCREATE FUNCTION f_lim() RETURNS SETOF u64 LANGUAGE sql STABLE AS $$ SELECT id FROM st ORDER BY id LIMIT 1001; $$;";
  assert!(compile_kv_str(ddl, over_lim_override, &opt).is_ok());
  let large_off = "CREATE FUNCTION f_off() RETURNS SETOF u64 LANGUAGE sql STABLE AS $$ SELECT id FROM st ORDER BY id LIMIT 10 OFFSET 100000; $$;";
  assert!(compile_kv_str(ddl, large_off, &opt).is_ok());
  let neg_off = "CREATE FUNCTION f_neg_off() RETURNS SETOF u64 LANGUAGE sql STABLE AS $$ SELECT id FROM st ORDER BY id LIMIT 10 OFFSET -1; $$;";
  assert!(matches!(
    compile_kv_str(ddl, neg_off, &opt),
    Err(Error::Plan { .. })
  ));
  let neg_lim = "CREATE FUNCTION f_neg() RETURNS SETOF u64 LANGUAGE sql STABLE AS $$ SELECT id FROM st ORDER BY id LIMIT -1; $$;";
  assert!(matches!(
    compile_kv_str(ddl, neg_lim, &opt),
    Err(Error::Plan { .. })
  ));

  // 3. Directive lex/parse errors.
  for bad_dir in [
    "-- @unknown\nCREATE FUNCTION f_x() RETURNS u64 LANGUAGE sql STABLE AS $$ SELECT 1::u64; $$;",
    "-- @bounded\n-- @bounded\nCREATE FUNCTION f_x() RETURNS u64 LANGUAGE sql STABLE AS $$ SELECT 1::u64; $$;",
    "-- @bounded\n-- @stream\nCREATE FUNCTION f_x() RETURNS SETOF u64 LANGUAGE sql STABLE AS $$ SELECT id FROM st ORDER BY id; $$;",
    "-- @max_limit 0\nCREATE FUNCTION f_x() RETURNS u64 LANGUAGE sql STABLE AS $$ SELECT 1::u64; $$;",
    "-- @bounded\nCREATE TABLE extra (id u64 NOT NULL PRIMARY KEY);",
  ] {
    assert!(
      compile_kv_str(ddl, bad_dir, &opt).is_err(),
      "expected error for directive case: {bad_dir}"
    );
  }

  // 4. Invalid -- @stream rejection cases.
  for bad_stream in [
    // Nullable cursor column
    "-- @stream\nCREATE FUNCTION s_null() RETURNS SETOF u64 LANGUAGE sql STABLE AS $$ SELECT id FROM st ORDER BY opt_col ASC, id ASC; $$;",
    // INET cursor column
    "-- @stream\nCREATE FUNCTION s_inet() RETURNS SETOF u64 LANGUAGE sql STABLE AS $$ SELECT id FROM st ORDER BY ip_col ASC, id ASC; $$;",
    // Missing PK tie-breaker for non-unique b index
    "-- @stream\nCREATE FUNCTION s_notot() RETURNS SETOF u64 LANGUAGE sql STABLE AS $$ SELECT id FROM st ORDER BY b ASC; $$;",
    // Explicit LIMIT forbidden on @stream
    "-- @stream\nCREATE FUNCTION s_lim() RETURNS SETOF u64 LANGUAGE sql STABLE AS $$ SELECT id FROM st ORDER BY id LIMIT 10; $$;",
    // DISTINCT forbidden on @stream
    "-- @stream\nCREATE FUNCTION s_dist() RETURNS SETOF u64 LANGUAGE sql STABLE AS $$ SELECT DISTINCT id FROM st ORDER BY id; $$;",
    // 1-to-many join forbidden on @stream
    "-- @stream\nCREATE FUNCTION s_join() RETURNS TABLE(id u64, cid u64) LANGUAGE sql STABLE AS $$ SELECT s.id, c.id FROM st s JOIN child c ON c.st_id = s.id ORDER BY s.id; $$;",
  ] {
    assert!(
      matches!(
        compile_kv_str(ddl, bad_stream, &opt),
        Err(Error::Plan { .. })
      ),
      "expected plan error for invalid @stream: {bad_stream}"
    );
  }

  // 5. base0_gen.nt NestedText config loader + PG *_FIRST/*_NEXT rendering (mixed dir & hidden sort col).
  let tmp = migration_fixture("base0_gen_stream_cfg", "st", "st")?;
  fs::write(
    tmp.join("mod/st/ddl/st.sql"),
    "
CREATE TABLE st (
  id u64 NOT NULL PRIMARY KEY,
  a u32 NOT NULL,
  b u32 NOT NULL,
  opt_col u32,
  ip_col INET NOT NULL DEFAULT '127.0.0.1'::inet,
  tag TEXT NOT NULL DEFAULT ''
);
CREATE INDEX st_a_b_idx ON st (a ASC, b DESC, id ASC);
",
  )?;
  fs::write(
    tmp.join("base0_gen.nt"),
    "query:\n  max_limit: 500\n  unbounded: error\n",
  )?;
  assert_eq!(
    load_query_cfg(&tmp)?,
    QueryCfg {
      max_limit: 500,
      unbounded: UnboundedPolicy::Error,
    }
  );
  // Partial / comment-only / empty base0_gen.nt cleanly fall back to defaults.
  fs::write(tmp.join("base0_gen.nt"), "# comment only\n\n")?;
  assert_eq!(load_query_cfg(&tmp)?, QueryCfg::default());
  fs::write(tmp.join("base0_gen.nt"), "query:\n  max_limit: 333\n")?;
  assert_eq!(
    load_query_cfg(&tmp)?,
    QueryCfg {
      max_limit: 333,
      unbounded: UnboundedPolicy::Error,
    }
  );
  fs::write(
    tmp.join("base0_gen.nt"),
    "query:\n  max_limit: 500\n  unbounded: error\n",
  )?;
  fs::write(
    tmp.join("mod/st/fn/st/mix_hidden.sql"),
    "-- @stream\nCREATE FUNCTION st_mix_hidden(p_min u32) RETURNS TABLE(id u64, tag TEXT) LANGUAGE sql STABLE AS $$\n  SELECT id, tag FROM st WHERE a >= p_min ORDER BY a ASC, b DESC, id ASC;\n$$;\n",
  )?;
  gen_all(&tmp)?;
  let sql_rs = fs::read_to_string(tmp.join("sql/src/lib.rs"))?;
  let raw_rs = fs::read_to_string(tmp.join("site_db/src/raw_gen.rs"))?;
  let stream = fs::read_to_string(tmp.join("sql/gen/site_stream.sql"))?;
  assert!(sql_rs.contains("SELECT * FROM public.st_mix_hidden_first($1, $2);"));
  assert!(sql_rs.contains("SELECT * FROM public.st_mix_hidden_next($1, $2, $3, $4, $5);"));
  assert!(stream.contains(
    "SELECT id, tag, a, b FROM public.st WHERE a >= $1 ORDER BY a ASC, b DESC, id ASC LIMIT $2;"
  ));
  assert!(stream.contains("SELECT id, tag, a, b FROM public.st WHERE (a >= $1) AND ((a > $3) OR (a = $3 AND b < $4) OR (a = $3 AND b = $4 AND id > $5)) ORDER BY a ASC, b DESC, id ASC LIMIT $2;"));
  assert!(raw_rs.contains("pub type StMixHiddenCursor = (u32, u32, u64);"));
  assert!(
    raw_rs.contains("r.get::<_, U32>(2).get(), r.get::<_, U32>(3).get(), r.get::<_, U64>(0).get()")
  );

  // Bad config rejects cleanly.
  for bad_nt in [
    "query:\n  max_limit: 0\n",
    "query:\n  max_offset: 10\n",
    "query:\n  unknown_key: 1\n",
    "unknown_sec:\n  a: 1\n",
  ] {
    fs::write(tmp.join("base0_gen.nt"), bad_nt)?;
    assert!(
      load_query_cfg(&tmp).is_err(),
      "expected error for: {bad_nt}"
    );
  }
  OK
}

#[test]
fn test_count_materialization_planner_and_pruning() -> Void {
  let opt = Opt::new("cm_plan", 1);

  // 1. ZSet pruning & index reuse: count-only index is pruned from Lua; Range reuses matching DDL index;
  //    COUNT(DISTINCT pk) and COUNT(DISTINCT nullable_unique) auto-downgrade with no refcount `cr:` keys.
  let prune_fns = r#"
CREATE FUNCTION p_cnt_flag(p_flag u8) RETURNS BIGINT LANGUAGE sql STABLE AS $$
  SELECT count(*) FROM cm_ev WHERE flag = p_flag;
$$;
CREATE FUNCTION p_cnt_score(p_org u32, p_lo BIGINT, p_hi BIGINT) RETURNS BIGINT LANGUAGE sql STABLE AS $$
  SELECT count(*) FROM cm_ev WHERE org = p_org AND score >= p_lo AND score < p_hi;
$$;
CREATE FUNCTION p_cnt_dist_id() RETURNS BIGINT LANGUAGE sql STABLE AS $$
  SELECT count(DISTINCT id) FROM cm_ev;
$$;
CREATE FUNCTION p_cnt_dist_code() RETURNS BIGINT LANGUAGE sql STABLE AS $$
  SELECT count(DISTINCT code) FROM cm_ev;
$$;
"#;
  let out = compile_kv_str(COUNT_DDL, prune_fns, &opt)?;
  assert!(
    !out.lua.contains("i:cm_ev_flag_only"),
    "unused count-only index must be pruned from Valkey z_mask"
  );
  assert!(
    out.lua.contains("i:cm_ev_org_score"),
    "matching DDL index must be maintained for Range reuse"
  );
  assert!(
    !out.lua.contains("cz:"),
    "Range view covered by cm_ev_org_score must not allocate synthetic cz: ZSet"
  );
  assert!(
    !out.lua.contains("cr:"),
    "UNIQUE/PK COUNT(DISTINCT ...) must auto-downgrade without refcount cr: keys"
  );

  // 2. Reject unsupported count SQL forms explicitly at compile time.
  let join_ddl = r#"
CREATE TABLE cm_child (
  id u64 NOT NULL PRIMARY KEY,
  ev_id u64 NOT NULL
);
CREATE INDEX cm_child_ev ON cm_child (ev_id);
"#;
  let comb_ddl = format!("{COUNT_DDL}\n{join_ddl}");
  for bad_fn in [
    // JOIN count(*)
    "CREATE FUNCTION b_join() RETURNS BIGINT LANGUAGE sql STABLE AS $$ SELECT count(*) FROM cm_ev e JOIN cm_child c ON c.ev_id = e.id; $$;",
    // >2-way OR
    "CREATE FUNCTION b_or3(a u32, b TEXT, c u8) RETURNS BIGINT LANGUAGE sql STABLE AS $$ SELECT count(*) FROM cm_ev WHERE org = a OR cat = b OR flag = c; $$;",
    // Non-count GROUP BY
    "CREATE FUNCTION b_grp_no_cnt() RETURNS SETOF u32 LANGUAGE sql STABLE AS $$ SELECT org FROM cm_ev GROUP BY org LIMIT 10; $$;",
    // Parameterized NOT IN
    "CREATE FUNCTION b_not_in(a TEXT, b TEXT) RETURNS BIGINT LANGUAGE sql STABLE AS $$ SELECT count(*) FROM cm_ev WHERE cat NOT IN (a, b); $$;",
    // Parameterized <>
    "CREATE FUNCTION b_ne(a TEXT) RETURNS BIGINT LANGUAGE sql STABLE AS $$ SELECT count(*) FROM cm_ev WHERE cat <> a; $$;",
    // Unbounded GROUP BY without LIMIT or @bounded
    "CREATE FUNCTION b_unbounded_grp() RETURNS TABLE(cat TEXT, n BIGINT) LANGUAGE sql STABLE AS $$ SELECT cat, count(*) FROM cm_ev GROUP BY cat; $$;",
  ] {
    assert!(
      matches!(
        compile_kv_str(&comb_ddl, bad_fn, &opt),
        Err(Error::Plan { .. })
      ),
      "expected compile-time rejection for count SQL: {bad_fn}"
    );
  }
  OK
}

#[test]
fn test_lock_diff_mig_nt() -> Void {
  let tmp = migration_fixture("base0_gen_lock_diff_mig_nt", "item", "item")?;

  fs::write(
    tmp.join("mod/item/ddl/item.sql"),
    r#"
CREATE TABLE item (
  id u64 NOT NULL PRIMARY KEY,
  code TEXT NOT NULL DEFAULT ''
);
"#,
  )?;
  fs::write(
    tmp.join("mod/item/fn/item/get.sql"),
    r#"
CREATE FUNCTION item_get(p_id u64) RETURNS TEXT LANGUAGE sql STABLE AS $$
  SELECT code FROM item WHERE id = p_id;
$$;
"#,
  )?;

  gen_all(&tmp)?;
  let site_lock_path = tmp.join("sql/lock/site.lock.nt");
  let raw_lock_nt = fs::read_to_string(&site_lock_path)?;
  assert!(raw_lock_nt.contains("layout_hash:"));
  assert!(
    !raw_lock_nt
      .trim_start_matches(|c: char| c != '{')
      .starts_with('{')
  );
  let lock_v1 = load_lock(&site_lock_path)?.expect("initial site.lock.nt");
  assert_eq!(lock_v1.version, 1);

  let site_raw = fs::read_to_string(tmp.join("site_db/src/raw_gen.rs"))?;
  assert!(site_raw.contains(&format!(
    "pub const LAYOUT_HASH: &str = \"{}\";",
    lock_v1.layout_hash
  )));

  // Mutate DDL: rename code -> slug, add score column + index + filtered count query.
  fs::write(
    tmp.join("mod/item/ddl/item.sql"),
    r#"
CREATE TABLE item (
  id u64 NOT NULL PRIMARY KEY,
  slug TEXT NOT NULL DEFAULT '',
  score u32 NOT NULL DEFAULT 0
);
CREATE INDEX item_score ON item (score);
"#,
  )?;
  fs::write(
    tmp.join("mod/item/fn/item/get.sql"),
    r#"
CREATE FUNCTION item_get(p_id u64) RETURNS TEXT LANGUAGE sql STABLE AS $$
  SELECT slug FROM item WHERE id = p_id;
$$;
"#,
  )?;
  fs::write(
    tmp.join("mod/item/fn/item/cnt_pos.sql"),
    r#"
CREATE FUNCTION item_cnt_pos() RETURNS BIGINT LANGUAGE sql STABLE AS $$
  SELECT count(*) FROM item WHERE score > 0;
$$;
"#,
  )?;

  // Unmigrated gen_all must fail because layout_hash changed at same version.
  assert!(gen_all(&tmp).is_err());

  let renames = vec![ColRename {
    table: "item".to_owned(),
    old: "code".to_owned(),
    new: "slug".to_owned(),
  }];
  let diffs = diff_workspace(&tmp, &renames)?;
  let site_diff = diffs.iter().find(|d| d.scope == "site").expect("site diff");
  assert!(site_diff.requires_shadow_swap());
  assert_eq!(site_diff.rewrite_tables.len(), 1);
  assert_eq!(site_diff.rewrite_tables[0].old_fixed_bytes, 0);
  assert_eq!(site_diff.rewrite_tables[0].new_fixed_bytes, 4);
  assert_eq!(site_diff.rewrite_tables[0].renamed_cols.len(), 1);
  assert_eq!(site_diff.rebuild_count_views.len(), 1);

  let migs = mig_workspace(&tmp, "add_score_slug", MigScope::Site, &renames, false)?;
  assert_eq!(migs.len(), 1);
  assert_eq!(migs[0].version, 2);
  assert!(migs[0].requires_shadow_swap);

  let pg_up = fs::read_to_string(&migs[0].sql_path)?;
  assert!(pg_up.contains("ALTER TABLE public.item RENAME COLUMN code TO slug;"));
  assert!(
    pg_up
      .contains("ALTER TABLE public.item ADD COLUMN IF NOT EXISTS score u32 DEFAULT 0 NOT NULL;")
  );
  assert!(pg_up.contains("_cnt_"));

  let kv_up = fs::read_to_string(&migs[0].kv_path)?;
  let kv_plan: KvMigPlan = serde_nt::from_str(&kv_up)?;
  assert!(kv_plan.requires_shadow_swap);
  assert_eq!(kv_plan.to_version, 2);
  assert_eq!(kv_plan.rewrite_tables.len(), 1);
  assert_eq!(kv_plan.rebuild_count_views.len(), 1);

  // gen_all now succeeds with bumped SITE_VER=2 and updated LAYOUT_HASH.
  gen_all(&tmp)?;
  let lock_v2 = load_lock(&site_lock_path)?.expect("updated site.lock.nt");
  assert_eq!(lock_v2.version, 2);
  let site_raw_v2 = fs::read_to_string(tmp.join("site_db/src/raw_gen.rs"))?;
  assert!(site_raw_v2.contains("pub const VER: u32 = 2;"));
  assert!(site_raw_v2.contains(&format!(
    "pub const LAYOUT_HASH: &str = \"{}\";",
    lock_v2.layout_hash
  )));

  OK
}

#[test]
fn test_diff_empty_str_inet_sequences_drops_and_pk_validation() -> Void {
  let tmp = migration_fixture("base0_gen_diff_edge_cases", "item", "item")?;

  // v1 schema: serial-backed table + count view + index.
  fs::write(
    tmp.join("mod/item/ddl/item.sql"),
    r#"
CREATE TABLE item (
  id u64 NOT NULL DEFAULT (nextval('item_id_seq')::u64) PRIMARY KEY,
  tag TEXT NOT NULL DEFAULT '',
  note TEXT,
  grp u32 NOT NULL DEFAULT 0
);
CREATE INDEX item_grp_idx ON item (grp, note);
"#,
  )?;
  fs::write(
    tmp.join("mod/item/fn/item/cnt.sql"),
    r#"
CREATE FUNCTION item_cnt(p_grp u32) RETURNS BIGINT LANGUAGE sql STABLE AS $$
  SELECT count(DISTINCT note) FROM item WHERE grp = p_grp;
$$;
"#,
  )?;
  gen_all(&tmp)?;
  let lock_v1 = load_lock(&tmp.join("sql/lock/site.lock.nt"))?.expect("v1 lock");

  // Unknown --rename table must be rejected before generating anything.
  assert!(
    diff_workspace(
      &tmp,
      &[ColRename {
        table: "nonexistent".to_owned(),
        old: "a".to_owned(),
        new: "b".to_owned(),
      }],
    )
    .is_err()
  );
  assert!(
    mig_workspace(
      &tmp,
      "bad_rename",
      MigScope::Site,
      &[ColRename {
        table: "nonexistent".to_owned(),
        old: "a".to_owned(),
        new: "b".to_owned(),
      }],
      false,
    )
    .is_err()
  );

  // v2 schema:
  // - add TEXT NOT NULL DEFAULT '' ("0x")
  // - add INET NOT NULL DEFAULT '127.0.0.1' ("0x047f000001")
  // - add TEXT NOT NULL without DEFAULT (None -> '-')
  // - change tag TEXT -> BYTEA (DROP DEFAULT -> convert_to -> SET DEFAULT)
  // - change note NULL -> NOT NULL DEFAULT 'n/a' (UPDATE NULL -> SET NOT NULL)
  // - add extra table using nextval sequence
  fs::write(
    tmp.join("mod/item/ddl/item.sql"),
    r#"
CREATE TABLE item (
  id u64 NOT NULL DEFAULT (nextval('item_id_seq')::u64) PRIMARY KEY,
  tag BYTEA NOT NULL DEFAULT 'a',
  note TEXT NOT NULL DEFAULT 'n/a',
  grp u32 NOT NULL DEFAULT 0,
  empty_col TEXT NOT NULL DEFAULT '',
  ip INET NOT NULL DEFAULT '127.0.0.1',
  req TEXT NOT NULL
);
CREATE TABLE item_extra (
  id u64 NOT NULL DEFAULT (nextval('item_extra_id_seq')::u64) PRIMARY KEY,
  v u32 NOT NULL DEFAULT 0
);
CREATE INDEX item_grp_idx ON item (grp, note);
"#,
  )?;
  fs::write(
    tmp.join("mod/item/fn/item/cnt.sql"),
    r#"
CREATE FUNCTION item_cnt(p_grp u32) RETURNS BIGINT LANGUAGE sql STABLE AS $$
  SELECT count(DISTINCT tag) FROM item WHERE grp = p_grp;
$$;
"#,
  )?;

  let migs = mig_workspace(&tmp, "v2_changes", MigScope::Site, &[], false)?;
  assert_eq!(migs.len(), 1);
  let kv_nt = fs::read_to_string(&migs[0].kv_path)?;
  let plan: KvMigPlan = serde_nt::from_str(&kv_nt)?;
  assert_eq!(plan.rewrite_tables.len(), 1);
  let new_cols = &plan.rewrite_tables[0].new_cols;
  assert_eq!(
    new_cols
      .iter()
      .find(|c| c.name == "empty_col")
      .and_then(|c| c.default_hex.as_deref()),
    Some("0x")
  );
  assert_eq!(
    new_cols
      .iter()
      .find(|c| c.name == "ip")
      .and_then(|c| c.default_hex.as_deref()),
    Some("0x047f000001")
  );
  assert_eq!(
    new_cols
      .iter()
      .find(|c| c.name == "req")
      .and_then(|c| c.default_hex.as_deref()),
    None
  );

  let pg_sql = fs::read_to_string(&migs[0].sql_path)?;
  let drop_cnt_pos = pg_sql
    .find("DROP TRIGGER IF EXISTS _cnt_ref_")
    .expect("drop old cnt triggers");
  let drop_idx_pos = pg_sql
    .find("DROP INDEX IF EXISTS public.item_grp_idx;")
    .expect("drop index before alter");
  let create_seq_pos = pg_sql
    .find("CREATE SEQUENCE IF NOT EXISTS public.item_extra_id_seq;")
    .expect("create sequence before table");
  let alter_type_pos = pg_sql
    .find("ALTER TABLE public.item ALTER COLUMN tag TYPE BYTEA USING convert_to(tag, 'UTF8');")
    .expect("convert_to on TEXT -> BYTEA");
  let drop_def_pos = pg_sql
    .find("ALTER TABLE public.item ALTER COLUMN tag DROP DEFAULT;")
    .expect("drop default before TYPE");
  let backfill_pos = pg_sql
    .find("UPDATE public.item SET note = 'n/a' WHERE note IS NULL;")
    .expect("backfill NULL before SET NOT NULL");
  let set_nn_pos = pg_sql
    .find("ALTER TABLE public.item ALTER COLUMN note SET NOT NULL;")
    .expect("set not null");
  let recreate_idx_pos = pg_sql
    .find("CREATE INDEX IF NOT EXISTS item_grp_idx ON public.item")
    .expect("recreate index after alter");
  let owned_seq_pos = pg_sql
    .find("ALTER SEQUENCE public.item_extra_id_seq OWNED BY public.item_extra.id;")
    .expect("sequence owned by after table");

  assert!(drop_cnt_pos < alter_type_pos);
  assert!(drop_idx_pos < alter_type_pos);
  assert!(drop_def_pos < alter_type_pos);
  assert!(create_seq_pos < owned_seq_pos);
  assert!(backfill_pos < set_nn_pos);
  assert!(alter_type_pos < recreate_idx_pos);

  // Check emit_pg_mig_sql can be invoked cleanly with lock_v1 too & PK change rejects cleanly.
  let mut bad_lock = lock_v1.clone();
  bad_lock.tables[0].pk_ty = "u32".to_owned();
  assert!(diff_locks(&lock_v1, &bad_lock, &[]).is_err());

  // Check numeric migration ordering (`2_...` < `10_...`) and duplicate version detection.
  gen_pg(&tmp)?;
  fs::write(tmp.join("sql/up/site/10_tenth.sql"), "-- tenth\n")?;
  gen_pg(&tmp)?;
  let sql_lib = fs::read_to_string(tmp.join("sql/src/lib.rs"))?;
  let p2 = sql_lib
    .find("2_v2_changes.sql")
    .expect("2_v2_changes in lib.rs");
  let p10 = sql_lib.find("10_tenth.sql").expect("10_tenth in lib.rs");
  assert!(p2 < p10, "expected numeric ordering 2 < 10:\n{sql_lib}");
  assert!(sql_lib.contains("ver: 10,"));

  fs::write(tmp.join("sql/up/site/10_dup.sql"), "-- dup\n")?;
  assert!(gen_pg(&tmp).is_err(), "duplicate version 10 must error");
  let _ = emit_pg_mig_sql(
    "noop",
    1,
    &lock_v1,
    &diff_locks(&lock_v1, &lock_v1, &[])?,
    &lock_v1,
    &PgMigCtx::default(),
  );

  OK
}

#[test]
fn test_round2_diff_and_compiler_guards() -> Void {
  use base0_gen::compile_kv_mig_str;

  let cfg = QueryCfg::default();

  // H6: BYTEA \x... hex literal validation.
  let bytea_ddl = "CREATE TABLE btbl (id u64 NOT NULL PRIMARY KEY, data BYTEA NOT NULL);";
  for bad_sql in [
    "CREATE FUNCTION b_odd() RETURNS BYTEA LANGUAGE sql STABLE AS $$ SELECT '\\x1'::BYTEA; $$;",
    "CREATE FUNCTION b_nonhex() RETURNS BYTEA LANGUAGE sql STABLE AS $$ SELECT '\\xzz'::BYTEA; $$;",
  ] {
    assert!(
      compile_kv_str(bytea_ddl, bad_sql, &Opt::new("t_b", 1).with_query(cfg)).is_err(),
      "invalid BYTEA hex literal must be rejected: {bad_sql}"
    );
  }
  assert!(
    compile_kv_str(
      bytea_ddl,
      "CREATE FUNCTION b_ok() RETURNS BYTEA LANGUAGE sql STABLE AS $$ SELECT '\\x01ab'::BYTEA; $$;",
      &Opt::new("t_b", 1).with_query(cfg),
    )
    .is_ok()
  );

  // H1, M2, M3: active_pk_zset diff + pg_include_cols isolation from KV-pruned include_cols + KV-only index rebuild.
  let ddl_h1 = r#"
CREATE TABLE item (
  id u64 NOT NULL PRIMARY KEY,
  grp u32 NOT NULL DEFAULT 0,
  val u32 NOT NULL DEFAULT 0,
  extra u32 NOT NULL DEFAULT 0,
  note TEXT NOT NULL DEFAULT ''
);
CREATE INDEX item_grp_idx ON item (grp) INCLUDE (val, extra);
"#;
  let fn_v1 = r#"
CREATE FUNCTION item_get(p_id u64) RETURNS TEXT LANGUAGE sql STABLE AS $$
  SELECT note FROM item WHERE id = p_id;
$$;
CREATE FUNCTION item_by_grp(p_grp u32) RETURNS BIGINT LANGUAGE sql STABLE AS $$
  SELECT id FROM item WHERE grp = p_grp LIMIT 1;
$$;
"#;
  let fn_v2 = r#"
CREATE FUNCTION item_get(p_id u64) RETURNS TEXT LANGUAGE sql STABLE AS $$
  SELECT note FROM item WHERE id = p_id;
$$;
CREATE FUNCTION item_by_grp(p_grp u32) RETURNS u32 LANGUAGE sql STABLE AS $$
  SELECT val FROM item WHERE grp = p_grp LIMIT 1;
$$;
-- @stream
CREATE FUNCTION item_stream()
RETURNS TABLE(id u64, note TEXT) LANGUAGE sql STABLE AS $$
  SELECT id, note FROM item ORDER BY id;
$$;
"#;
  let (_, lock1) = compile_kv_mig_str(ddl_h1, fn_v1, "syn", "s_mig", &Opt::new("syn", 1))?;
  let (_, lock2) = compile_kv_mig_str(ddl_h1, fn_v2, "syn", "s_mig", &Opt::new("syn", 2))?;
  assert!(!lock1.tables[0].active_pk_zset);
  assert!(lock2.tables[0].active_pk_zset);
  assert!(lock1.indexes[0].include_cols.is_empty());
  assert_eq!(
    lock1.indexes[0].pg_include_cols,
    vec!["val".to_owned(), "extra".to_owned()]
  );
  assert_eq!(lock2.indexes[0].include_cols, vec!["val".to_owned()]);
  assert_eq!(
    lock2.indexes[0].pg_include_cols,
    vec!["val".to_owned(), "extra".to_owned()]
  );

  let d_up = diff_locks(&lock1, &lock2, &[])?;
  assert_eq!(d_up.rebuild_pk_scans, vec!["item".to_owned()]);
  assert!(
    d_up
      .rebuild_indexes
      .iter()
      .any(|i| i.name == "item_grp_idx")
  );
  let pg_up = emit_pg_mig_sql("v2", 2, &lock1, &d_up, &lock2, &PgMigCtx::default());
  assert!(
    !pg_up.contains("DROP INDEX IF EXISTS public.item_grp_idx"),
    "KV-only include/rebuild must not drop PG index:\n{pg_up}"
  );
  let mut no_idx_prev = lock1.clone();
  no_idx_prev.indexes.clear();
  let d_create = diff_locks(&no_idx_prev, &lock2, &[])?;
  let pg_create = emit_pg_mig_sql(
    "v2",
    2,
    &no_idx_prev,
    &d_create,
    &lock2,
    &PgMigCtx::default(),
  );
  assert!(
    pg_create.contains("INCLUDE (val, extra)"),
    "PG CREATE INDEX must emit full pg_include_cols even when KV pruned include_cols:\n{pg_create}"
  );
  let d_down = diff_locks(&lock2, &lock1, &[])?;
  assert_eq!(d_down.drop_keys, vec!["pk:item".to_owned()]);

  // M3: site0 lock holding index on a non-owned (site) table must not emit PG index DDL.
  let mut foreign_next = lock1.clone();
  foreign_next.tables.clear();
  let mut foreign_prev = foreign_next.clone();
  foreign_prev.indexes.clear();
  let foreign_diff = diff_locks(&foreign_prev, &foreign_next, &[])?;
  let foreign_pg = emit_pg_mig_sql(
    "s0",
    2,
    &foreign_prev,
    &foreign_diff,
    &foreign_next,
    &PgMigCtx::default(),
  );
  assert!(
    !foreign_pg.contains("CREATE INDEX") && !foreign_pg.contains("DROP INDEX"),
    "PG DDL must not manage indexes on tables outside lock.tables:\n{foreign_pg}"
  );

  // H3 + H4: quote-aware :: in DEFAULT, drop-before-rename, cycle rename, and unsupported cast rejection.
  let ddl_c1 = r#"
CREATE TABLE item (
  id u64 NOT NULL PRIMARY KEY,
  a u32 NOT NULL DEFAULT 1,
  b u32 NOT NULL DEFAULT 2,
  x u32 NOT NULL DEFAULT 3,
  y u32 NOT NULL DEFAULT 4
);
"#;
  let ddl_c2 = r#"
CREATE TABLE item (
  id u64 NOT NULL PRIMARY KEY,
  b u32 NOT NULL DEFAULT 1,
  x u32 NOT NULL DEFAULT 4,
  y u32 NOT NULL DEFAULT 3,
  ip6 INET NOT NULL DEFAULT '::1'::INET,
  tag2 TEXT NOT NULL DEFAULT 'a::b'::TEXT
);
"#;
  let (_, c_lock1) = compile_kv_mig_str(ddl_c1, "", "syn", "s_mig", &Opt::new("syn", 1))?;
  let (_, c_lock2) = compile_kv_mig_str(ddl_c2, "", "syn", "s_mig", &Opt::new("syn", 2))?;
  let renames = vec![
    ColRename {
      table: "item".to_owned(),
      old: "a".to_owned(),
      new: "b".to_owned(),
    },
    ColRename {
      table: "item".to_owned(),
      old: "x".to_owned(),
      new: "y".to_owned(),
    },
    ColRename {
      table: "item".to_owned(),
      old: "y".to_owned(),
      new: "x".to_owned(),
    },
  ];
  let c_diff = diff_locks(&c_lock1, &c_lock2, &renames)?;
  assert_eq!(c_diff.rewrite_tables[0].dropped_cols, vec!["b".to_owned()]);
  let c_plan = c_diff.to_kv_mig_plan(2);
  let new_cols = &c_plan.rewrite_tables[0].new_cols;
  assert_eq!(
    new_cols
      .iter()
      .find(|c| c.name == "ip6")
      .and_then(|c| c.default_hex.as_deref()),
    Some("0x1000000000000000000000000000000001")
  );
  assert_eq!(
    new_cols
      .iter()
      .find(|c| c.name == "tag2")
      .and_then(|c| c.default_hex.as_deref()),
    Some("0x613a3a62")
  );
  let c_pg = emit_pg_mig_sql("v2", 2, &c_lock1, &c_diff, &c_lock2, &PgMigCtx::default());
  let drop_b_pos = c_pg
    .find("ALTER TABLE public.item DROP COLUMN IF EXISTS b;")
    .expect("drop replaced column b");
  let rename_a_b_pos = c_pg
    .find("ALTER TABLE public.item RENAME COLUMN a TO b;")
    .expect("rename a -> b after drop b");
  assert!(
    drop_b_pos < rename_a_b_pos,
    "DROP b must precede RENAME a TO b:\n{c_pg}"
  );
  assert!(
    c_pg.contains("_b0_tmp_0"),
    "swap rename cycle must use temp column:\n{c_pg}"
  );

  // H4: unsupported INET -> TEXT cast rejected.
  let mut bad_cast_lock = c_lock2.clone();
  bad_cast_lock.tables[0]
    .cols
    .iter_mut()
    .find(|c| c.name == "ip6")
    .expect("ip6 col")
    .ty = "TEXT".to_owned();
  assert!(diff_locks(&c_lock2, &bad_cast_lock, &[]).is_err());

  // M4 + H7: version 0 rejected + atomic mig_workspace rollback when site0 fails.
  let tmp = migration_fixture("base0_gen_round2_atomic", "t1", "")?;
  fs::write(
    tmp.join("mod/t1/ddl/t1.sql"),
    "CREATE TABLE t1 (id u64 NOT NULL PRIMARY KEY, v u32 NOT NULL DEFAULT 0);",
  )?;
  fs::write(
    tmp.join("mod/s0/ddl/s0.sql"),
    "CREATE TABLE s0 (id u64 NOT NULL PRIMARY KEY, ip INET NOT NULL DEFAULT '::1');",
  )?;
  gen_all(&tmp)?;

  fs::write(tmp.join("sql/up/site/0_bad.sql"), "-- zero\n")?;
  assert!(gen_pg(&tmp).is_err(), "migration ver=0 must be rejected");
  fs::remove_file(tmp.join("sql/up/site/0_bad.sql"))?;

  let orig_site_lock = fs::read_to_string(tmp.join("sql/lock/site.lock.nt"))?;
  let orig_site0_lock = fs::read_to_string(tmp.join("sql/lock/site0.lock.nt"))?;
  // Valid change in site, invalid INET -> TEXT change in site0.
  fs::write(
    tmp.join("mod/t1/ddl/t1.sql"),
    "CREATE TABLE t1 (id u64 NOT NULL PRIMARY KEY, v u32 NOT NULL DEFAULT 0, extra u32 NOT NULL DEFAULT 1);",
  )?;
  fs::write(
    tmp.join("mod/s0/ddl/s0.sql"),
    "CREATE TABLE s0 (id u64 NOT NULL PRIMARY KEY, ip TEXT NOT NULL DEFAULT '::1');",
  )?;
  assert!(
    mig_workspace(&tmp, "atomic_fail", MigScope::All, &[], false).is_err(),
    "site0 failure must abort mig_workspace"
  );
  assert_eq!(fs::read_dir(tmp.join("sql/up/site"))?.count(), 0);
  assert_eq!(fs::read_dir(tmp.join("sql/up/site0"))?.count(), 0);
  assert_eq!(
    fs::read_to_string(tmp.join("sql/lock/site.lock.nt"))?,
    orig_site_lock
  );
  assert_eq!(
    fs::read_to_string(tmp.join("sql/lock/site0.lock.nt"))?,
    orig_site0_lock
  );

  OK
}

#[test]
fn test_round3_edge_cases() -> Void {
  use base0_gen::compile_kv_mig_str;

  let cfg = QueryCfg::default();

  // High #3, High #5, Medium #8, Low #10:
  // - rename-away `b -> c` + new column `b` gets DEFAULT 99 in both PG and KV (never borrows old `b`)
  // - parenthesized negative / nested casts `(-1)::BIGINT`, `(-1)::i128`, `(1::u32)::u64`, `('a::b'::TEXT)::BYTEA`
  // - untouched NOT NULL column `keep_fn` with `DEFAULT lower('ABC')` does not block unrelated col add
  // - self-rename `b=b` rejected
  let ddl_v1 = r#"
CREATE TABLE item (
  id u64 NOT NULL PRIMARY KEY,
  b TEXT NOT NULL DEFAULT 'oldb',
  keep_fn TEXT NOT NULL DEFAULT lower('ABC')
);
"#;
  let ddl_v2 = r#"
CREATE TABLE item (
  id u64 NOT NULL PRIMARY KEY,
  c TEXT NOT NULL DEFAULT 'oldb',
  keep_fn TEXT NOT NULL DEFAULT lower('ABC'),
  b u32 NOT NULL DEFAULT 99::u32,
  neg64 BIGINT NOT NULL DEFAULT (-1)::BIGINT,
  neg128 i128 NOT NULL DEFAULT (-1)::i128,
  ncast u64 NOT NULL DEFAULT (1::u32)::u64,
  bcast BYTEA NOT NULL DEFAULT ('a::b'::TEXT)::BYTEA
);
"#;
  let (_, l1) = compile_kv_mig_str(
    ddl_v1,
    "",
    "syn",
    "s_mig",
    &Opt::new("syn", 1).with_query(cfg),
  )?;
  let (_, l2) = compile_kv_mig_str(
    ddl_v2,
    "",
    "syn",
    "s_mig",
    &Opt::new("syn", 2).with_query(cfg),
  )?;

  // Low #10: self-rename rejected.
  assert!(
    diff_locks(
      &l1,
      &l2,
      &[ColRename {
        table: "item".to_owned(),
        old: "b".to_owned(),
        new: "b".to_owned(),
      }],
    )
    .is_err()
  );

  let diff = diff_locks(
    &l1,
    &l2,
    &[ColRename {
      table: "item".to_owned(),
      old: "b".to_owned(),
      new: "c".to_owned(),
    }],
  )?;
  assert!(diff.table_alters[0].dropped_cols.is_empty());
  let new_cols = &diff.to_kv_mig_plan(2).rewrite_tables[0].new_cols;
  assert_eq!(
    new_cols
      .iter()
      .find(|c| c.name == "b")
      .and_then(|c| c.default_hex.as_deref()),
    Some("0x00000063")
  );
  assert_eq!(
    new_cols
      .iter()
      .find(|c| c.name == "neg64")
      .and_then(|c| c.default_hex.as_deref()),
    Some("0xffffffffffffffff")
  );
  assert_eq!(
    new_cols
      .iter()
      .find(|c| c.name == "neg128")
      .and_then(|c| c.default_hex.as_deref()),
    Some("0xffffffffffffffffffffffffffffffff")
  );
  assert_eq!(
    new_cols
      .iter()
      .find(|c| c.name == "ncast")
      .and_then(|c| c.default_hex.as_deref()),
    Some("0x0000000000000001")
  );
  assert_eq!(
    new_cols
      .iter()
      .find(|c| c.name == "bcast")
      .and_then(|c| c.default_hex.as_deref()),
    Some("0x613a3a62")
  );
  assert_eq!(
    new_cols
      .iter()
      .find(|c| c.name == "keep_fn")
      .and_then(|c| c.default_hex.as_deref()),
    None
  );

  let pg_sql = emit_pg_mig_sql("r3", 2, &l1, &diff, &l2, &PgMigCtx::default());
  let rename_pos = pg_sql
    .find("ALTER TABLE public.item RENAME COLUMN b TO c;")
    .expect("rename b -> c");
  let add_pos = pg_sql
    .find("ALTER TABLE public.item ADD COLUMN IF NOT EXISTS b u32 DEFAULT 99::u32 NOT NULL;")
    .expect("add fresh col b");
  assert!(rename_pos < add_pos);
  assert!(
    !pg_sql.contains("ALTER COLUMN b TYPE") && !pg_sql.contains("ALTER COLUMN b SET"),
    "re-added column b must not emit ALTER COLUMN b:\n{pg_sql}"
  );

  // Medium #9: BYTEA escape literals rejected in both compiler and migration default parser.
  let b_ddl = "CREATE TABLE bt (id u64 NOT NULL PRIMARY KEY, b BYTEA NOT NULL);";
  for bad_fn in [
    "CREATE FUNCTION bf1() RETURNS BYTEA LANGUAGE sql STABLE AS $$ SELECT '\\001'::BYTEA; $$;",
    "CREATE FUNCTION bf2() RETURNS BYTEA LANGUAGE sql STABLE AS $$ SELECT '\\\\'::BYTEA; $$;",
  ] {
    assert!(
      compile_kv_str(b_ddl, bad_fn, &Opt::new("bt", 1).with_query(cfg)).is_err(),
      "BYTEA escape literal must be rejected: {bad_fn}"
    );
  }
  let (_, b_l1) = compile_kv_mig_str(
    "CREATE TABLE bt (id u64 NOT NULL PRIMARY KEY);",
    "",
    "bt",
    "s_mig",
    &Opt::new("bt", 1).with_query(cfg),
  )?;
  let (_, b_l2) = compile_kv_mig_str(
    "CREATE TABLE bt (id u64 NOT NULL PRIMARY KEY, b BYTEA NOT NULL DEFAULT '\\001'::BYTEA);",
    "",
    "bt",
    "s_mig",
    &Opt::new("bt", 2).with_query(cfg),
  )?;
  assert!(diff_locks(&b_l1, &b_l2, &[]).is_err());

  // High #6 & Critical #1 PG: range view on shared `site` table drops _cnt_rng_get + _cnt_rng_* tables
  // using extra_prev_tables, and skip_drop_views suppresses drops when ownership moved to site.
  let sh_ddl = "CREATE TABLE ev (id u64 NOT NULL PRIMARY KEY, grp u32 NOT NULL, ts u64 NOT NULL);";
  let sh_fn = r#"
CREATE FUNCTION ev_rng(p_grp u32, p_a u64, p_b u64) RETURNS BIGINT LANGUAGE sql STABLE AS $$
  SELECT count(*) FROM ev WHERE grp = p_grp AND ts >= p_a AND ts < p_b;
$$;
"#;
  let (_, full_lock1) = compile_kv_mig_str(sh_ddl, sh_fn, "s0", "b_mig", &Opt::new("s0", 1))?;
  let empty_next = compile_kv_mig_str(sh_ddl, "", "s0", "b_mig", &Opt::new("s0", 2))?.1;
  let mut s0_prev = full_lock1.clone();
  let shared_tbls = s0_prev.tables.clone();
  s0_prev.tables.clear();
  let mut s0_next = empty_next;
  s0_next.tables.clear();

  let drop_diff = diff_locks(&s0_prev, &s0_next, &[])?;
  let drop_sql = emit_pg_mig_sql(
    "drop_rng",
    2,
    &s0_prev,
    &drop_diff,
    &s0_next,
    &PgMigCtx {
      pg_cnt_ddl: "",
      extra_prev_tbl_li: &shared_tbls,
      skip_drop_view_li: &[],
    },
  );
  assert!(drop_sql.contains("DROP FUNCTION IF EXISTS _cnt_rng_get_"));
  assert!(drop_sql.contains("_l2 CASCADE;"));
  assert!(drop_sql.contains("_l1 CASCADE;"));
  assert!(drop_sql.contains("_l0 CASCADE;"));

  let view_name = s0_prev.count_views[0].name.as_str();
  let skip_sql = emit_pg_mig_sql(
    "move_rng",
    2,
    &s0_prev,
    &drop_diff,
    &s0_next,
    &PgMigCtx {
      pg_cnt_ddl: "",
      extra_prev_tbl_li: &shared_tbls,
      skip_drop_view_li: &[view_name],
    },
  );
  assert!(
    !skip_sql.contains("DROP TRIGGER")
      && !skip_sql.contains("DROP FUNCTION")
      && !skip_sql.contains("DROP TABLE"),
    "ownership transfer to site must suppress site0 PG drops:\n{skip_sql}"
  );

  // Round 4 High #1 & Medium #5: compound cast/now() defaults must be rejected instead of silently
  // truncated, while valid plain `FLOOR(EXTRACT(EPOCH FROM now()))::BIGINT` resolves to `@now`.
  let base_l1 = compile_kv_mig_str(
    "CREATE TABLE cdef (id u64 NOT NULL PRIMARY KEY);",
    "",
    "cd",
    "s_mig",
    &Opt::new("cd", 1).with_query(cfg),
  )?
  .1;
  for bad_def in [
    "v TEXT NOT NULL DEFAULT 'a'::TEXT || 'b'",
    "v u64 NOT NULL DEFAULT 1::u64 + 2",
    "v BIGINT NOT NULL DEFAULT 1::BIGINT + 2::BIGINT",
    "v BOOLEAN NOT NULL DEFAULT TRUE::BOOLEAN AND FALSE",
    "v TEXT NOT NULL DEFAULT NULL::TEXT || 'x'",
    "v BIGINT NOT NULL DEFAULT FLOOR(EXTRACT(EPOCH FROM now()))::BIGINT + 3600",
  ] {
    let bad_ddl = format!("CREATE TABLE cdef (id u64 NOT NULL PRIMARY KEY, {bad_def});");
    let bad_l2 = compile_kv_mig_str(
      &bad_ddl,
      "",
      "cd",
      "s_mig",
      &Opt::new("cd", 2).with_query(cfg),
    )?
    .1;
    assert!(
      diff_locks(&base_l1, &bad_l2, &[]).is_err(),
      "compound default must be rejected: {bad_def}"
    );
  }
  let now_l2 = compile_kv_mig_str(
    "CREATE TABLE cdef (id u64 NOT NULL PRIMARY KEY, ts BIGINT NOT NULL DEFAULT FLOOR(EXTRACT(EPOCH FROM now()))::BIGINT);",
    "",
    "cd",
    "s_mig",
    &Opt::new("cd", 2).with_query(cfg),
  )?
  .1;
  let now_diff = diff_locks(&base_l1, &now_l2, &[])?;
  let now_cols = &now_diff.to_kv_mig_plan(2).rewrite_tables[0].new_cols;
  assert_eq!(
    now_cols
      .iter()
      .find(|c| c.name == "ts")
      .and_then(|c| c.default_hex.as_deref()),
    Some("@now")
  );

  OK
}

#[test]
fn module_checkout_and_duplicate_guard() -> Void {
  let dir = TestDir::new("module_check")?;
  let lib = dir.join("mod/widget");
  fs::create_dir_all(lib.join("ddl/core"))?;
  fs::create_dir_all(lib.join("fn/widget"))?;
  fs::create_dir_all(lib.join("tests"))?;
  fs::create_dir_all(dir.join("mod/s0/ddl"))?;
  fs::write(dir.join("mod/s0/mod.nt"), "scope: site0\n")?;
  fs::write(lib.join("tests/ignore.sql"), "not SQL")?;
  fs::write(
    lib.join("ddl/core/widget.sql"),
    "CREATE TABLE widget (id u64 NOT NULL PRIMARY KEY);",
  )?;
  let sql = "CREATE FUNCTION widget_get(p_id u64) RETURNS u64 LANGUAGE sql STABLE AS $$ SELECT w.id FROM public.widget AS w WHERE w.id = p_id; $$;";
  fs::write(lib.join("fn/widget/get.sql"), sql)?;
  gen_all(&dir)?;
  let api = fs::read_to_string(dir.join("site_db/src/raw_gen.rs"))?;
  assert!(api.contains("pub trait WidgetRaw"));
  let pg = fs::read_to_string(dir.join("sql/src/lib.rs"))?;
  assert!(pg.contains("include_str!(\"../gen/site_ddl.sql\")"));
  assert!(pg.contains("SELECT widget_get($1)"));
  let ddl_gen = fs::read_to_string(dir.join("sql/gen/site_ddl.sql"))?;
  assert!(ddl_gen.contains("CREATE TABLE widget"));
  let kv = fs::read_to_string(dir.join("site_db/src/kv_gen.lua"))?;
  assert!(kv.contains("reg_ro('widget_get'"));
  assert!(!gen_all(&dir)?.sql_changed);

  // Duplicate domain `widget` across modules (same scope and cross-scope) must fail.
  let other = dir.join("mod/dup/fn/widget");
  fs::create_dir_all(&other)?;
  fs::write(dir.join("mod/dup/mod.nt"), "name: widget\n")?;
  fs::write(other.join("get.sql"), sql)?;
  let err = gen_all(&dir).unwrap_err().to_string();
  assert!(
    err.contains("duplicate") && err.contains("widget"),
    "expected duplicate module/domain error, got: {err}"
  );
  assert_eq!(fs::read_to_string(dir.join("site_db/src/kv_gen.lua"))?, kv);
  fs::remove_dir_all(dir.join("mod/dup"))?;

  let other_site0 = dir.join("mod/ctl/fn/widget");
  fs::create_dir_all(&other_site0)?;
  fs::write(dir.join("mod/ctl/mod.nt"), "name: ctl\nscope: site0\n")?;
  fs::write(other_site0.join("get.sql"), sql)?;
  assert!(
    gen_all(&dir)
      .unwrap_err()
      .to_string()
      .contains("domain `widget` in module `ctl`"),
    "expected strict prefix error for ctl/fn/widget"
  );
  fs::write(dir.join("mod/ctl/mod.nt"), "name: widget\nscope: site0\n")?;
  assert!(
    gen_all(&dir).is_err(),
    "duplicate module/domain across scopes must fail"
  );
  fs::write(
    other_site0.join("get.sql"),
    format!("{sql} INSERT INTO widget VALUES (1);"),
  )?;
  assert!(gen_all(&dir).is_err());
  OK
}

#[test]
fn test_plugin_module_architecture() -> Void {
  let base = TestDir::new("base0_gen_plugin_arch")?;
  let ws = base.join("ws");
  let ext = base.join("ext_cms");

  // 1. External checkout outside workspace (`ext_cms/sql/{ddl,fn}`) + custom `out:` + `rust:` trait decoupling + DAG `depends:`.
  fs::create_dir_all(ext.join("sql/ddl"))?;
  fs::create_dir_all(ext.join("sql/fn/cms"))?;
  fs::create_dir_all(ws.join("mod/z_parent/ddl"))?;
  fs::create_dir_all(ws.join("mod/z_parent/fn/z_parent"))?;
  fs::create_dir_all(ws.join("mod/a_child/ddl"))?;
  fs::create_dir_all(ws.join("mod/a_child/fn/a_child"))?;
  fs::create_dir_all(ws.join("mod/s0/ddl"))?;
  fs::write(ws.join("mod/s0/mod.nt"), "scope: site0\n")?;
  fs::write(
    ws.join("mod/z_parent/ddl/z_parent.sql"),
    "CREATE TABLE z_parent (id u64 NOT NULL PRIMARY KEY, label TEXT NOT NULL);",
  )?;
  fs::write(
    ws.join("mod/z_parent/fn/z_parent/get.sql"),
    "CREATE FUNCTION z_parent_get(p_id u64) RETURNS TEXT LANGUAGE sql STABLE AS $$ SELECT label FROM z_parent WHERE id = p_id; $$;",
  )?;
  fs::write(ws.join("mod/a_child/mod.nt"), "depends:\n  - z_parent\n")?;
  fs::write(
    ws.join("mod/a_child/ddl/a_child.sql"),
    "CREATE TABLE a_child (id u64 NOT NULL PRIMARY KEY, p_id u64 NOT NULL);",
  )?;
  fs::write(
    ext.join("mod.nt"),
    "name: cms\ndepends:\n  - z_parent\nrust:\n  crate: cms_db\n  trait_mod: raw\n",
  )?;
  fs::write(
    ext.join("sql/ddl/cms.sql"),
    "CREATE SEQUENCE cms_id_seq;\nCREATE TABLE cms_post (id u64 NOT NULL PRIMARY KEY, title TEXT NOT NULL);\nCREATE INDEX cms_post_title ON cms_post (title);",
  )?;
  fs::write(
    ext.join("sql/fn/cms/post_add.sql"),
    "CREATE FUNCTION cms_post_add(p_id u64, p_title TEXT) RETURNS u64 LANGUAGE sql AS $$ INSERT INTO cms_post (id, title) VALUES (p_id, p_title) RETURNING id; $$;",
  )?;
  fs::write(
    ws.join("base0_gen.nt"),
    format!(
      "modules:\n  - mod/*\n  - {}\nout:\n  sql: gen_sql\n  site_db: gen_site_db\n  base0_trait: gen_trait\n  base0_pg: gen_pg\n  base0_kv: gen_kv\n",
      ext.display()
    ),
  )?;

  gen_all(&ws)?;
  let ddl_sql = fs::read_to_string(ws.join("gen_sql/gen/site_ddl.sql"))?;
  let zp_pos = ddl_sql
    .find("CREATE TABLE z_parent")
    .expect("z_parent in ddl");
  let ac_pos = ddl_sql
    .find("CREATE TABLE a_child")
    .expect("a_child in ddl");
  assert!(
    zp_pos < ac_pos,
    "DAG dependency z_parent must precede a_child"
  );

  let site_raw = fs::read_to_string(ws.join("gen_site_db/src/raw_gen.rs"))?;
  assert!(
    site_raw.contains("pub use cms_db::raw::{CmsRaw};")
      || site_raw.contains("pub use cms_db::raw::CmsRaw;")
  );
  assert!(!site_raw.contains("pub trait CmsRaw"));
  assert!(site_raw.contains("CmsRaw for PgRaw<C>"));
  assert!(site_raw.contains("impl CmsRaw for KvRaw"));
  assert!(site_raw.contains("impl CmsRaw for AnyRaw"));

  let lock = load_lock(&ws.join("gen_sql/lock/site.lock.nt"))?.expect("site lock");
  assert!(lock.modules.iter().any(|m| m.name == "cms"));
  assert!(lock.modules.iter().any(|m| m.name == "z_parent"));

  let plugin_rs =
    Module::compile_plugin_trait(&ext, &[&ws.join("mod/z_parent")], &Opt::new("cms_db", 1))?;
  assert!(plugin_rs.contains("use base0_trait::RawErr;"));
  assert!(plugin_rs.contains("pub trait CmsRaw: RawErr"));
  assert!(plugin_rs.contains("fn cms_post_add("));

  // Host-side generation is opt-in, reproducible and idempotent.
  let contract = ext.join("src/raw_gen.rs");
  assert!(!contract.exists());
  let config = fs::read_to_string(ext.join("mod.nt"))?;
  fs::write(ext.join("mod.nt"), format!("{config}  generate: true\n"))?;
  assert!(gen_all(&ws)?.site_db_changed);
  assert_eq!(fs::read_to_string(contract)?, plugin_rs);
  assert!(!gen_all(&ws)?.site_db_changed);

  // 2. Write boundary enforcement: foreign table mutation requires `writes:` allowlist.
  fs::write(
    ext.join("sql/fn/cms/mut_parent.sql"),
    "CREATE FUNCTION cms_mut_parent(p_id u64, p_label TEXT) RETURNS VOID LANGUAGE sql AS $$ INSERT INTO z_parent (id, label) VALUES (p_id, p_label); $$;",
  )?;
  let write_err = gen_all(&ws).unwrap_err().to_string();
  assert!(
    write_err.contains("writes"),
    "expected write guard error: {write_err}"
  );
  fs::write(
    ext.join("mod.nt"),
    "name: cms\ndepends:\n  - z_parent\nwrites:\n  - z_parent\nrust:\n  crate: cms_db\n  trait_mod: raw\n",
  )?;
  gen_all(&ws)?;
  fs::remove_file(ext.join("sql/fn/cms/mut_parent.sql"))?;

  // 3. Strict prefix & foreign-index checks (table, sequence, index, foreign table index, domain).
  // Scanning discovers manifests. Dependency and SQL ownership checks run during compilation.
  let check = |root: &Path| {
    Module::scan(root)
      .and_then(|m| m.compile(&Opt::new("check", 1)))
      .unwrap_err()
      .to_string()
  };
  let make_module = |dir: &Path, name: &str| -> io::Result<PathBuf> {
    let p = dir.join(name);
    fs::create_dir_all(p.join("ddl"))?;
    fs::create_dir_all(p.join("fn"))?;
    Ok(p)
  };
  for (name, file, sql) in [
    (
      "bad_tbl",
      "ddl/a.sql",
      "CREATE TABLE other (id u64 NOT NULL PRIMARY KEY);",
    ),
    ("bad_seq", "ddl/a.sql", "CREATE SEQUENCE wrong_seq;"),
    (
      "bad_idx",
      "ddl/a.sql",
      "CREATE TABLE bad_idx (id u64 NOT NULL PRIMARY KEY, v u32 NOT NULL);\nCREATE INDEX wrong_idx ON bad_idx (v);",
    ),
    (
      "bad_dom",
      "fn/foreign/get.sql",
      "CREATE FUNCTION foreign_get() RETURNS u64 LANGUAGE sql STABLE AS $$ SELECT 1::u64; $$;",
    ),
  ] {
    let dir = base.join(name);
    let path = make_module(&dir, name)?.join(file);
    fs::create_dir_all(path.parent().unwrap())?;
    fs::write(path, sql)?;
    let err = check(&dir);
    assert!(err.contains("start with"), "{name}: {err}");
  }

  // Foreign table index check.
  let neg = base.join("neg");
  let owner = make_module(&neg, "owner")?;
  fs::write(
    owner.join("ddl/owner.sql"),
    "CREATE TABLE owner (id u64 NOT NULL PRIMARY KEY, v u32 NOT NULL);",
  )?;
  let fidx = make_module(&neg, "fidx")?;
  fs::write(
    fidx.join("ddl/fidx.sql"),
    "CREATE INDEX fidx_on_owner ON owner (v);",
  )?;
  assert!(check(&neg).contains("foreign table"));

  // 4. DAG validation: missing dep, site -> site0 dep, and dependency cycle.
  let dag = base.join("dag");
  fs::create_dir_all(dag.join("a/ddl"))?;
  fs::create_dir_all(dag.join("b/ddl"))?;
  fs::write(dag.join("a/mod.nt"), "depends:\n  - missing\n")?;
  assert!(check(&dag).contains("missing"));

  fs::write(dag.join("a/mod.nt"), "depends:\n  - b\n")?;
  fs::write(dag.join("b/mod.nt"), "scope: site0\n")?;
  assert!(check(&dag).contains("cannot depend on site0"));

  fs::write(dag.join("b/mod.nt"), "depends:\n  - a\n")?;
  assert!(check(&dag).contains("cyclic module dependency"));

  // 5. Symlink rejection inside ddl/ and fn/.
  #[cfg(unix)]
  {
    use std::os::unix::fs::symlink;
    let sym = base.join("linked/sym");
    let target = base.join("outside.sql");
    fs::write(&target, "CREATE TABLE sym (id u64 NOT NULL PRIMARY KEY);")?;
    fs::create_dir_all(sym.join("ddl"))?;
    symlink(&target, sym.join("ddl/sym.sql"))?;
    assert!(check(&base.join("linked")).contains("symlink"));
  }

  // 6. Cross-scope domain collision, non-public schema, top-level INSERT in DDL, mutating EXISTS, site0 rust:, empty-fn plugin.
  let cross = base.join("cross_dom");
  fs::create_dir_all(cross.join("mod/foo/fn/foo_x"))?;
  fs::create_dir_all(cross.join("mod/foo_x/fn/foo_x"))?;
  fs::write(cross.join("mod/foo_x/mod.nt"), "scope: site0\n")?;
  fs::write(
    cross.join("mod/foo/fn/foo_x/a.sql"),
    "CREATE FUNCTION foo_x_a() RETURNS u64 LANGUAGE sql STABLE AS $$ SELECT 1::u64; $$;",
  )?;
  fs::write(
    cross.join("mod/foo_x/fn/foo_x/b.sql"),
    "CREATE FUNCTION foo_x_b() RETURNS u64 LANGUAGE sql STABLE AS $$ SELECT 2::u64; $$;",
  )?;
  let cross_mods = Module::scan(&cross.join("mod"))?;
  let cross_err = cross_mods
    .compile_scope(ModuleScope::Site0, &Opt::new("base0", 1))
    .unwrap_err()
    .to_string();
  assert!(cross_err.contains("domain `foo_x`"));
  assert!(gen_all(&cross).is_err());

  let bad_schema = base.join("bad_schema/m");
  fs::create_dir_all(bad_schema.join("ddl"))?;
  fs::write(
    bad_schema.join("ddl/a.sql"),
    "CREATE TABLE other_schema.m (id u64 NOT NULL PRIMARY KEY);",
  )?;
  assert!(check(&base.join("bad_schema")).contains("public"));

  let bad_ins = base.join("bad_ins/m");
  fs::create_dir_all(bad_ins.join("ddl"))?;
  fs::write(bad_ins.join("ddl/a.sql"), "INSERT INTO other VALUES (1);")?;
  assert!(
    Module::scan(&base.join("bad_ins"))
      .and_then(|m| m.compile(&Opt::new("t", 1)))
      .is_err()
  );

  assert!(
    compile_kv_str(
      "CREATE TABLE t (id u64 NOT NULL PRIMARY KEY);",
      "CREATE FUNCTION bad_ex() RETURNS BOOL LANGUAGE sql STABLE AS $$ SELECT EXISTS(WITH d AS (DELETE FROM t WHERE id = 1::u64 RETURNING 1) SELECT 1 FROM d); $$;",
      &Opt::new("mut_ex", 1),
    )
    .unwrap_err()
    .to_string()
    .contains("not allowed")
  );

  let s0_rust = base.join("s0_rust/m");
  fs::create_dir_all(s0_rust.join("ddl"))?;
  fs::write(
    s0_rust.join("mod.nt"),
    "scope: site0\nrust:\n  crate: m_db\n  trait_mod: raw\n",
  )?;
  assert!(
    Module::scan(&base.join("s0_rust"))
      .unwrap_err()
      .to_string()
      .contains("only supported for `site` scope")
  );

  let empty_fn = base.join("empty_fn/m");
  fs::create_dir_all(empty_fn.join("ddl"))?;
  fs::write(
    empty_fn.join("ddl/m.sql"),
    "CREATE TABLE m (id u64 NOT NULL PRIMARY KEY);",
  )?;
  let empty_rs = Module::compile_plugin_trait(&empty_fn, &[], &Opt::new("m_db", 1))?;
  assert!(!empty_rs.contains("use "));

  OK
}
