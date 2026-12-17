local function u8b(v) return string.char(v) end
local function u32b(n)
  local b = {}
  for i = 4, 1, -1 do
    b[i] = n % 256
    n = (n - b[i]) / 256
  end
  return string.char((table.unpack or unpack)(b))
end
local function boolb(v) return v and '\1' or '\0' end

local TWO32 = 4294967296
local function i64b(n)
  if n >= 0 then
    return u64b(n)
  end
  local a = -n
  local lo = a % TWO32
  local hi = (a - lo) / TWO32
  local nlo = (TWO32 - lo) % TWO32
  local borrow = (lo == 0) and 0 or 1
  local nhi = (TWO32 - 1 - hi + (1 - borrow)) % TWO32
  return u32b(nhi) .. u32b(nlo)
end

local function dec_i64(s)
  local b1, b2, b3, b4, b5, b6, b7, b8 = string.byte(s, 1, 8)
  local hi = ((b1 * 256 + b2) * 256 + b3) * 256 + b4
  local lo = ((b5 * 256 + b6) * 256 + b7) * 256 + b8
  if b1 >= 128 then
    return -(((TWO32 - 1 - hi) * TWO32) + (TWO32 - lo))
  end
  return hi * TWO32 + lo
end

local I64_MIN = '\128\0\0\0\0\0\0\0'
local U128_ZERO = string.rep('\0', 16)
local U128_ONE = string.rep('\0', 15) .. '\1'
local U128_TEN = string.rep('\0', 15) .. '\10'
local U128_MAX = string.rep('\255', 16)
local I128_MIN = '\128' .. string.rep('\0', 15)
local I128_NEG1 = string.rep('\255', 16)
local I128_POS5 = string.rep('\0', 15) .. '\5'

-- Empty table checks across all 4 categories.
assert(dec_i64(call('cm_cnt_total')) == 0)
assert(dec64(call('cm_cnt_total_u64')) == 0)
assert(dec_i64(call('cm_cnt_null_col')) == 0)
assert(dec_i64(call('cm_cnt_null_lit')) == 0)
assert(dec_i64(call('cm_cnt_contradiction')) == 0)
assert(dec_i64(call('cm_cnt_active')) == 0)
assert(dec_i64(call('cm_cnt_dist_global_tag')) == 0)
assert(dec_i64(call('cm_cnt_dist_id')) == 0)
assert(dec_i64(call('cm_cnt_dist_code')) == 0)
assert(call('cm_grp_exists', u32b(1)) == false)
assert(#call('cm_grp_cat', u32b(1)) == 0)
assert(#call('cm_grp_sub_nullable') == 0)
assert(dec_i64(call('cm_cnt_offset', u32b(0))) == 0)
assert(call('cm_cnt_offset', u32b(1)) == nil)

-- Insert rich rows (positive/negative i64 & i128, u128::MAX, NULLs, shared/unique codes/tags).
assert(call('cm_ev_ins', u64b(1), u32b(1), 'alpha', 's1', u8b(1), boolb(true), I64_MIN, u8b(0), U128_ZERO, I128_MIN, 'c1', 't1') == u64b(1))
assert(call('cm_ev_ins', u64b(2), u32b(1), 'alpha', 's1', u8b(2), boolb(true), i64b(-2050), u8b(16), U128_ONE, I128_NEG1, 'c2', 't1') == u64b(2))
assert(call('cm_ev_ins', u64b(3), u32b(1), 'beta', nil, u8b(1), boolb(false), i64b(-1), u8b(32), U128_TEN, I128_POS5, nil, nil) == u64b(3))
assert(call('cm_ev_ins', u64b(4), u32b(2), 'alpha', 's2', u8b(2), boolb(false), i64b(0), u8b(255), U128_MAX, I128_POS5, 'c4', 't2') == u64b(4))
assert(call('cm_ev_ins', u64b(5), u32b(2), 'gamma', nil, u8b(3), boolb(true), i64b(1025), u8b(100), U128_MAX, I128_NEG1, nil, 't2') == u64b(5))
assert(call('cm_ev_ins', u64b(6), u32b(2), 'gamma', 's1', u8b(3), boolb(true), i64b(5000), u8b(200), U128_TEN, I128_POS5, 'c6', nil) == u64b(6))
-- Duplicate ON CONFLICT DO NOTHING leaves counts unchanged.
assert(call('cm_ev_ins', u64b(1), u32b(9), 'dup', 'dup', u8b(9), boolb(false), i64b(1), u8b(1), U128_ONE, I128_NEG1, 'c9', 'tx') == nil)

-- Category 1 & 2 checks.
assert(dec_i64(call('cm_cnt_total')) == 6)
assert(dec64(call('cm_cnt_total_u64')) == 6)
assert(dec_i64(call('cm_cnt_null_col')) == 4) -- rows 1,2,4,5 have tag != nil
assert(dec_i64(call('cm_cnt_null_lit')) == 0)
assert(dec_i64(call('cm_cnt_contradiction')) == 0)
assert(dec_i64(call('cm_cnt_active')) == 4) -- rows 1,2,5,6
assert(dec_i64(call('cm_cnt_inactive')) == 2) -- rows 3,4
assert(dec_i64(call('cm_cnt_flag', u8b(1))) == 2)
assert(dec_i64(call('cm_cnt_org_cat', u32b(1), 'alpha')) == 2)
assert(dec_i64(call('cm_cnt_org_cat', u32b(1), nil)) == 0)

-- IN with duplicates + nil runtime param + col = $1 OR col = $2.
assert(dec_i64(call('cm_cnt_in_cat', u32b(1), 'alpha', 'alpha', nil)) == 2)
assert(dec_i64(call('cm_cnt_in_cat', u32b(1), 'alpha', 'beta', 'missing')) == 3)
assert(dec_i64(call('cm_cnt_in_cat', u32b(1), nil, nil, nil)) == 0)
assert(dec_i64(call('cm_cnt_or_eq_same', 'alpha', 'gamma')) == 5)
assert(dec_i64(call('cm_cnt_or_eq_same', 'beta', nil)) == 1)

-- 2-way OR disjoint (Sum) & overlap (InclExcl).
-- active & org=1 -> {1,2}; not active & cat='alpha' -> {4}. Sum = 3.
assert(dec_i64(call('cm_cnt_or_disjoint', u32b(1), 'alpha')) == 3)
-- org=1 -> {1,2,3} (3); cat='alpha' -> {1,2,4} (3); both -> {1,2} (2); 3+3-2 = 4.
assert(dec_i64(call('cm_cnt_or_overlap', u32b(1), 'alpha')) == 4)
assert(dec_i64(call('cm_cnt_const_filter', u32b(0), u32b(1))) == 0)
assert(dec_i64(call('cm_cnt_const_filter', u32b(5), u32b(1))) == 3)

-- DISTINCT global, keyed, PK downgrade, nullable UNIQUE downgrade.
assert(dec_i64(call('cm_cnt_dist_tag', u32b(1))) == 1) -- only 't1'
assert(dec_i64(call('cm_cnt_dist_tag', u32b(2))) == 1) -- only 't2'
assert(dec_i64(call('cm_cnt_dist_global_tag')) == 2) -- active tags: 't1', 't2'
assert(dec_i64(call('cm_cnt_dist_id')) == 6)
assert(dec_i64(call('cm_cnt_dist_code')) == 4) -- 'c1','c2','c4','c6'

-- Range checks across BIGINT (signed/MIN), u8, u128, i128, TEXT, inverted/equal/NULL bounds.
assert(dec_i64(call('cm_cnt_range_score', u32b(1), I64_MIN, i64b(0))) == 3) -- I64_MIN, -2050, -1
assert(dec_i64(call('cm_cnt_range_score', u32b(1), i64b(-2050), i64b(-1))) == 1) -- only -2050
assert(dec_i64(call('cm_cnt_range_score', u32b(1), i64b(10), i64b(-10))) == 0) -- inverted
assert(dec_i64(call('cm_cnt_range_score', u32b(1), i64b(-1), i64b(-1))) == 0) -- hi exclusive
assert(dec_i64(call('cm_cnt_range_score_inc', u32b(1), i64b(-1), i64b(-1))) == 1) -- both inclusive
assert(dec_i64(call('cm_cnt_range_score', u32b(1), nil, i64b(0))) == 0)
assert(dec_i64(call('cm_cnt_range_tiny', u8b(15), u8b(200))) == 4) -- 16, 32, 100, 200
assert(dec_i64(call('cm_cnt_range_u128', U128_MAX)) == 2)
assert(dec_i64(call('cm_cnt_range_i128', I128_NEG1)) == 3) -- I128_MIN, NEG1, NEG1
assert(dec_i64(call('cm_cnt_range_cat_text', 'alpha', 'gamma')) == 4) -- alpha x3, beta x1

-- GROUP BY single/prefix/nullable + ORDER BY NULLS FIRST/LAST + LIMIT/OFFSET.
assert(call('cm_grp_exists', u32b(1)) == true)
assert(call('cm_grp_exists', u32b(999)) == false)
local g1 = call('cm_grp_cat', u32b(1))
assert(#g1 == 2 and g1[1][1] == 'alpha' and dec_i64(g1[1][2]) == 2 and g1[2][1] == 'beta' and dec_i64(g1[2][2]) == 1)

local gs = call('cm_grp_sub_nullable')
-- Groups: nil (rows 3,5: n=2, nn=1, nd=1, nz=0), 's1' (rows 1,2,6: n=3, nn=2, nd=1, nz=0), 's2' (row 4: n=1, nn=1, nd=1, nz=0)
assert(#gs == 3)
assert(gs[1][1] == cjson.null and dec_i64(gs[1][2]) == 2 and dec_i64(gs[1][3]) == 1 and dec_i64(gs[1][4]) == 1 and dec_i64(gs[1][5]) == 0)
assert(gs[2][1] == 's1' and dec_i64(gs[2][2]) == 3 and dec_i64(gs[2][3]) == 2 and dec_i64(gs[2][4]) == 1 and dec_i64(gs[2][5]) == 0)
assert(gs[3][1] == 's2' and dec_i64(gs[3][2]) == 1 and dec_i64(gs[3][3]) == 1 and dec_i64(gs[3][4]) == 1 and dec_i64(gs[3][5]) == 0)

-- cg: prefix query on org=1: {'s1':2, nil:1}; DESC n, DESC sub NULLS LAST -> s1 first, nil last
local gp = call('cm_grp_prefix', u32b(1), u32b(0), u32b(10))
assert(#gp == 2 and gp[1][1] == 's1' and gp[2][1] == cjson.null)
local gp_off = call('cm_grp_prefix', u32b(1), u32b(1), u32b(1))
assert(#gp_off == 1 and gp_off[1][1] == cjson.null)

-- Scalar subquery inside SELECT.
local ss = call('cm_scalar_sub', u64b(4), u32b(1))
assert(#ss == 1 and ss[1][1] == 'alpha' and dec_i64(ss[1][2]) == 3)

-- Mutations: ON CONFLICT DO UPDATE (moves org, clears tag, changes sub).
call('cm_ev_upsert', u64b(1), u32b(2), 'gamma', nil, u8b(9), boolb(false), i64b(777), u8b(1), U128_ONE, I128_POS5, nil, 't9')
assert(dec_i64(call('cm_cnt_total')) == 6)
assert(dec_i64(call('cm_cnt_active')) == 3)
assert(dec_i64(call('cm_cnt_org_cat', u32b(1), 'alpha')) == 1)
assert(dec_i64(call('cm_cnt_dist_code')) == 3) -- c1 removed -> {c2, c4, c6}
assert(dec_i64(call('cm_cnt_dist_tag', u32b(2))) == 2) -- {'t2', 't9'}
assert(dec_i64(call('cm_cnt_dist_global_tag')) == 2) -- active tags: {'t1', 't2'}

-- All-NULL group edge case: clear tags for org=1 -> row 2 has sub='s1', tag=nil; check row 3 has sub=nil, tag=nil.
call('cm_ev_upd_clear_tag', u32b(1))
assert(dec_i64(call('cm_cnt_dist_tag', u32b(1))) == 0)
-- Create an isolated all-NULL group sub='s_nulls' with NULL tag.
assert(call('cm_ev_ins', u64b(7), u32b(3), 'delta', 's_nulls', u8b(4), boolb(true), i64b(10), u8b(4), U128_ZERO, I128_POS5, nil, nil) == u64b(7))
local gs2 = call('cm_grp_sub_nullable')
local found_s_nulls = false
for i = 1, #gs2 do
  if gs2[i][1] == 's_nulls' then
    found_s_nulls = true
    assert(dec_i64(gs2[i][2]) == 1 and dec_i64(gs2[i][3]) == 0 and dec_i64(gs2[i][4]) == 0)
  end
end
assert(found_s_nulls, 'all-NULL group must still appear with count(*)=1 and count(tag)/DISTINCT=0')

-- Multi-row UPDATE + DELETE.
call('cm_ev_upd_org', u32b(2), boolb(false), 'shared_2', i64b(42))
assert(dec_i64(call('cm_cnt_dist_tag', u32b(2))) == 1)
assert(dec_i64(call('cm_cnt_range_score_inc', u32b(2), i64b(42), i64b(42))) == 4) -- rows 1,4,5,6 moved to score=42
call('cm_ev_del_id', u64b(7))
call('cm_ev_del_org', u32b(1))
call('cm_ev_del_org', u32b(2))
assert(dec_i64(call('cm_cnt_total')) == 0)
assert(dec_i64(call('cm_cnt_dist_global_tag')) == 0)
assert(#call('cm_grp_sub_nullable') == 0)

-- @bounded circuit breaker on >max_limit distinct groups (with LIMIT succeeds; without LIMIT errors).
for i = 1, 4105 do
  assert(call('cm_ev_ins_sparse', u64b(1000 + i), u32b(10), 'k' .. i, u8b(1), boolb(true), i64b(i), u8b(1), U128_ZERO, I128_POS5) == nil)
end
local top5 = call('cm_grp_bounded')
assert(#top5 == 5)
local ok_b, err_b = pcall(call, 'cm_grp_bounded_nolim')
assert(not ok_b and tostring(err_b):find('result exceeds max_limit'), 'expected @bounded limit error without LIMIT: ' .. tostring(err_b))
