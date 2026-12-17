use std::{env, fs, path::Path, process::Command};

use aok::{OK, Result, Void};
use base0_gen::{Opt, QueryCfg, compile_kv_mig_str, compile_kv_str, compile_pg_cnt_str};
use hipg::{
  Client, Conf, SslMode,
  pgext::{I128, U8, U32, U64, U128},
};
use hivk::{
  Conf as VkConf, Exec, Func, FuncClient, FuncLib,
  bin::{I64 as KvI64, I128 as KvI128, U8 as KvU8, U32 as KvU32, U64 as KvU64, U128 as KvU128},
};
use log::info;

use super::TestDir;

const LUA_HARNESS: &str = include_str!("../lua/harness.lua");
pub(super) const COUNT_DDL: &str = include_str!("../sql/count_mat_ddl.sql");
const COUNT_FN: &str = include_str!("../sql/count_mat_fn.sql");

pub(super) fn run_lua_suite(name: &str, compiled_lua: &str, suite: &str) -> Void {
  let tmp_dir = TestDir::new(name)?;
  // Strip the `#!lua ...` Redis shebang line for standalone Lua interpreter verification.
  let lua_body = compiled_lua
    .split_once('\n')
    .map(|(_, rest)| rest)
    .unwrap_or(compiled_lua);
  let mut script = LUA_HARNESS.replace("__COMPILED_LUA__", lua_body);
  script.push_str("\ndo\n");
  script.push_str(suite);
  script.push_str("\nend\n");

  let script_path = tmp_dir.join(format!("{name}_exec_test.lua"));
  fs::write(&script_path, script)?;

  let out = Command::new("lua").arg(&script_path).output()?;
  if !out.status.success() {
    panic!(
      "{name} lua harness failed:\nstdout:\n{}\nstderr:\n{}",
      String::from_utf8_lossy(&out.stdout),
      String::from_utf8_lossy(&out.stderr)
    );
  }
  OK
}

#[test]
fn test_wide_index() -> Void {
  let compiled = compile_kv_str(
    include_str!("../sql/wide_ddl.sql"),
    include_str!("../sql/wide_fn.sql"),
    &Opt::new("wide", 1),
  )?;
  run_lua_suite("wide", &compiled.lua, include_str!("../lua/wide.lua"))
}

#[test]
fn test_guardrails_and_stream_lua() -> Void {
  let ddl = r#"
CREATE TABLE item (
  id u64 NOT NULL PRIMARY KEY,
  grp u32 NOT NULL,
  a u32 NOT NULL,
  b u32 NOT NULL,
  flag u8 NOT NULL,
  tag TEXT NOT NULL
);
CREATE TABLE grp_meta (
  id u64 NOT NULL PRIMARY KEY,
  name TEXT NOT NULL
);
CREATE INDEX item_grp_a_b_idx ON item (grp ASC, a ASC, b DESC, id ASC);
CREATE INDEX item_inc_idx ON item (grp ASC, a ASC, id ASC) INCLUDE (flag);
"#;
  let fn_sql = r#"
CREATE FUNCTION item_add(p_id u64, p_grp u32, p_a u32, p_b u32, p_flag u8, p_tag TEXT)
RETURNS u64 LANGUAGE sql AS $$
  INSERT INTO item (id, grp, a, b, flag, tag) VALUES (p_id, p_grp, p_a, p_b, p_flag, p_tag) RETURNING id;
$$;

CREATE FUNCTION meta_add(p_id u64, p_name TEXT)
RETURNS u64 LANGUAGE sql AS $$
  INSERT INTO grp_meta (id, name) VALUES (p_id, p_name) RETURNING id;
$$;

-- @max_limit 5
CREATE FUNCTION item_lim_off(p_grp u32, p_lim BIGINT, p_off BIGINT)
RETURNS SETOF u64 LANGUAGE sql STABLE AS $$
  SELECT id FROM item WHERE grp = p_grp ORDER BY id ASC LIMIT p_lim OFFSET p_off;
$$;

-- @bounded
-- @max_limit 3
CREATE FUNCTION item_bounded_cov(p_grp u32)
RETURNS SETOF u64 LANGUAGE sql STABLE AS $$
  SELECT id FROM item WHERE grp = p_grp ORDER BY id ASC;
$$;

-- @stream
CREATE FUNCTION item_pk_asc()
RETURNS TABLE(id u64, tag TEXT) LANGUAGE sql STABLE AS $$
  SELECT id, tag FROM item ORDER BY id ASC;
$$;

-- @stream
CREATE FUNCTION item_pk_desc()
RETURNS SETOF u64 LANGUAGE sql STABLE AS $$
  SELECT id FROM item ORDER BY id DESC;
$$;

-- @stream
CREATE FUNCTION item_mix_join(p_grp u32)
RETURNS TABLE(id u64, tag TEXT, gname TEXT) LANGUAGE sql STABLE AS $$
  SELECT it.id, it.tag, gm.name
  FROM item AS it
  JOIN grp_meta AS gm ON gm.id = it.grp::u64
  WHERE it.grp = p_grp
  ORDER BY it.a ASC, it.b DESC, it.id ASC;
$$;

-- @stream
CREATE FUNCTION item_inc_fwd(p_grp u32)
RETURNS TABLE(id u64, flag u8) LANGUAGE sql STABLE AS $$
  SELECT id, flag FROM item WHERE grp = p_grp ORDER BY a ASC, id ASC;
$$;

-- @stream
CREATE FUNCTION item_inc_rev(p_grp u32)
RETURNS TABLE(id u64, flag u8) LANGUAGE sql STABLE AS $$
  SELECT id, flag FROM item WHERE grp = p_grp ORDER BY a DESC, id DESC;
$$;

-- @stream
CREATE FUNCTION item_sparse_filter(p_grp u32)
RETURNS TABLE(id u64, tag TEXT) LANGUAGE sql STABLE AS $$
  SELECT id, tag FROM item WHERE grp = p_grp AND flag = 9::u8 ORDER BY a ASC, id ASC;
$$;
"#;
  let compiled = compile_kv_str(ddl, fn_sql, &Opt::new("stream_test", 1))?;
  let lua_test = r#"
local i64max_over = u64b(6)
local ok_err = pcall(call, 'item_lim_off', u32b(1), i64max_over, u64b(0))
assert(not ok_err, 'LIMIT > @max_limit 5 must fail')
assert(#call('item_lim_off', u32b(1), u64b(2), u64b(5)) == 0, 'OFFSET past range must return empty')

call('meta_add', u64b(1), 'g1')
call('item_add', u64b(10), u32b(1), u32b(1), u32b(20), u8b(1), 'r10')
call('item_add', u64b(11), u32b(1), u32b(1), u32b(30), u8b(2), 'r11')
call('item_add', u64b(12), u32b(1), u32b(2), u32b(10), u8b(3), 'r12')
assert(#call('item_bounded_cov', u32b(1)) == 3)
call('item_add', u64b(13), u32b(1), u32b(2), u32b(10), u8b(4), 'r13')
assert(not pcall(call, 'item_bounded_cov', u32b(1)), '@bounded > @max_limit 3 must fail')

-- PkScan ASC + DESC + exact boundary + limit=0 + limit>max_limit
assert(#call('item_pk_asc', '\0', u32b(0))[1] == 0)
assert(not pcall(call, 'item_pk_asc', '\0', u32b(1001)))
local pk1 = call('item_pk_asc', '\0', u32b(2))
assert(#pk1[1] == 2 and pk1[1][1][1] == u64b(10) and pk1[1][2][1] == u64b(11) and pk1[2] == u64b(11))
local pk2 = call('item_pk_asc', '\1', u32b(2), pk1[2])
assert(#pk2[1] == 2 and pk2[1][1][1] == u64b(12) and pk2[1][2][1] == u64b(13) and pk2[2] == cjson.null)
local pkd = call('item_pk_desc', '\0', u32b(2))
assert(#pkd[1] == 2 and pkd[1][1] == u64b(13) and pkd[1][2] == u64b(12) and pkd[2] == u64b(12))

-- Mixed direction (a ASC, b DESC, id ASC) + hidden sort keys + PkGet join:
-- Expected order: id=11 (a=1,b=30), id=10 (a=1,b=20), id=12 (a=2,b=10), id=13 (a=2,b=10)
local mj1 = call('item_mix_join', u32b(1), '\0', u32b(2))
assert(#mj1[1] == 2 and mj1[1][1][1] == u64b(11) and mj1[1][1][3] == 'g1' and mj1[1][2][1] == u64b(10))
local mj2 = call('item_mix_join', u32b(1), '\1', u32b(10), mj1[2][1], mj1[2][2], mj1[2][3])
assert(#mj2[1] == 2 and mj2[1][1][1] == u64b(12) and mj2[1][2][1] == u64b(13) and mj2[2] == cjson.null)

-- INCLUDE covering forward (lex_next) & reverse ('('): no duplicate cursor rows!
local if1 = call('item_inc_fwd', u32b(1), '\0', u32b(2))
assert(#if1[1] == 2 and if1[1][1][1] == u64b(10) and if1[1][2][1] == u64b(11))
local if2 = call('item_inc_fwd', u32b(1), '\1', u32b(2), if1[2][1], if1[2][2])
assert(#if2[1] == 2 and if2[1][1][1] == u64b(12) and if2[1][2][1] == u64b(13) and if2[2] == cjson.null)
local ir1 = call('item_inc_rev', u32b(1), '\0', u32b(2))
assert(#ir1[1] == 2 and ir1[1][1][1] == u64b(13) and ir1[1][2][1] == u64b(12))
local ir2 = call('item_inc_rev', u32b(1), '\1', u32b(2), ir1[2][1], ir1[2][2])
assert(#ir2[1] == 2 and ir2[1][1][1] == u64b(11) and ir2[1][2][1] == u64b(10) and ir2[2] == cjson.null)

-- Sparse post-filter exceeding SCAN_BUDGET (4000 rows) in grp=2
for idx = 1001, 5150 do
  local f = (idx == 1050 or idx == 5100) and 9 or 0
  call('item_add', u64b(idx), u32b(2), u32b(idx), u32b(0), u8b(f), 'sp' .. idx)
end
local got = {}
local after = nil
local pages = 0
while true do
  pages = pages + 1
  local res
  if after == nil then
    res = call('item_sparse_filter', u32b(2), '\0', u32b(2))
  else
    res = call('item_sparse_filter', u32b(2), '\1', u32b(2), after[1], after[2])
  end
  for i = 1, #res[1] do
    got[#got + 1] = res[1][i][1]
  end
  if res[2] == cjson.null then break end
  after = res[2]
  assert(pages < 10, 'sparse filter budget pagination did not terminate')
end
assert(pages >= 2, 'expected budget pause during 4150-row sparse filter scan')
assert(#got == 2 and got[1] == u64b(1050) and got[2] == u64b(5100), 'sparse stream must return exact matches without duplicates or skips')
"#;
  run_lua_suite("guardrails_stream", &compiled.lua, lua_test)
}

#[test]
fn test_offset_rank_jump() -> Void {
  let ddl = "
CREATE TABLE item (
  id u64 NOT NULL PRIMARY KEY,
  grp u32 NOT NULL,
  a u32 NOT NULL,
  tag TEXT NOT NULL
);
CREATE INDEX item_grp_a_idx ON item (grp ASC, a ASC, id ASC);
";
  let fn_sql = r#"
CREATE FUNCTION item_add(p_id u64, p_grp u32, p_a u32, p_tag TEXT)
RETURNS u64 LANGUAGE sql AS $$
  INSERT INTO item (id, grp, a, tag) VALUES (p_id, p_grp, p_a, p_tag) RETURNING id;
$$;

CREATE FUNCTION pk_off_asc(p_lim BIGINT, p_off BIGINT)
RETURNS SETOF u64 LANGUAGE sql STABLE AS $$
  SELECT id FROM item ORDER BY id ASC LIMIT p_lim OFFSET p_off;
$$;

CREATE FUNCTION pk_off_desc(p_lim BIGINT, p_off BIGINT)
RETURNS SETOF u64 LANGUAGE sql STABLE AS $$
  SELECT id FROM item ORDER BY id DESC LIMIT p_lim OFFSET p_off;
$$;

CREATE FUNCTION z_inc_asc(p_grp u32, p_lo u32, p_hi u32, p_lim BIGINT, p_off BIGINT)
RETURNS SETOF u64 LANGUAGE sql STABLE AS $$
  SELECT id FROM item WHERE grp = p_grp AND a >= p_lo AND a <= p_hi ORDER BY a ASC, id ASC LIMIT p_lim OFFSET p_off;
$$;

CREATE FUNCTION z_exc_asc(p_grp u32, p_lo u32, p_hi u32, p_lim BIGINT, p_off BIGINT)
RETURNS SETOF u64 LANGUAGE sql STABLE AS $$
  SELECT id FROM item WHERE grp = p_grp AND a > p_lo AND a < p_hi ORDER BY a ASC, id ASC LIMIT p_lim OFFSET p_off;
$$;

CREATE FUNCTION z_inc_desc(p_grp u32, p_lo u32, p_hi u32, p_lim BIGINT, p_off BIGINT)
RETURNS SETOF u64 LANGUAGE sql STABLE AS $$
  SELECT id FROM item WHERE grp = p_grp AND a >= p_lo AND a <= p_hi ORDER BY a DESC, id DESC LIMIT p_lim OFFSET p_off;
$$;

CREATE FUNCTION z_exc_desc(p_grp u32, p_lo u32, p_hi u32, p_lim BIGINT, p_off BIGINT)
RETURNS SETOF u64 LANGUAGE sql STABLE AS $$
  SELECT id FROM item WHERE grp = p_grp AND a > p_lo AND a < p_hi ORDER BY a DESC, id DESC LIMIT p_lim OFFSET p_off;
$$;

-- @bounded
-- @max_limit 3
CREATE FUNCTION z_bounded_off(p_grp u32, p_off BIGINT)
RETURNS SETOF u64 LANGUAGE sql STABLE AS $$
  SELECT id FROM item WHERE grp = p_grp ORDER BY a ASC, id ASC OFFSET p_off;
$$;

CREATE FUNCTION pk_off_const_huge()
RETURNS SETOF u64 LANGUAGE sql STABLE AS $$
  SELECT id FROM item ORDER BY id ASC LIMIT 5 OFFSET 100000000000000;
$$;

CREATE FUNCTION pk_off_scalar(p_off BIGINT)
RETURNS u64 LANGUAGE sql STABLE AS $$
  SELECT id FROM item ORDER BY id ASC OFFSET p_off;
$$;

CREATE FUNCTION ex_tableless_off(p_off BIGINT)
RETURNS BOOL LANGUAGE sql STABLE AS $$
  SELECT EXISTS(SELECT 1 OFFSET p_off);
$$;

CREATE FUNCTION ex_idx_off(p_grp u32, p_off BIGINT)
RETURNS BOOL LANGUAGE sql STABLE AS $$
  SELECT EXISTS(SELECT 1 FROM item WHERE grp = p_grp ORDER BY a OFFSET p_off);
$$;

CREATE FUNCTION ex_filt_off(p_grp u32, p_off BIGINT)
RETURNS BOOL LANGUAGE sql STABLE AS $$
  SELECT EXISTS(SELECT 1 FROM item WHERE grp = p_grp AND tag <> 'g1_1' OFFSET p_off);
$$;
"#;
  let compiled = compile_kv_str(ddl, fn_sql, &Opt::new("offset_rank_jump", 1))?;
  assert!(
    !compiled.lua.contains("100000000000000"),
    "large constant OFFSET must be clamped below Lua 5.1 1e14 scientific notation threshold"
  );
  assert!(
    compiled.lua.contains("pk_scan('pk:item', true, 1, "),
    "scalar SELECT with OFFSET must push LIMIT 1 into pk_scan"
  );
  let lua_test = r#"
local neg1 = '\255\255\255\255\255\255\255\255'
local huge_off = u64b(5000000000)

-- Populate neighbors in grp=0 and grp=2 plus 50 rows in grp=1 (a = 10..500 step 10).
for i = 1, 5 do
  call('item_add', u64b(1000 + i), u32b(0), u32b(i * 100), 'g0_' .. i)
end
for i = 1, 50 do
  call('item_add', u64b(i), u32b(1), u32b(i * 10), 'g1_' .. i)
end
for i = 1, 5 do
  call('item_add', u64b(2000 + i), u32b(2), u32b(i * 100), 'g2_' .. i)
end

local orig_call = redis.call
local log = {}
local function spy_call(fn, ...)
  log = {}
  redis.call = function(...)
    local args = {...}
    log[#log + 1] = args
    return orig_call(...)
  end
  local ok, res = pcall(call, fn, ...)
  redis.call = orig_call
  assert(ok, tostring(res))
  return res
end

local function has_cmd(name)
  for _, c in ipairs(log) do
    if c[1] == name then return true end
  end
  return false
end

local function assert_no_bylex_skip()
  for _, c in ipairs(log) do
    if c[1] == 'ZRANGE' then
      local is_bylex = false
      for idx = 1, #c do
        if c[idx] == 'BYLEX' then is_bylex = true end
        if is_bylex and c[idx] == 'LIMIT' then
          local off_v = tonumber(c[idx + 1])
          assert(off_v == 0, 'must not linearly skip via BYLEX LIMIT ' .. tostring(off_v))
        end
      end
    end
  end
end

-- 1. pk_scan OFFSET = 0, deep OFFSET ASC/DESC, straddle, past end, >2^32, LIMIT 0, negative OFFSET
local p0 = spy_call('pk_off_asc', u64b(2), u64b(0))
assert(#p0 == 2 and p0[1] == u64b(1) and p0[2] == u64b(2))

local p20 = spy_call('pk_off_asc', u64b(3), u64b(20))
assert(#p20 == 3 and p20[1] == u64b(21) and p20[2] == u64b(22) and p20[3] == u64b(23))
assert(has_cmd('ZRANGE') and not has_cmd('ZRANK'))
assert_no_bylex_skip()

local pd20 = spy_call('pk_off_desc', u64b(3), u64b(20))
assert(#pd20 == 3 and pd20[1] == u64b(40) and pd20[2] == u64b(39) and pd20[3] == u64b(38))

local pstrad = call('pk_off_asc', u64b(5), u64b(58))
assert(#pstrad == 2 and pstrad[1] == u64b(2004) and pstrad[2] == u64b(2005))
assert(#call('pk_off_asc', u64b(5), u64b(60)) == 0)
assert(#call('pk_off_asc', u64b(5), huge_off) == 0)
assert(#call('pk_off_asc', u64b(0), u64b(20)) == 0)
assert(not pcall(call, 'pk_off_asc', u64b(2), neg1))

-- 2. zscan OFFSET = 0 fast path (BYLEX, no ZRANK)
local z0 = spy_call('z_inc_asc', u32b(1), u32b(100), u32b(300), u64b(3), u64b(0))
assert(#z0 == 3 and z0[1] == u64b(10) and z0[2] == u64b(11) and z0[3] == u64b(12))
assert(not has_cmd('ZRANK') and not has_cmd('ZREVRANK'))

-- 3. zscan inclusive ASC deep OFFSET (O(log N + M) via ZRANK + rank ZRANGE)
local z10 = spy_call('z_inc_asc', u32b(1), u32b(100), u32b(300), u64b(3), u64b(10))
assert(#z10 == 3 and z10[1] == u64b(20) and z10[2] == u64b(21) and z10[3] == u64b(22))
assert(has_cmd('ZRANK'))
assert_no_bylex_skip()

-- Straddling inclusive range end (21 items total: id=10..30)
local z_strad = call('z_inc_asc', u32b(1), u32b(100), u32b(300), u64b(5), u64b(19))
assert(#z_strad == 2 and z_strad[1] == u64b(29) and z_strad[2] == u64b(30))
assert(#call('z_inc_asc', u32b(1), u32b(100), u32b(300), u64b(5), u64b(21)) == 0)
assert(#call('z_inc_asc', u32b(1), u32b(100), u32b(300), u64b(5), huge_off) == 0)
assert(#call('z_inc_asc', u32b(1), u32b(100), u32b(300), u64b(0), u64b(5)) == 0)
assert(not pcall(call, 'z_inc_asc', u32b(1), u32b(100), u32b(300), u64b(2), neg1))

-- 4. zscan exclusive ASC (19 items: id=11..29)
local ze = spy_call('z_exc_asc', u32b(1), u32b(100), u32b(300), u64b(3), u64b(5))
assert(#ze == 3 and ze[1] == u64b(16) and ze[2] == u64b(17) and ze[3] == u64b(18))
assert(has_cmd('ZRANK'))
assert_no_bylex_skip()
local ze_strad = call('z_exc_asc', u32b(1), u32b(100), u32b(300), u64b(5), u64b(17))
assert(#ze_strad == 2 and ze_strad[1] == u64b(28) and ze_strad[2] == u64b(29))

-- 5. zscan inclusive & exclusive DESC (ZREVRANK + rank ZRANGE REV)
local zd = spy_call('z_inc_desc', u32b(1), u32b(100), u32b(300), u64b(3), u64b(5))
assert(#zd == 3 and zd[1] == u64b(25) and zd[2] == u64b(24) and zd[3] == u64b(23))
assert(has_cmd('ZREVRANK'))
assert_no_bylex_skip()
local zd_strad = call('z_inc_desc', u32b(1), u32b(100), u32b(300), u64b(5), u64b(19))
assert(#zd_strad == 2 and zd_strad[1] == u64b(11) and zd_strad[2] == u64b(10))

local zed = spy_call('z_exc_desc', u32b(1), u32b(100), u32b(300), u64b(3), u64b(5))
assert(#zed == 3 and zed[1] == u64b(24) and zed[2] == u64b(23) and zed[3] == u64b(22))
assert(has_cmd('ZREVRANK'))
assert_no_bylex_skip()
local zed_strad = call('z_exc_desc', u32b(1), u32b(100), u32b(300), u64b(5), u64b(17))
assert(#zed_strad == 2 and zed_strad[1] == u64b(12) and zed_strad[2] == u64b(11))

-- 6. -- @bounded with OFFSET and no LIMIT
local zb = call('z_bounded_off', u32b(1), u64b(47))
assert(#zb == 3 and zb[1] == u64b(48) and zb[2] == u64b(49) and zb[3] == u64b(50))
assert(not pcall(call, 'z_bounded_off', u32b(1), u64b(46)), 'remaining > @max_limit 3 must fail')

-- 7. Large OFFSET clamping (< 1e14 in Lua 5.1), hi == 23283 boundary, scalar LIMIT 1 pushdown, EXISTS(..., OFFSET)
assert(#call('pk_off_const_huge') == 0)
assert(#call('pk_off_asc', u64b(5), u64b(23283 * 4294967296 + 400000000)) == 0)
assert(call('pk_off_scalar', u64b(20)) == u64b(21))
assert(call('pk_off_scalar', u64b(60)) == nil)
assert(call('ex_tableless_off', u64b(0)) == true)
assert(call('ex_tableless_off', u64b(1)) == false)
assert(call('ex_idx_off', u32b(1), u64b(49)) == true)
assert(call('ex_idx_off', u32b(1), u64b(50)) == false)
assert(call('ex_filt_off', u32b(1), u64b(48)) == true)
assert(call('ex_filt_off', u32b(1), u64b(49)) == false)
assert(not pcall(call, 'ex_tableless_off', neg1))
assert(not pcall(call, 'ex_idx_off', u32b(1), neg1))
"#;
  run_lua_suite("offset_rank_jump", &compiled.lua, lua_test)
}

#[test]
fn rebuild_count_dedup() -> Void {
  let (lua, _) = compile_kv_mig_str(
    "CREATE TABLE item (id u64 NOT NULL PRIMARY KEY, active BOOLEAN NOT NULL);",
    "CREATE FUNCTION count_active() RETURNS BIGINT LANGUAGE sql STABLE AS $$
       SELECT count(*) FROM item WHERE active;
     $$;",
    "item_mig",
    "item_mig",
    &Opt::new("item", 1),
  )?;
  run_lua_suite(
    "rebuild_count",
    &lua,
    include_str!("../lua/rebuild_count.lua"),
  )
}

#[test]
fn test_count_mat_lua() -> Void {
  let compiled = compile_kv_str(COUNT_DDL, COUNT_FN, &Opt::new("count_mat", 1))?;
  assert!(compiled.lua.contains("cg:"));
  assert!(compiled.lua.contains("cr:"));
  let pg_cnt = compile_pg_cnt_str(COUNT_DDL, COUNT_FN, &QueryCfg::default())?;
  assert!(pg_cnt.ddl.contains("_cnt_cm_ev"));
  assert!(pg_cnt.ddl.contains("UNIQUE NULLS NOT DISTINCT"));
  assert!(
    pg_cnt
      .fn_sql
      .contains("CREATE OR REPLACE FUNCTION cm_cnt_total()")
  );

  run_lua_suite(
    "count_mat",
    &compiled.lua,
    include_str!("../lua/count_mat.lua"),
  )
}

// The advisory lock lives on a separate connection to the shared postgres database.
async fn pg_pair(db: &str) -> Result<(Client, Client)> {
  let pg_host = env::var("POSTGRES_HOST").unwrap_or_else(|_| "127.0.0.1".to_owned());
  let pg_port: u16 = env::var("POSTGRES_PORT")
    .unwrap_or_else(|_| "5432".to_owned())
    .parse()?;
  let pg_user = env::var("POSTGRES_USER").unwrap_or_else(|_| "postgres".to_owned());
  let pg_pass = env::var("POSTGRES_PASSWORD").unwrap_or_else(|_| "postgres".to_owned());

  let mut cfg = Conf::new();
  cfg
    .host(&pg_host)
    .port(pg_port)
    .user(&pg_user)
    .passwd(pg_pass.as_bytes())
    .db("postgres")
    .ssl_mode(SslMode::Disable);
  let lock = cfg.connect().await?;
  let _: i64 = lock
    .one0(
      "SELECT 1::bigint FROM pg_advisory_lock($1)",
      (7_089_072_760_054_920_052_i64,),
    )
    .await?;

  let client = cfg.db(db).connect().await?;
  Ok((lock, client))
}

#[hio::test]
async fn test_live_count_mat_pg19_vs_valkey9() -> Void {
  if env::var("BASE0_TEST_PG").ok().as_deref() != Some("1")
    || env::var("BASE0_TEST_VK").ok().as_deref() != Some("1")
  {
    info!("skip live count_mat pg19 vs valkey9 check (set BASE0_TEST_PG=1 BASE0_TEST_VK=1 to run)");
    return OK;
  }

  let (lock, mut pg_client) = pg_pair("postgres").await?;
  let pg_cnt = compile_pg_cnt_str(COUNT_DDL, COUNT_FN, &QueryCfg::default())?;
  let vk_compiled = compile_kv_str(COUNT_DDL, COUNT_FN, &Opt::new("cm_diff", 1))?;

  let vk_host = env::var("VALKEY_HOST").unwrap_or_else(|_| "127.0.0.1".to_owned());
  let vk_port: u16 = env::var("VALKEY_PORT")
    .unwrap_or_else(|_| "6379".to_owned())
    .parse()?;
  let vk_pass = env::var("VALKEY_PASSWORD").unwrap_or_default();
  let mut vk_cfg = VkConf::new();
  vk_cfg.addr(vk_host, vk_port).db(14);
  if !vk_pass.is_empty() {
    vk_cfg.passwd(vk_pass.as_bytes());
  }
  let vk = vk_cfg.connect().await?;
  vk.flushdb().await?;
  let lua_static: &'static str = Box::leak(vk_compiled.lua.into_boxed_str());
  let lib = FuncLib::new("cm_diff", lua_static);
  lib.load(&vk).await?;
  let fcli = FuncClient::new(vk, lib);

  let tx = pg_client.tx().await?;
  tx.batch("CREATE EXTENSION IF NOT EXISTS anydb_pgext SCHEMA public;")
    .await?;
  tx.batch(COUNT_DDL).await?;
  tx.batch(&pg_cnt.ddl).await?;
  tx.batch(COUNT_FN).await?;
  tx.batch(&pg_cnt.fn_sql).await?;
  // Verify DDL idempotency on populated schema.
  tx.batch(&pg_cnt.ddl).await?;

  async fn assert_snapshot(
    tx: &hipg::Tx<'_>,
    fcli: &FuncClient<hivk::Client>,
    label: &str,
  ) -> Void {
    // 1. TableTotal + u64 cast + NULL + contradiction + OFFSET
    let raw_tot: i64 = tx.one0("SELECT count(*) FROM public.cm_ev", ()).await?;
    let pg_tot: i64 = tx.one0("SELECT cm_cnt_total()", ()).await?;
    let kv_tot: KvI64 = fcli.call_arg(Func::ro("cm_cnt_total"), ()).await?;
    assert_eq!((pg_tot, kv_tot.get()), (raw_tot, raw_tot), "{label}: total");

    let pg_u64: U64 = tx.one0("SELECT cm_cnt_total_u64()", ()).await?;
    let kv_u64: KvU64 = fcli.call_arg(Func::ro("cm_cnt_total_u64"), ()).await?;
    assert_eq!(
      (pg_u64.get(), kv_u64.get()),
      (raw_tot as u64, raw_tot as u64),
      "{label}: total_u64"
    );

    let raw_nc: i64 = tx.one0("SELECT count(tag) FROM public.cm_ev", ()).await?;
    let pg_nc: i64 = tx.one0("SELECT cm_cnt_null_col()", ()).await?;
    let kv_nc: KvI64 = fcli.call_arg(Func::ro("cm_cnt_null_col"), ()).await?;
    assert_eq!((pg_nc, kv_nc.get()), (raw_nc, raw_nc), "{label}: null_col");

    let pg_nl: i64 = tx.one0("SELECT cm_cnt_null_lit()", ()).await?;
    let kv_nl: KvI64 = fcli.call_arg(Func::ro("cm_cnt_null_lit"), ()).await?;
    assert_eq!((pg_nl, kv_nl.get()), (0, 0), "{label}: null_lit");

    let pg_con: i64 = tx.one0("SELECT cm_cnt_contradiction()", ()).await?;
    let kv_con: KvI64 = fcli.call_arg(Func::ro("cm_cnt_contradiction"), ()).await?;
    assert_eq!((pg_con, kv_con.get()), (0, 0), "{label}: contradiction");

    let pg_off1: Option<i64> = tx.one0("SELECT cm_cnt_offset(1::u32)", ()).await?;
    let kv_off1: Option<KvI64> = fcli
      .call_arg(Func::ro("cm_cnt_offset"), (KvU32(1),))
      .await?;
    assert_eq!(
      (pg_off1, kv_off1.map(KvI64::get)),
      (None, None),
      "{label}: offset 1"
    );

    // 2. GlobalFiltered + Eq + IN + 2-way OR Sum & InclExcl + const_filter
    let raw_act: i64 = tx
      .one0("SELECT count(*) FROM public.cm_ev WHERE active", ())
      .await?;
    let pg_act: i64 = tx.one0("SELECT cm_cnt_active()", ()).await?;
    let kv_act: KvI64 = fcli.call_arg(Func::ro("cm_cnt_active"), ()).await?;
    assert_eq!(
      (pg_act, kv_act.get()),
      (raw_act, raw_act),
      "{label}: active"
    );

    let raw_oc: i64 = tx
      .one0(
        "SELECT count(*) FROM public.cm_ev WHERE org = 1::u32 AND cat = 'alpha'",
        (),
      )
      .await?;
    let pg_oc: i64 = tx
      .one0("SELECT cm_cnt_org_cat(1::u32, 'alpha')", ())
      .await?;
    let kv_oc: KvI64 = fcli
      .call_arg(Func::ro("cm_cnt_org_cat"), (KvU32(1), "alpha"))
      .await?;
    assert_eq!((pg_oc, kv_oc.get()), (raw_oc, raw_oc), "{label}: org_cat");

    let raw_in: i64 = tx
      .one0(
        "SELECT count(*) FROM public.cm_ev WHERE org = 1::u32 AND cat IN ('alpha', 'beta', 'alpha')",
        (),
      )
      .await?;
    let pg_in: i64 = tx
      .one0("SELECT cm_cnt_in_cat(1::u32, 'alpha', 'beta', 'alpha')", ())
      .await?;
    let kv_in: KvI64 = fcli
      .call_arg(
        Func::ro("cm_cnt_in_cat"),
        (KvU32(1), "alpha", "beta", "alpha"),
      )
      .await?;
    assert_eq!((pg_in, kv_in.get()), (raw_in, raw_in), "{label}: in_cat");

    let raw_or_dis: i64 = tx
      .one0(
        "SELECT count(*) FROM public.cm_ev WHERE (active AND org = 1::u32) OR (NOT active AND cat = 'alpha')",
        (),
      )
      .await?;
    let pg_or_dis: i64 = tx
      .one0("SELECT cm_cnt_or_disjoint(1::u32, 'alpha')", ())
      .await?;
    let kv_or_dis: KvI64 = fcli
      .call_arg(Func::ro("cm_cnt_or_disjoint"), (KvU32(1), "alpha"))
      .await?;
    assert_eq!(
      (pg_or_dis, kv_or_dis.get()),
      (raw_or_dis, raw_or_dis),
      "{label}: or_disjoint"
    );

    let raw_or_ov: i64 = tx
      .one0(
        "SELECT count(*) FROM public.cm_ev WHERE org = 1::u32 OR cat = 'alpha'",
        (),
      )
      .await?;
    let pg_or_ov: i64 = tx
      .one0("SELECT cm_cnt_or_overlap(1::u32, 'alpha')", ())
      .await?;
    let kv_or_ov: KvI64 = fcli
      .call_arg(Func::ro("cm_cnt_or_overlap"), (KvU32(1), "alpha"))
      .await?;
    assert_eq!(
      (pg_or_ov, kv_or_ov.get()),
      (raw_or_ov, raw_or_ov),
      "{label}: or_overlap"
    );

    let pg_cf0: i64 = tx
      .one0("SELECT cm_cnt_const_filter(0::u32, 1::u32)", ())
      .await?;
    let kv_cf0: KvI64 = fcli
      .call_arg(Func::ro("cm_cnt_const_filter"), (KvU32(0), KvU32(1)))
      .await?;
    assert_eq!((pg_cf0, kv_cf0.get()), (0, 0), "{label}: const_filter=0");

    // 3. DISTINCT global, keyed, PK & nullable UNIQUE downgrade
    for org in [1_u32, 2_u32] {
      let raw_dt: i64 = tx
        .one0(
          "SELECT count(DISTINCT tag) FROM public.cm_ev WHERE org = $1",
          (U32(org),),
        )
        .await?;
      let pg_dt: i64 = tx.one0("SELECT cm_cnt_dist_tag($1)", (U32(org),)).await?;
      let kv_dt: KvI64 = fcli
        .call_arg(Func::ro("cm_cnt_dist_tag"), (KvU32(org),))
        .await?;
      assert_eq!(
        (pg_dt, kv_dt.get()),
        (raw_dt, raw_dt),
        "{label}: dist_tag org={org}"
      );
    }
    let raw_dg: i64 = tx
      .one0(
        "SELECT count(DISTINCT tag) FROM public.cm_ev WHERE active",
        (),
      )
      .await?;
    let pg_dg: i64 = tx.one0("SELECT cm_cnt_dist_global_tag()", ()).await?;
    let kv_dg: KvI64 = fcli
      .call_arg(Func::ro("cm_cnt_dist_global_tag"), ())
      .await?;
    assert_eq!(
      (pg_dg, kv_dg.get()),
      (raw_dg, raw_dg),
      "{label}: dist_global_tag"
    );

    let raw_dc: i64 = tx
      .one0("SELECT count(DISTINCT code) FROM public.cm_ev", ())
      .await?;
    let pg_dc: i64 = tx.one0("SELECT cm_cnt_dist_code()", ()).await?;
    let kv_dc: KvI64 = fcli.call_arg(Func::ro("cm_cnt_dist_code"), ()).await?;
    assert_eq!((pg_dc, kv_dc.get()), (raw_dc, raw_dc), "{label}: dist_code");

    // 4. Range across BIGINT (negative & i64::MIN), u8, u128, i128, TEXT
    for (lo, hi) in [
      (i64::MIN, 0_i64),
      (-2050_i64, -1_i64),
      (10_i64, -10_i64),
      (-1_i64, -1_i64),
    ] {
      let raw_rs: i64 = tx
        .one0(
          "SELECT count(*) FROM public.cm_ev WHERE org = 1::u32 AND score >= $1 AND score < $2",
          (lo, hi),
        )
        .await?;
      let pg_rs: i64 = tx
        .one0("SELECT cm_cnt_range_score(1::u32, $1, $2)", (lo, hi))
        .await?;
      let kv_rs: KvI64 = fcli
        .call_arg(
          Func::ro("cm_cnt_range_score"),
          (KvU32(1), KvI64(lo), KvI64(hi)),
        )
        .await?;
      assert_eq!(
        (pg_rs, kv_rs.get()),
        (raw_rs, raw_rs),
        "{label}: range_score ({lo}, {hi})"
      );
    }

    let raw_u128: i64 = tx
      .one0(
        "SELECT count(*) FROM public.cm_ev WHERE big_u >= $1",
        (U128(u128::MAX - 5),),
      )
      .await?;
    let pg_u128: i64 = tx
      .one0("SELECT cm_cnt_range_u128($1)", (U128(u128::MAX - 5),))
      .await?;
    let kv_u128: KvI64 = fcli
      .call_arg(Func::ro("cm_cnt_range_u128"), (KvU128(u128::MAX - 5),))
      .await?;
    assert_eq!(
      (pg_u128, kv_u128.get()),
      (raw_u128, raw_u128),
      "{label}: range_u128"
    );

    let raw_i128: i64 = tx
      .one0(
        "SELECT count(*) FROM public.cm_ev WHERE big_s <= $1",
        (I128(-1),),
      )
      .await?;
    let pg_i128: i64 = tx.one0("SELECT cm_cnt_range_i128($1)", (I128(-1),)).await?;
    let kv_i128: KvI64 = fcli
      .call_arg(Func::ro("cm_cnt_range_i128"), (KvI128(-1),))
      .await?;
    assert_eq!(
      (pg_i128, kv_i128.get()),
      (raw_i128, raw_i128),
      "{label}: range_i128"
    );

    let raw_u8: i64 = tx
      .one0(
        "SELECT count(*) FROM public.cm_ev WHERE tiny > 15::u8 AND tiny <= 200::u8",
        (),
      )
      .await?;
    let pg_u8: i64 = tx
      .one0("SELECT cm_cnt_range_tiny(15::u8, 200::u8)", ())
      .await?;
    let kv_u8: KvI64 = fcli
      .call_arg(Func::ro("cm_cnt_range_tiny"), (KvU8(15), KvU8(200)))
      .await?;
    assert_eq!(
      (pg_u8, kv_u8.get()),
      (raw_u8, raw_u8),
      "{label}: range_tiny"
    );

    let raw_txt: i64 = tx
      .one0(
        "SELECT count(*) FROM public.cm_ev WHERE cat >= 'alpha' AND cat < 'gamma'",
        (),
      )
      .await?;
    let pg_txt: i64 = tx
      .one0("SELECT cm_cnt_range_cat_text('alpha', 'gamma')", ())
      .await?;
    let kv_txt: KvI64 = fcli
      .call_arg(Func::ro("cm_cnt_range_cat_text"), ("alpha", "gamma"))
      .await?;
    assert_eq!(
      (pg_txt, kv_txt.get()),
      (raw_txt, raw_txt),
      "{label}: range_cat_text"
    );

    // 5. GROUP BY (nullable keys + NULLS FIRST/LAST + dual-view count(tag)/DISTINCT + cg: prefix)
    let raw_gs: Vec<(Option<String>, i64, i64, i64, i64)> = tx
      .li(
        "SELECT sub, count(*), count(tag), count(DISTINCT tag), 0::BIGINT FROM public.cm_ev GROUP BY sub ORDER BY sub ASC NULLS FIRST LIMIT 20",
        (),
      )
      .await?
      .into_iter()
      .map(|r| (r.get(0), r.get(1), r.get(2), r.get(3), r.get(4)))
      .collect();
    let pg_gs: Vec<(Option<String>, i64, i64, i64, i64)> = tx
      .li("SELECT * FROM cm_grp_sub_nullable()", ())
      .await?
      .into_iter()
      .map(|r| (r.get(0), r.get(1), r.get(2), r.get(3), r.get(4)))
      .collect();
    let kv_gs: Vec<(Option<String>, KvI64, KvI64, KvI64, KvI64)> =
      fcli.call_arg(Func::ro("cm_grp_sub_nullable"), ()).await?;
    let kv_gs_norm: Vec<(Option<String>, i64, i64, i64, i64)> = kv_gs
      .into_iter()
      .map(|(s, a, b, c, d)| (s, a.get(), b.get(), c.get(), d.get()))
      .collect();
    assert_eq!(pg_gs, raw_gs, "{label}: pg cm_grp_sub_nullable");
    assert_eq!(kv_gs_norm, raw_gs, "{label}: kv cm_grp_sub_nullable");

    let raw_gp: Vec<(Option<String>, i64)> = tx
      .li(
        "SELECT sub, count(*) AS n FROM public.cm_ev WHERE org = 1::u32 GROUP BY sub ORDER BY n DESC, sub DESC NULLS LAST LIMIT 10 OFFSET 0",
        (),
      )
      .await?
      .into_iter()
      .map(|r| (r.get(0), r.get(1)))
      .collect();
    let pg_gp: Vec<(Option<String>, i64)> = tx
      .li("SELECT * FROM cm_grp_prefix(1::u32, 0::u32, 10::u32)", ())
      .await?
      .into_iter()
      .map(|r| (r.get(0), r.get(1)))
      .collect();
    let kv_gp: Vec<(Option<String>, KvI64)> = fcli
      .call_arg(Func::ro("cm_grp_prefix"), (KvU32(1), KvU32(0), KvU32(10)))
      .await?;
    let kv_gp_norm: Vec<(Option<String>, i64)> =
      kv_gp.into_iter().map(|(s, n)| (s, n.get())).collect();
    assert_eq!(pg_gp, raw_gp, "{label}: pg cm_grp_prefix");
    assert_eq!(kv_gp_norm, raw_gp, "{label}: kv cm_grp_prefix");

    let raw_ex: bool = tx
      .one0(
        "SELECT EXISTS(SELECT cat, count(*) FROM public.cm_ev WHERE org = 1::u32 GROUP BY cat)",
        (),
      )
      .await?;
    let pg_ex: bool = tx.one0("SELECT cm_grp_exists(1::u32)", ()).await?;
    let kv_ex: bool = fcli
      .call_arg(Func::ro("cm_grp_exists"), (KvU32(1),))
      .await?;
    assert_eq!((pg_ex, kv_ex), (raw_ex, raw_ex), "{label}: grp_exists");
    OK
  }

  // Empty check
  assert_snapshot(&tx, &fcli, "empty").await?;

  // Full + sparse NULL inserts
  struct CmEvRow<'a> {
    id: u64,
    org: u32,
    cat: &'a str,
    sub: &'a str,
    flag: u8,
    active: bool,
    score: i64,
    tiny: u8,
    big_u: u128,
    big_s: i128,
    code: &'a str,
    tag: &'a str,
  }

  async fn ins_full(
    tx: &hipg::Tx<'_>,
    fcli: &FuncClient<hivk::Client>,
    row: CmEvRow<'_>,
  ) -> Result<Option<u64>> {
    let pg_r: Option<U64> = tx
      .one0(
        "SELECT cm_ev_ins($1, $2, $3, $4, $5, $6, $7, $8, $9, $10, $11, $12)",
        (
          U64(row.id),
          U32(row.org),
          row.cat,
          row.sub,
          U8(row.flag),
          row.active,
          row.score,
          U8(row.tiny),
          U128(row.big_u),
          I128(row.big_s),
          row.code,
          row.tag,
        ),
      )
      .await?;
    let kv_r: Option<KvU64> = fcli
      .call_arg(
        Func::rw("cm_ev_ins"),
        (
          KvU64(row.id),
          KvU32(row.org),
          row.cat,
          row.sub,
          KvU8(row.flag),
          KvU8(u8::from(row.active)),
          KvI64(row.score),
          KvU8(row.tiny),
          KvU128(row.big_u),
          KvI128(row.big_s),
          row.code,
          row.tag,
        ),
      )
      .await?;
    let p = pg_r.map(U64::get);
    let k = kv_r.map(KvU64::get);
    assert_eq!(p, k);
    Ok(p)
  }

  for (row, expected) in [
    (
      CmEvRow {
        id: 1,
        org: 1,
        cat: "alpha",
        sub: "s1",
        flag: 1,
        active: true,
        score: i64::MIN,
        tiny: 0,
        big_u: 0,
        big_s: i128::MIN,
        code: "c1",
        tag: "t1",
      },
      Some(1),
    ),
    (
      CmEvRow {
        id: 2,
        org: 1,
        cat: "alpha",
        sub: "s1",
        flag: 2,
        active: true,
        score: -2050,
        tiny: 16,
        big_u: 1,
        big_s: -1,
        code: "c2",
        tag: "t1",
      },
      Some(2),
    ),
    (
      CmEvRow {
        id: 4,
        org: 2,
        cat: "alpha",
        sub: "s2",
        flag: 2,
        active: false,
        score: 0,
        tiny: 255,
        big_u: u128::MAX,
        big_s: 5,
        code: "c4",
        tag: "t2",
      },
      Some(4),
    ),
    (
      CmEvRow {
        id: 6,
        org: 2,
        cat: "gamma",
        sub: "s1",
        flag: 3,
        active: true,
        score: 5000,
        tiny: 200,
        big_u: 10,
        big_s: 5,
        code: "c6",
        tag: "t2",
      },
      Some(6),
    ),
    (
      CmEvRow {
        id: 1,
        org: 9,
        cat: "dup",
        sub: "dup",
        flag: 9,
        active: false,
        score: 1,
        tiny: 1,
        big_u: 1,
        big_s: -1,
        code: "c9",
        tag: "tx",
      },
      None,
    ),
  ] {
    assert_eq!(ins_full(&tx, &fcli, row).await?, expected);
  }

  // Sparse NULL rows (NULL sub, code, tag)
  for (id, org, cat, flag, active, score, tiny, big_u, big_s) in [
    (
      3_u64, 1_u32, "beta", 1_u8, false, -1_i64, 32_u8, 10_u128, 5_i128,
    ),
    (
      5_u64,
      2_u32,
      "gamma",
      3_u8,
      true,
      1025_i64,
      100_u8,
      u128::MAX,
      -1_i128,
    ),
  ] {
    tx.exec(
      "SELECT cm_ev_ins_sparse($1, $2, $3, $4, $5, $6, $7, $8, $9)",
      (
        U64(id),
        U32(org),
        cat,
        U8(flag),
        active,
        score,
        U8(tiny),
        U128(big_u),
        I128(big_s),
      ),
    )
    .await?;
    let _: () = fcli
      .call_arg(
        Func::rw("cm_ev_ins_sparse"),
        (
          KvU64(id),
          KvU32(org),
          cat,
          KvU8(flag),
          KvU8(u8::from(active)),
          KvI64(score),
          KvU8(tiny),
          KvU128(big_u),
          KvI128(big_s),
        ),
      )
      .await?;
  }
  assert_snapshot(&tx, &fcli, "after_insert").await?;

  // ON CONFLICT DO UPDATE (moves id=1 across org, clears tag/code changes)
  tx.exec(
    "SELECT cm_ev_upsert($1, $2, $3, $4, $5, $6, $7, $8, $9, $10, $11, $12)",
    (
      U64(1),
      U32(2),
      "gamma",
      "s2",
      U8(9),
      false,
      777_i64,
      U8(1),
      U128(1),
      I128(5),
      "c1_upd",
      "t9",
    ),
  )
  .await?;
  let _: () = fcli
    .call_arg(
      Func::rw("cm_ev_upsert"),
      (
        KvU64(1),
        KvU32(2),
        "gamma",
        "s2",
        KvU8(9),
        KvU8(0),
        KvI64(777),
        KvU8(1),
        KvU128(1),
        KvI128(5),
        "c1_upd",
        "t9",
      ),
    )
    .await?;
  assert_snapshot(&tx, &fcli, "after_upsert").await?;

  // Clear tags/sub/code for org=1 -> tests all-NULL group + DISTINCT->0 decrement
  tx.exec("SELECT cm_ev_upd_clear_tag(1::u32)", ()).await?;
  let _: () = fcli
    .call_arg(Func::rw("cm_ev_upd_clear_tag"), (KvU32(1),))
    .await?;
  assert_snapshot(&tx, &fcli, "after_clear_org1").await?;

  // Multi-row UPDATE on org=2
  tx.exec(
    "SELECT cm_ev_upd_org(2::u32, false, 'shared_2', 42::BIGINT)",
    (),
  )
  .await?;
  let _: () = fcli
    .call_arg(
      Func::rw("cm_ev_upd_org"),
      (KvU32(2), KvU8(0), "shared_2", KvI64(42)),
    )
    .await?;
  assert_snapshot(&tx, &fcli, "after_upd_org2").await?;

  // Single-row & multi-row DELETE
  tx.exec("SELECT cm_ev_del_id(4::u64)", ()).await?;
  let _: () = fcli.call_arg(Func::rw("cm_ev_del_id"), (KvU64(4),)).await?;
  assert_snapshot(&tx, &fcli, "after_del_id4").await?;

  tx.exec("SELECT cm_ev_del_org(2::u32)", ()).await?;
  let _: () = fcli
    .call_arg(Func::rw("cm_ev_del_org"), (KvU32(2),))
    .await?;
  assert_snapshot(&tx, &fcli, "after_del_org2").await?;

  // TRUNCATE on PG + full delete on remaining org=1 & re-verify empty state
  tx.batch("TRUNCATE public.cm_ev;").await?;
  let _: () = fcli
    .call_arg(Func::rw("cm_ev_del_org"), (KvU32(1),))
    .await?;
  assert_snapshot(&tx, &fcli, "after_truncate").await?;

  tx.rollback().await?;
  fcli.client().flushdb().await?;
  fcli.close().await?;
  pg_client.close().await?;
  lock.close().await?;
  OK
}

#[hio::test]
async fn test_live_pg19_fn_fixtures_compatible() -> Void {
  if env::var("BASE0_TEST_PG").ok().as_deref() != Some("1") {
    info!("skip live pg19 function fixture check (set BASE0_TEST_PG=1 to run)");
    return OK;
  }

  let db = env::var("POSTGRES_DB").unwrap_or_else(|_| "site$0".to_owned());
  let (lock, mut client) = pg_pair(&db).await?;

  // Exercise the exact function bundle used by site installation, in dependency order.
  let sql =
    fs::read_to_string(Path::new(env!("CARGO_MANIFEST_DIR")).join("../sql/gen/site_fn.sql"))?;
  let tx = client.tx().await?;
  tx.batch(&sql).await?;

  let uid: U64 = tx.one0("SELECT iam_uid_add('pg_fn_smoke')", ()).await?;
  let mail_id: U64 = tx
    .one0(
      "SELECT iam_mail_bind($1, 'example.com', 'pg_smoke')",
      (uid,),
    )
    .await?;
  assert!(*mail_id > 0);
  let log_id: U64 = tx
    .one0(
      "SELECT audit_log_add($1, 0::u64, 'smoke', 0::u64, '203.0.113.1'::inet, 'ok'::bytea)",
      (uid,),
    )
    .await?;
  assert!(*log_id > 0);
  let log_row_li = tx
    .li("SELECT * FROM audit_log_by_action('smoke')", ())
    .await?;
  assert_eq!(log_row_li.len(), 1);

  tx.rollback().await?;
  client.close().await?;
  lock.close().await?;
  OK
}
