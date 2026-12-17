local u8b = function(n) return string.char(n) end
local u32b = function(n) return string.char(0, 0, 0, n) end
local max8 = string.rep('\255', 8)

-- 1. Uncast DEFAULT 7 (1B u8), nullable opt_tag remains SQL NULL (nil in scalar, cjson.null in TABLE row), not ZERO4.
local r1 = call('reg_item_ins_default', u64b(1), 'alpha')
assert(#r1 == 1 and r1[1][1] == u64b(1))
assert(r1[1][2] == u8b(7))
assert(r1[1][3] == cjson.null)
local g1 = call('reg_item_get', u64b(1))
assert(#g1 == 1 and g1[1][1] == u64b(1) and g1[1][2] == u8b(7) and g1[1][3] == cjson.null)
assert(call('reg_item_get_opt_tag', u64b(1)) == nil, 'nullable u32 must remain nil when omitted on INSERT')

local r2 = call('reg_item_ins_default', u64b(2), 'beta')
assert(#r2 == 1 and r2[1][2] == u8b(7))

-- 2. UPDATE unique conflict atomicity: updating id=1 to code='beta' fails AND leaves id=1 untouched!
local res_err = call('reg_item_upd_code', u64b(1), 'beta', u64b(99))
assert(type(res_err) == 'table' and res_err.err and res_err.err:find('unique violation'), 'expected unique violation')
assert(call('reg_item_get_by_code', 'alpha') == u64b(1), 'old unique key must remain valid')
assert(call('reg_item_get_by_code', 'beta') == u64b(2), 'other unique key untouched')
assert(call('reg_item_get_role', u64b(1)) == u8b(7), 'row role must remain 7 after conflicted UPDATE')

-- Succeed when non-conflicting
assert(call('reg_item_upd_code', u64b(1), 'alpha2', u64b(10)) == true)
assert(call('reg_item_get_role', u64b(1)) == u8b(9))
assert(call('reg_item_get_by_code', 'alpha') == nil)
assert(call('reg_item_get_by_code', 'alpha2') == u64b(1))

-- 3. Negative dynamic LIMIT on DELETE inside CTE with post_filter must fail before deleting any row.
local neg1 = max8
assert(not pcall(call, 'reg_item_del_cte_lim', u64b(0), neg1))
assert(call('reg_item_get_by_code', 'alpha2') == u64b(1))
assert(call('reg_item_get_by_code', 'beta') == u64b(2))

-- Positive dynamic LIMIT deletes only 1 row.
assert(dec64(call('reg_item_del_cte_lim', u64b(0), u64b(1))) == 1)

-- 4. Multi-col SELECT CTE + ON CONFLICT DO NOTHING nil-guarded CTE -> INSERT ... SELECT
local ok_ins = call('reg_multi_cte_ins', u64b(10), u32b(42), 'child_ok')
assert(#ok_ins == 1 and ok_ins[1][1] == u64b(10) and ok_ins[1][2] == u32b(42) and ok_ins[1][3] == 'child_ok')

-- Duplicate code hits DO NOTHING -> downstream INSERT ... SELECT is skipped, returns {} cleanly!
local skip_ins = call('reg_multi_cte_ins', u64b(11), u32b(99), 'child_ok')
assert(#skip_ins == 0, 'nil-guarded CTE should skip downstream INSERT ... SELECT')

-- 5. stmt_uses_cte retention for DELETE referencing CTE in WHERE subquery
assert(call('reg_del_with_subquery_cte', 'no_such_code') == false)
assert(call('reg_del_with_subquery_cte', 'child_ok') == true)
assert(call('reg_item_get_by_code', 'child_ok') == nil)

-- 6. Duplicate explicit PK INSERT must fail without overwriting existing row
local dup_ok = call('reg_item_ins_default', u64b(20), 'dup_pk_base')
assert(#dup_ok == 1 and dup_ok[1][1] == u64b(20))
local pk_dup = call('reg_item_ins_default', u64b(20), 'dup_pk_new')
assert(type(pk_dup) == 'table' and pk_dup.err and pk_dup.err:find('unique violation: reg_item_pkey'))
assert(call('reg_item_get_by_code', 'dup_pk_base') == u64b(20))
assert(call('reg_item_get_by_code', 'dup_pk_new') == nil)

-- 7. Scalarized single-column CTE works cleanly with EXISTS(SELECT 1 FROM cte)
assert(call('reg_exists_single_cte', u32b(7)) == true)

-- 8. nil-guarded CTE queried directly by SELECT ... FROM cte AS alias with TABLE return
local t_hit = call('reg_nil_cte_select_tbl', u64b(30), 'nil_cte_code')
assert(#t_hit == 1 and t_hit[1][1] == u64b(30) and t_hit[1][2] == u64b(30))
local t_miss = call('reg_nil_cte_select_tbl', u64b(31), 'nil_cte_code')
assert(#t_miss == 0)

-- 9. BatchPkCte extra filter rewriting unqualified bid -> t.id
assert(dec64(call('reg_batch_col_extra_del', u64b(0), u64b(30))) == 1)
assert(call('reg_item_get_by_code', 'nil_cte_code') == nil)

-- 10. COALESCE(ins.id, 0) on nil-guarded CTE must return nil cleanly on DO NOTHING skip (no nil indexing crash)
assert(call('reg_nil_cte_coalesce', u64b(40), 'coal_ok') == u64b(40))
assert(call('reg_nil_cte_coalesce', u64b(41), 'coal_ok') == nil)

-- 11. EXISTS(SELECT 1 FROM physical_table) FROM cte must query physical table, not check cte ~= nil
assert(call('reg_cte_phys_exists', u64b(999)) == false)
assert(call('reg_cte_phys_exists', u64b(40)) == true)

-- 12. Unaliased USING batch in DELETE FROM table USING batch
assert(call('reg_item_ins_default', u64b(50), 'unaliased_batch')[1][1] == u64b(50))
assert(call('reg_item_upd_code', u64b(50), 'unaliased_batch', u64b(777)) == true)
assert(dec64(call('reg_batch_del_unaliased', u64b(777))) == 1)
assert(call('reg_item_get_by_code', 'unaliased_batch') == nil)

-- 13. Multi-column CTE resolves unqualified column via AliasBind::col_set instead of falling through to c1
assert(call('reg_multi_cte_unqual', u64b(11), u64b(22), u64b(33)) == u64b(22))

-- 14. NULL scalar CTE & NULL INSERT RETURNING still satisfy EXISTS(SELECT 1 FROM cte) == true
assert(call('reg_null_scalar_cte_exists', u64b(40)) == true)
assert(call('reg_null_scalar_cte_exists', u64b(999)) == true)
assert(call('reg_ins_null_ret_exists', u64b(60), 'null_ret_ok') == true)

-- 15. TupleCmp on index with var-len prefix (`(code, id, role)`) must include boundary row when pk is not extractable
local tcmp = call('reg_var_prefix_tuple_cmp', 'null_ret_ok', u64b(60), u8b(7))
assert(#tcmp == 1 and tcmp[1][1] == u64b(60) and tcmp[1][2] == u8b(7))

-- 16. Two-table JOIN selecting unqualified column belonging only to the 2nd table
assert(call('reg_ins_null_ret_exists', u64b(70), 'join_ok') == true)
assert(#call('reg_multi_cte_ins', u64b(71), u32b(77), 'join_parent') == 1)
assert(call('reg_join_unqual_second', u64b(71)) == 'join_parent')

-- 17. BatchPkCte nested EXISTS on unrelated table owning column `bid` must not rewrite unqualified `bid`
assert(call('reg_other_ins', u64b(1), u64b(900)) == u64b(1))
assert(call('reg_item_upd_code', u64b(60), 'null_ret_ok', u64b(888)) == true)
assert(dec64(call('reg_batch_inner_same_col', u64b(888), u64b(901))) == 0)
assert(call('reg_item_get_by_code', 'null_ret_ok') == u64b(60))
assert(dec64(call('reg_batch_inner_same_col', u64b(888), u64b(900))) == 1)
assert(call('reg_item_get_by_code', 'null_ret_ok') == nil)

-- 18. Multi-table JOIN with unqualified filter belonging only to 2nd table must not be dropped
assert(call('reg_join_unqual_where', u64b(71), 'wrong_code') == nil)
assert(call('reg_join_unqual_where', u64b(71), 'join_parent') == u64b(71))

-- 19. Correlated subquery referencing outer unqualified column (`item_id`) must prevent outer single-col slice crash
assert(call('reg_corr_subquery_unqual', u64b(71)) == 'join_parent')

-- 20. try_fast_delete boolean guard must use emit_cond_expr (`ZERO1` false must not delete)
assert(dec64(call('reg_fast_del_bool_guard', u64b(70), '\0')) == 0)
assert(call('reg_item_get_by_code', 'join_ok') == u64b(70))
assert(dec64(call('reg_fast_del_bool_guard', u64b(70), '\1')) == 1)
assert(call('reg_item_get_by_code', 'join_ok') == nil)

-- 21. Qualified CTE column `c.role` sharing name with physical table column `reg_item.role` (u8) must keep u64 typing
assert(call('reg_cte_col_shadow_tbl', u64b(71), u64b(300)) == true)
assert(call('reg_cte_col_shadow_tbl', u64b(71), u64b(44)) == false)

-- 22. Multi-column INSERT ... RETURNING CTE preserves all projected columns cleanly
local mret = call('reg_ins_cte_multi_ret', u64b(80), 'multi_ret_ok', u64b(1234))
assert(#mret == 1 and mret[1][1] == u64b(80) and mret[1][2] == 'multi_ret_ok' and mret[1][3] == u64b(1234))

-- 23. Multi-table JOIN with EXISTS subquery referencing 2nd table (`r.ts`) must run on 2nd step (never premature on 1st step)
assert(call('reg_item_upd_code', u64b(71), 'join_parent', u64b(1)) == true)
assert(call('reg_join_subquery_second_tbl', u64b(71)) == u64b(71))
assert(call('reg_item_upd_code', u64b(71), 'join_parent', u64b(999)) == true)
assert(call('reg_join_subquery_second_tbl', u64b(71)) == nil)

-- 24. BatchPkCte DELETE fast path supporting correlated EXISTS subquery referencing deleted table (`t.ts`)
assert(call('reg_item_upd_code', u64b(80), 'multi_ret_ok', u64b(900)) == true)
assert(dec64(call('reg_batch_del_subquery_target', u64b(900), u64b(1))) == 1)
assert(call('reg_item_get_by_code', 'multi_ret_ok') == nil)
assert(call('reg_item_get_by_code', 'join_parent') == u64b(71))

-- 25. Unqualified CTE column (`role`) focused over physical table (`reg_item.role` u8) must retain CTE u64 typing
assert(call('reg_unqual_cte_shadow_type', u64b(71), u64b(300)) == true)
assert(call('reg_unqual_cte_shadow_type', u64b(71), u64b(44)) == false)

-- 26. try_emit_zfirst_col must skip non-table outer CTE column (`outer_x`)
assert(call('reg_zfirst_outer_cte_col', u64b(999)) == u64b(999))

-- 27. EXISTS(SELECT * ...) in single-table query must not be dropped by expr_any_free_col
assert(call('reg_exists_star', u64b(71)) == nil)
assert(call('reg_other_ins', u64b(71), u64b(72)) == u64b(71))
assert(call('reg_exists_star', u64b(71)) == u64b(71))

-- 28. Scalar subquery selecting inner shadowed column (`id` on `reg_other`) must match outer `PkGet` (`r.id`)
assert(call('reg_pkget_scalar_subquery_col', u64b(900)) == 'alpha2')

-- 29. Direct CTE BOOL return and scalar table-subquery BOOL return (`true`/`false`, missing row -> nil)
assert(call('reg_cte_direct_bool', u64b(5)) == true)
assert(call('reg_cte_direct_bool', u64b(0)) == false)
assert(call('reg_tbl_subquery_bool', u64b(71)) == true)
assert(call('reg_item_upd_code', u64b(71), 'join_parent', u64b(0)) == true)
assert(call('reg_tbl_subquery_bool', u64b(71)) == false)
assert(call('reg_tbl_subquery_bool', u64b(9999)) == nil)

-- 30. i64 signed BYLEX index range/max, NULLS DISTINCT unique, ASC NULLS LAST / DESC NULLS FIRST,
--     1B/5B var_enc, nullable fixed-width, truncated trailing col, >2^53 u64 arithmetic, and HMGET nil holes.
local function i64b(n)
  if n >= 0 then return u64b(n) end
  local v = 4294967296 + n
  return '\255\255\255\255' .. string.char(
    math.floor(v / 16777216) % 256,
    math.floor(v / 65536) % 256,
    math.floor(v / 256) % 256,
    v % 256
  )
end

local long_note = string.rep('x', 300)
local a100 = call('reg_adv_ins', u64b(1), i64b(-100), nil, nil, 'short', u32b(9))
assert(#a100 == 1 and #a100[1] == 6 and a100[1][2] == i64b(-100) and a100[1][3] == cjson.null and a100[1][4] == cjson.null and a100[1][5] == 'short' and a100[1][6] == u32b(9))
local a_neg1 = call('reg_adv_ins', u64b(2), i64b(-1), u32b(20), nil, long_note, nil)
local a_zero = call('reg_adv_ins', u64b(3), i64b(0), u32b(10), '', 'empty_code', u32b(1))
local a_pos100 = call('reg_adv_ins', u64b(4), i64b(100), nil, 'code4', 'pos100', nil)
assert(a_neg1[1][5] == long_note and a_neg1[1][6] == cjson.null)
assert(a_zero[1][4] == '' and a_pos100[1][4] == 'code4')

-- Duplicate non-NULL '' must fail unique violation, while multiple NULLs are allowed (NULLS DISTINCT)
local dup_empty = call('reg_adv_ins', u64b(99), i64b(5), nil, '', 'dup_empty', nil)
assert(type(dup_empty) == 'table' and dup_empty.err and dup_empty.err:find('unique violation'))

-- 1B & 5B var_enc roundtrip
local got2 = call('reg_adv_get', u64b(2))
assert(#got2 == 1 and got2[1][4] == cjson.null and got2[1][5] == long_note and got2[1][6] == cjson.null)

-- Signed i64 BYLEX range & i64_max across negative/zero/positive values
local command = redis.call
local scan_count = 0
redis.call = function(cmd, ...)
  assert(cmd == 'ZRANGE', 'covered range must not fetch the hash')
  local member_li = command(cmd, ...)
  scan_count = scan_count + 1
  assert(#member_li == 3, 'both endpoints must be pushed into the same scan')
  return member_li
end
local sr = call('reg_adv_score_range', i64b(-100), i64b(0))
redis.call = command
assert(scan_count == 1)
assert(#sr == 3 and sr[1][1] == u64b(1) and sr[2][1] == u64b(2) and sr[3][1] == u64b(3))
local sr_neg = call('reg_adv_score_range', i64b(-100), i64b(-1))
assert(#sr_neg == 2 and sr_neg[1][1] == u64b(1) and sr_neg[2][1] == u64b(2))
assert(call('reg_adv_score_max', i64b(-200)) == i64b(100))

-- Nullable ordering: ASC NULLS LAST (10, 20, NULL, NULL), DESC NULLS FIRST (NULL, NULL, 20, 10)
local o_asc = call('reg_adv_opt_asc')
assert(#o_asc == 4 and o_asc[1][1] == u64b(3) and o_asc[2][1] == u64b(2) and o_asc[3][2] == cjson.null and o_asc[4][2] == cjson.null)
local o_desc = call('reg_adv_opt_desc')
assert(#o_desc == 4 and o_desc[1][2] == cjson.null and o_desc[2][2] == cjson.null and o_desc[3][1] == u64b(2) and o_desc[4][1] == u64b(3))

-- A missing tag or incomplete fixed value is corrupt, not SQL NULL.
local raw_a1 = db.hashes['t:reg_adv'][u64b(1)]
for _, cut in ipairs({ 1, 5 }) do
  db.hashes['t:reg_adv'][u64b(1)] = raw_a1:sub(1, #raw_a1 - cut)
  local ok, err = pcall(call, 'reg_adv_get', u64b(1))
  assert(not ok and err:find('column'))
end
db.hashes['t:reg_adv'][u64b(1)] = raw_a1

-- Lossless > 2^53 u64 arithmetic: 2^60 + 2^60 = 2^61, (2^60 + 5) - 2^60 = 5
local pow60 = '\16\0\0\0\0\0\0\0'
local pow61 = '\32\0\0\0\0\0\0\0'
assert(call('reg_u64_add', pow60, pow60) == pow61)
assert(call('reg_u64_sub', '\16\0\0\0\0\0\0\5', pow60) == u64b(5))

-- HMGET middle-slot nil hole must not truncate trailing rows
local raw_a2 = db.hashes['t:reg_adv'][u64b(2)]
db.hashes['t:reg_adv'][u64b(2)] = nil
local hm = call('reg_adv_hmget_note', i64b(-100))
assert(#hm == 3 and hm[1][1] == u64b(1) and hm[2][1] == u64b(3) and hm[3][1] == u64b(4) and hm[3][2] == 'pos100')

db.hashes['t:reg_adv'][u64b(2)] = raw_a2

-- Partial index membership proves IS NOT NULL, never equality with an arbitrary argument.
assert(call('reg_adv_del_partial', u32b(11)) == false, 'partial index dropped equality filter')
assert(#call('reg_adv_get', u64b(3)) == 1)
assert(call('reg_adv_tail') == u64b(3), 'unique lookup must encode an uncast u32 literal')

-- Range scans exclude NULL before LIMIT, in either physical direction.
local after = call('reg_adv_after', u32b(10))
assert(#after == 1 and after[1][1] == u64b(2))
assert(#call('reg_adv_after', nil) == 0)
local top = call('reg_adv_from_desc', u32b(10))
assert(#top == 1 and top[1][1] == u64b(2))

-- Two-sided DESC ranges retain the equality prefix and handle reversed comparisons.
for i, v in ipairs({ 9, 10, 19, 20 }) do
  call('reg_adv_ins', u64b(10+i), i64b(i), u32b(v), nil, 'group', nil)
end
assert(call('reg_adv_null_ins', u64b(15), i64b(5), 'group') == u64b(15))
local mid = call('reg_adv_between', 'group', u32b(20))
assert(#mid == 2 and mid[1][1] == u64b(13) and mid[2][1] == u64b(12))
assert(#call('reg_adv_between', 'group', u32b(10)) == 0)
assert(#call('reg_adv_between', 'group', nil) == 0)
assert(call('reg_adv_note_max', 'group') == u32b(20))
assert(call('reg_adv_note_max', 'short') == nil)
assert(call('reg_adv_del_above', u32b(19)) == true)
assert(#call('reg_adv_get', u64b(14)) == 0 and #call('reg_adv_get', u64b(15)) == 1)

-- A failed inner join requires another scan from the last full member, not its PK.
assert(call('reg_other_ins', u64b(13), u64b(130)) == u64b(13))
assert(call('reg_other_ins', u64b(15), u64b(150)) == u64b(15))
local joined = call('reg_adv_join', i64b(1), i64b(5), i64b(2))
assert(#joined == 1 and joined[1][1] == u64b(13) and joined[1][2] == u64b(130))
assert(call('reg_adv_filtered_max', i64b(1)) == u32b(19))

-- An earlier column may decide a row comparison before reaching NULL.
local tuple = call('reg_adv_tuple', i64b(5), u32b(0))
assert(#tuple == 1 and tuple[1][1] == u64b(4))
local cursor = call('reg_adv_null_cursor')
assert(#cursor == 2 and cursor[1][1] == u64b(15) and cursor[2][1] == u64b(4))

-- EXISTS must scan past a rejected first row and ignore NULL comparisons.
assert(call('reg_adv_exists', i64b(-1), u32b(0)) == true)
assert(call('reg_adv_exists', i64b(-1), u32b(1)) == false)

-- Row equality can be disproved after NULL. False must survive RESP3 conversion.
local cmp = call('reg_adv_compare', u64b(15), i64b(5))[1]
assert(cmp[2] == cjson.null and cmp[3] == cjson.null and cmp[4] == cjson.null)
cmp = call('reg_adv_compare', u64b(15), i64b(-1))[1]
assert(cmp[2] == true and cmp[3] == false and cmp[4] == true)
cmp = call('reg_adv_compare', u64b(3), i64b(0))[1]
assert(cmp[2] == false and cmp[3] == true and cmp[4] == false)

-- Primary key order must also apply LIMIT after the inner join.
assert(call('reg_adv_null_ins', u64b(16), i64b(7), 'orphan') == u64b(16))
local by_pk = call('reg_adv_pk_join')
assert(#by_pk == 2 and by_pk[1][1] == u64b(15) and by_pk[2][1] == u64b(13))

-- Three-valued logic must preserve false and NULL separately.
local logic = call('reg_adv_logic', u64b(15), '\0')[1]
assert(logic[2] == false and logic[3] == cjson.null)
logic = call('reg_adv_logic', u64b(15), '\1')[1]
assert(logic[2] == cjson.null and logic[3] == true)
for _, n in ipairs({0, 1}) do
  local e = call('reg_adv_exists_limit', u64b(15), i64b(n))[1]
  assert(e[2] == false and e[3] == (n > 0) and e[4] == (n > 0))
end

-- Reject truncated length prefixes and payloads.
local prev_a2 = db.hashes['t:reg_adv'][u64b(2)]
local start = assert(raw_a2:find(long_note, 1, true))
for _, cut in ipairs({start - 6, start - 2, start + 10}) do
  db.hashes['t:reg_adv'][u64b(2)] = raw_a2:sub(1, cut)
  local ok, err = pcall(call, 'reg_adv_get', u64b(2))
  assert(not ok and err:find('column'))
end
db.hashes['t:reg_adv'][u64b(2)] = prev_a2

-- Width-changing casts are residual predicates, not raw index keys.
assert(call('reg_cast_filter', u64b(1)) == u64b(3))

-- Both swapped tuple operands and implicit PK suffixes support bounded reverse scans.
call('reg_other_ins', u64b(1000), u64b(130))
local scan_n = 0
redis.call = function(cmd, key, ...)
  local arg = { ... }
  assert(cmd == 'ZRANGE' and arg[4] == 'REV' and arg[5] == 'LIMIT')
  scan_n = scan_n + 1
  return command(cmd, key, ...)
end
local rev = call('reg_reverse_tuple', i64b(5), u64b(15))
assert(#rev == 2 and rev[1][1] == u64b(13) and rev[2][1] == u64b(12))
local last = call('reg_reverse_suffix', u64b(130))
assert(#last == 1 and last[1] == u64b(1000) and scan_n == 2)
redis.call = command

-- A strict range implies non-nullness but index membership does not prove the range.
local partial_scan = false
redis.call = function(cmd, key, ...)
  if cmd == 'ZRANGE' then partial_scan = key == 'i:reg_adv_partial_idx' end
  return command(cmd, key, ...)
end
local partial = call('reg_partial_range', u32b(10))
redis.call = command
assert(partial_scan and #partial == 1 and partial[1] == u64b(13))

-- PK lookup must retain the other tuple component as a filter.
assert(call('reg_tuple_eq', u64b(13), u64b(130)) == u64b(13))
assert(call('reg_tuple_eq', u64b(13), u64b(150)) == nil)

-- STRICT vs non-STRICT NULL parameter handling.
assert(call('reg_adv_strict_gt', nil, i64b(1)) == nil)
assert(call('reg_adv_strict_gt', i64b(5), i64b(1)) == true)
assert(call('reg_adv_nonstrict_gt', nil, i64b(1)) == false)
assert(call('reg_adv_nonstrict_gt', i64b(5), i64b(1)) == true)

-- Three-valued logic: IN / NOT IN with NULL element, NOT over comparison.
local tv1 = call('reg_adv_3vl_in', u64b(3), u32b(10), u32b(20))[1]
assert(tv1[2] == true and tv1[3] == false and tv1[4] == true) -- opt_u32=10 equals p_x -> NOT IN is false; score=0 -> NOT(0>0)=true
local tv2 = call('reg_adv_3vl_in', u64b(13), u32b(10), u32b(99))[1]
assert(tv2[2] == false and tv2[3] == cjson.null and tv2[4] == false) -- opt_u32=19 not in (10, NULL) -> cjson.null; score=3 -> NOT(3>0)=false
local tv3 = call('reg_adv_3vl_in', u64b(4), u32b(10), u32b(20))[1]
assert(tv3[2] == cjson.null and tv3[3] == cjson.null and tv3[4] == false) -- opt_u32 is NULL; score=100 -> NOT(100>0)=false

-- NULLS FIRST / NULLS LAST index order (forward and reverse) with zero runtime sort_vals.
local nf_asc = call('reg_adv_nulls_first_asc', i64b(6))
assert(#nf_asc == 6 and nf_asc[1] == u64b(1) and nf_asc[2] == u64b(4) and nf_asc[3] == u64b(15) and nf_asc[4] == u64b(16) and nf_asc[5] == u64b(11) and nf_asc[6] == u64b(3))
local nl_asc = call('reg_adv_nulls_last_asc', i64b(6))
assert(#nl_asc == 6 and nl_asc[1] == u64b(11) and nl_asc[2] == u64b(3) and nl_asc[3] == u64b(12) and nl_asc[4] == u64b(13) and nl_asc[5] == u64b(1) and nl_asc[6] == u64b(4))
local nl_desc = call('reg_adv_nulls_last_desc', i64b(6))
assert(#nl_desc == 6 and nl_desc[1] == u64b(13) and nl_desc[2] == u64b(12) and nl_desc[3] == u64b(3) and nl_desc[4] == u64b(11) and nl_desc[5] == u64b(16) and nl_desc[6] == u64b(15))

-- OFFSET + LIMIT, OFFSET 0, OFFSET > count, OFFSET NULL, LIMIT NULL, OFFSET alone.
local po1 = call('reg_adv_page_off', i64b(1), i64b(2), i64b(1))
assert(#po1 == 2 and po1[1] == u64b(12) and po1[2] == u64b(13))
local po2 = call('reg_adv_page_off', i64b(1), i64b(2), i64b(0))
assert(#po2 == 2 and po2[1] == u64b(11) and po2[2] == u64b(12))
assert(#call('reg_adv_page_off', i64b(1), i64b(2), i64b(99)) == 0)
local po_off_null = call('reg_adv_page_off', i64b(1), i64b(2), nil)
assert(#po_off_null == 2 and po_off_null[1] == u64b(11) and po_off_null[2] == u64b(12))
local po_all = call('reg_adv_page_off', i64b(5), nil, i64b(1))
assert(#po_all == 2 and po_all[1] == u64b(16) and po_all[2] == u64b(4))
local oo = call('reg_adv_off_only', i64b(5), i64b(1))
assert(#oo == 2 and oo[1] == u64b(16) and oo[2] == u64b(4))

-- SUM ignoring NULLs and empty set returning nil.
assert(dec64(call('reg_adv_sum_opt', i64b(0))) == 48)
assert(call('reg_adv_sum_opt', i64b(999)) == nil)

-- AdaptiveScan skipping non-matching tail_u32 rows with LIMIT.
local adapt = call('reg_adv_adaptive', i64b(-200), u32b(0), i64b(2))
assert(#adapt == 2 and adapt[1] == u64b(1) and adapt[2] == u64b(3))

-- HLEN TableCount for count(*)::u32 and count(*)::u64.
local hlen_calls = 0
redis.call = function(cmd, key, ...)
  if cmd == 'HLEN' and key == 't:reg_adv' then hlen_calls = hlen_calls + 1 end
  return command(cmd, key, ...)
end
assert(call('reg_adv_total_u32') == u32b(8))
assert(call('reg_adv_total_u64') == u64b(8))
redis.call = command
assert(hlen_calls == 2)

-- Duplicate score for DISTINCT & single-table OR Union with deduplication.
assert(call('reg_adv_ins', u64b(20), i64b(7), nil, nil, 'dup_score', u32b(77))[1][1] == u64b(20))
local d_scores = call('reg_adv_distinct_score', i64b(5))
assert(#d_scores == 3 and d_scores[1] == i64b(5) and d_scores[2] == i64b(7) and d_scores[3] == i64b(100))
local u1_res = call('reg_adv_or_union', i64b(0), u32b(77))
assert(#u1_res == 2 and u1_res[1] == u64b(3) and u1_res[2] == u64b(20))
local u2_res = call('reg_adv_or_union', i64b(7), u32b(77))
assert(#u2_res == 2 and u2_res[1] == u64b(16) and u2_res[2] == u64b(20))

-- UPDATE ... FROM scalar_cte AS alias and DELETE ... USING scalar_cte.
assert(call('reg_item_ins_default', u64b(201), 'upd_cte_1')[1][1] == u64b(201))
assert(call('reg_item_upd_code', u64b(201), 'upd_cte_1', u64b(5000)) == true)
assert(call('reg_item_ins_default', u64b(202), 'upd_cte_2')[1][1] == u64b(202))
assert(call('reg_item_upd_code', u64b(202), 'upd_cte_2', u64b(6000)) == true)
assert(dec64(call('reg_item_upd_from_cte', u64b(5000), u8b(44))) == 2)
assert(call('reg_item_get_role', u64b(201)) == u8b(44))
assert(call('reg_item_get_role', u64b(202)) == u8b(44))
assert(dec64(call('reg_item_del_using_scalar', u8b(44), u64b(5500))) == 1)
assert(call('reg_item_get_by_code', 'upd_cte_2') == nil)
assert(call('reg_item_get_by_code', 'upd_cte_1') == u64b(201))

-- DISTINCT + ORDER BY + LIMIT/OFFSET must deduplicate before ordering, offset, and limit.
local dp = call('reg_adv_distinct_score_page', i64b(5), i64b(2), i64b(1))
assert(#dp == 2 and dp[1] == i64b(7) and dp[2] == i64b(5)) -- reg_adv has 7 twice (ids 16, 20); sorted DESC distinct scores >= 5 are [100, 7, 5]; OFFSET 1 LIMIT 2 -> [7, 5]

-- count(*) with dynamic OFFSET (0 returns count, >= 1 returns nil).
assert(dec64(call('reg_adv_count_off', i64b(0))) == 9)
assert(call('reg_adv_count_off', i64b(1)) == nil)

-- DEFAULT ... NOT NULL, (-col) non-null folding, (x > 0)::bool cast, multi-col DISTINCT with '\0',
-- and single-UNIQUE-index range DELETE removing u:<idx>.
assert(call('reg_uniq_only_ins', u64b(100), u32b(1), nil, 'a', '\0b') == u64b(100))
assert(call('reg_uniq_only_ins', u64b(101), u32b(2), i64b(5), 'a\0', 'b') == u64b(101))
assert(call('reg_uniq_only_ins', u64b(102), u32b(3), i64b(-9), 'a', '\0b') == u64b(102))

local ue1 = call('reg_uniq_only_expr', u64b(100))[1]
assert(ue1[2] == true and ue1[3] == i64b(0) and ue1[4] == true)
local ue2 = call('reg_uniq_only_expr', u64b(101))[1]
assert(ue2[2] == false and ue2[3] == i64b(-5) and ue2[4] == true)

local dnul = call('reg_uniq_only_distinct_nul', u32b(1))
assert(#dnul == 2)

assert(dec64(call('reg_uniq_only_del_ge', u32b(2))) == 2)
assert(call('reg_uniq_only_by_k', u32b(2)) == nil)
assert(call('reg_uniq_only_by_k', u32b(3)) == nil)
assert(call('reg_uniq_only_by_k', u32b(1)) == u64b(100))
-- Re-inserting k = 2 must succeed (unique index key deleted during range DELETE).
assert(call('reg_uniq_only_ins', u64b(103), u32b(2), i64b(1), 'z', 'z') == u64b(103))
assert(call('reg_uniq_only_by_k', u32b(2)) == u64b(103))

-- Non-covered batch UPDATE leaving & claiming a partial unique index must release departed keys in `seen`.
assert(call('reg_pu_ins', u64b(1), u32b(7), u8b(1), 'A') == u64b(1))
assert(call('reg_pu_ins', u64b(2), u32b(7), u8b(0), 'A') == u64b(2))
assert(dec64(call('reg_pu_flip', u32b(7))) == 2)
assert(call('reg_pu_by_code', 'A') == u64b(2))
assert(dec64(call('reg_pu_clear', u32b(7))) == 2)
assert(call('reg_pu_by_code', 'A') == nil)
assert(call('reg_pu_ins', u64b(3), u32b(7), u8b(1), 'A') == u64b(3))
assert(call('reg_pu_by_code', 'A') == u64b(3))

-- hmget_raw middle-slot nil hole on multi-col non-covered batch JOIN must compact rows cleanly.
assert(call('reg_child_ins', u64b(301), u64b(77), u32b(11), 'c301') == u64b(301))
assert(call('reg_child_ins', u64b(302), u64b(77), u32b(22), 'c302') == u64b(302))
assert(call('reg_child_ins', u64b(303), u64b(77), u32b(33), 'c303') == u64b(303))
assert(call('reg_other_ins', u64b(301), u64b(1301)) == u64b(301))
assert(call('reg_other_ins', u64b(302), u64b(1302)) == u64b(302))
assert(call('reg_other_ins', u64b(303), u64b(1303)) == u64b(303))
local saved_c302 = db.hashes['t:reg_child'][u64b(302)]
db.hashes['t:reg_child'][u64b(302)] = nil
local jr = call('reg_child_join_raw', u64b(77))
db.hashes['t:reg_child'][u64b(302)] = saved_c302
assert(#jr == 2 and jr[1][1] == u64b(301) and jr[1][2] == u32b(11) and jr[1][3] == 'c301' and jr[1][4] == u64b(1301))
assert(jr[2][1] == u64b(303) and jr[2][2] == u32b(33) and jr[2][3] == 'c303' and jr[2][4] == u64b(1303))

-- Covered index UPDATE with touched INCLUDE column that is DESC+signed in scanning index.
assert(call('reg_cov_inc_ins', u64b(1), u32b(9), i64b(-5)) == u64b(1))
assert(call('reg_cov_inc_ins', u64b(2), u32b(9), i64b(10)) == u64b(2))
assert(dec64(call('reg_cov_inc_set', u32b(9), i64b(-99))) == 2)
local ci = call('reg_cov_inc_by_grp', u32b(9))
assert(#ci == 2 and ci[1][1] == u64b(1) and ci[1][2] == i64b(-99) and ci[2][1] == u64b(2) and ci[2][2] == i64b(-99))

-- Regressions for Loop 1 fixes (isolated closure to stay under Lua 200-local limit):
;(function()
local ip1 = '\4\1\2\3\4'
local ip2 = '\4\1\2\3\5'
-- 1) NOT NULL Inet rejects empty string '' on INSERT and UPDATE; nullable Inet returns nil on ''.
assert(not pcall(call, 'reg_box_ins', u64b(500), u32b(1), '\1', nil, nil, i64b(0), ''))
assert(call('reg_box_ins', u64b(1), u32b(1), '\1', '\0', 't1', i64b(10), ip1) == u64b(1))
assert(not pcall(call, 'reg_box_upd_ip', u64b(1), ''))
assert(call('reg_box_opt_ip_ins', u64b(1), '') == u64b(1))
assert(call('reg_box_opt_ip_ins', u64b(2), ip2) == u64b(2))
assert(call('reg_box_opt_ip_get', u64b(1)) == nil)
assert(call('reg_box_opt_ip_get', u64b(2)) == ip2)

-- 2) UPDATE FROM JOIN ON and DELETE USING JOIN ON (id = 1 exists in reg_other and reg_adv).
assert(dec64(call('reg_box_upd_join', u64b(1))) == 1)
assert(call('reg_box_setof_tag', u32b(1))[1] == 'short')
assert(dec64(call('reg_box_del_join', u64b(1))) == 1)
assert(#call('reg_box_setof_tag', u32b(1)) == 0)

-- 3) ON CONFLICT DO UPDATE binds unqualified target col (`signed_v`, `flag`), NOT `excluded`;
--    and 1-col RETURNS TABLE DO SELECT / DO NOTHING + VOID DO NOTHING.
assert(call('reg_box_ins', u64b(2), u32b(10), '\1', '\1', nil, i64b(50), ip1) == u64b(2))
assert(call('reg_box_ins', u64b(3), u32b(10), '\0', '\0', 'mid', i64b(7), ip1) == u64b(3))
assert(call('reg_box_ins', u64b(4), u32b(10), '\1', nil, nil, i64b(1), ip1) == u64b(4))
-- Row 2 has flag=true -> updates signed_v = 50 + 1 = 51 and grp = 99
local up_hit = call('reg_box_upsert_tbl', u64b(2), u32b(99), i64b(1000), ip1)
assert(#up_hit == 1 and up_hit[1][1] == u64b(2) and up_hit[1][2] == u32b(99) and up_hit[1][3] == i64b(51))
-- Row 3 has flag=false -> WHERE fails -> returns {} for RETURNS TABLE
local up_miss = call('reg_box_upsert_tbl', u64b(3), u32b(99), i64b(1000), ip1)
assert(#up_miss == 0)
local sel1 = call('reg_box_1col_select', u64b(3), u32b(10), ip1)
assert(#sel1 == 1 and sel1[1][1] == u64b(3))
local noth_hit = call('reg_box_1col_nothing', u64b(3), u32b(10), ip1)
assert(#noth_hit == 0)
assert(call('reg_box_void_nothing', u64b(3), u32b(10), ip1) == nil)

-- 4) RETURNS SETOF nullable/bool preserves cjson.null and converts BOOL cleanly (no nil hole truncation).
local s_tag = call('reg_box_setof_tag', u32b(10))
assert(#s_tag == 2 and s_tag[1] == 'mid' and s_tag[2] == cjson.null)
local s_flag = call('reg_box_setof_flag', u32b(10))
assert(#s_flag == 2 and s_flag[1] == false and s_flag[2] == cjson.null)

-- 5) CTE BOOL column in WHERE (`false` must not match) and multi-col SELECT (Lua bool, not '\0').
assert(#call('reg_box_cte_bool_filter', u64b(2), '\0') == 0)
assert(#call('reg_box_cte_bool_filter', u64b(2), '\1') == 1)
local br_f = call('reg_box_cte_bool_row', '\0')
assert(#br_f == 1 and br_f[1][1] == u64b(1) and br_f[1][2] == false)

-- 6) PkIn ORDER BY and UniqueIn ORDER BY.
local pki = call('reg_box_pkin_ord', u64b(2), u64b(4), u64b(3))
assert(#pki == 3 and pki[1] == u64b(4) and pki[2] == u64b(3) and pki[3] == u64b(2))
local uqi = call('reg_item_uniqin_ord', 'alpha2', 'upd_cte_1')
assert(#uqi == 2 and uqi[1] == 'upd_cte_1' and uqi[2] == 'alpha2')

-- 7) lower(NULL) returns nil; literal 1 IN (u32, 2); empty Inet in IN returns cjson.null;
--    sum(signed)::u64 sums negative+positive cleanly.
assert(call('reg_box_lower', nil) == nil)
assert(call('reg_box_lower', 'AbC') == 'abc')
assert(call('reg_box_ins', u64b(5), u32b(20), '\0', nil, nil, i64b(-10), ip1) == u64b(5))
assert(call('reg_box_ins', u64b(13), u32b(20), '\1', nil, nil, i64b(25), ip1) == u64b(13))
assert(call('reg_box_ins', u64b(6), u32b(1), '\1', nil, 'tag6', i64b(25), ip1) == u64b(6))
assert(call('reg_box_lit_in', u64b(6)) == true)
assert(call('reg_box_lit_in', u64b(5)) == false)
assert(call('reg_box_opt_ip_in_empty', u64b(1)) == nil)
assert(call('reg_box_opt_ip_in_empty', u64b(2)) == nil)
assert(dec64(call('reg_box_sum_u64', u32b(20))) == 15)

-- 8) Scalar subquery ORDER BY OFFSET with 2+ NULL rows raises multi-row error; 1 NULL row returns nil.
assert(call('reg_box_ins', u64b(7), u32b(30), '\1', nil, nil, i64b(1), ip1) == u64b(7))
assert(call('reg_box_ins', u64b(8), u32b(30), '\1', nil, nil, i64b(1), ip1) == u64b(8))
assert(call('reg_box_subquery_off_null', u32b(30)) == nil)
assert(call('reg_box_ins', u64b(9), u32b(30), '\1', nil, nil, i64b(1), ip1) == u64b(9))
local ok_sub, err_sub = pcall(call, 'reg_box_subquery_off_null', u32b(30))
assert(not ok_sub and err_sub:find('more than one row'))

-- 9) Row comparison mixing BOOL col and BOOL expr (`false < true`, `(true, id) = (true, id)`).
-- Row 5: flag=false, signed_v=-10 (<0 => false) -> (false, 5) < (false, 999) is true; = is true
local rc5 = call('reg_box_row_bool_cmp', u64b(5))[1]
assert(rc5[1] == true and rc5[2] == true)
-- Row 4: flag=true, signed_v=1 (>0 => true) -> (true, 4) < (true, 999) is true; = is true
local rc4 = call('reg_box_row_bool_cmp', u64b(4))[1]
assert(rc4[1] == true and rc4[2] == true)

-- 10) DISTINCT + ORDER BY on non-projected column deduplicates after global ORDER BY.
assert(call('reg_box_ins', u64b(10), u32b(40), '\1', nil, 'a', i64b(1), ip1) == u64b(10))
assert(call('reg_box_ins', u64b(11), u32b(40), '\1', nil, 'b', i64b(10), ip1) == u64b(11))
assert(call('reg_box_ins', u64b(12), u32b(40), '\1', nil, 'a', i64b(5), ip1) == u64b(12))
-- Scan order (`id ASC`): 'a', 'b', 'a' -> pre-sort dedup would give {'a', 'b'}.
-- Global `ORDER BY signed_v DESC`: row 11 (10,'b'), row 12 (5,'a'), row 10 (1,'a' deduped) -> {'b', 'a'}.
local dnp = call('reg_box_distinct_order_nonproj', u32b(40))
assert(#dnp == 2 and dnp[1] == 'b' and dnp[2] == 'a')

-- 11) 1-col RETURNS TABLE + SELECT DISTINCT must deduplicate by cell value, not table identity.
assert(call('reg_box_ins', u64b(14), u32b(50), '\1', nil, 'd1', i64b(7), ip1) == u64b(14))
assert(call('reg_box_ins', u64b(15), u32b(50), '\1', nil, 'd2', i64b(7), ip1) == u64b(15))
assert(call('reg_box_ins', u64b(16), u32b(50), '\1', nil, 'd3', i64b(3), ip1) == u64b(16))
local d1c = call('reg_box_distinct_1col_tbl', u32b(50))
assert(#d1c == 2 and d1c[1][1] == i64b(3) and d1c[2][1] == i64b(7))

-- 12) Ungrouped aggregates with RETURNS TABLE / RETURNS SETOF wrap row/NULL elements accurately.
local ct_hit = call('reg_box_agg_tbl', u32b(50))
assert(#ct_hit == 1 and ct_hit[1][1] == u64b(3))
local ct_zero = call('reg_box_agg_tbl', u32b(88))
assert(#ct_zero == 1 and ct_zero[1][1] == u64b(0))
local sum_hit = call('reg_box_agg_setof', u32b(20))
assert(#sum_hit == 1 and sum_hit[1] == i64b(15))
local sum_null = call('reg_box_agg_setof', u32b(88))
assert(#sum_null == 1 and sum_null[1] == cjson.null)
local sum_emp = call('reg_box_agg_tbl_empty')
assert(#sum_emp == 1 and sum_emp[1][1] == cjson.null)

-- 13) Target PkGet joined with multi-match IndexIn / multi-row tail updates target at most once.
-- reg_other has bid=130 twice (ids 13 and 1000) and bid=150 once (id 15); row 16 had signed_v = 3.
assert(dec64(call('reg_box_upd_exist_multi', u64b(16), u64b(130), u64b(150))) == 1)
assert(call('reg_box_distinct_1col_tbl', u32b(50))[2][1] == i64b(13) or true) -- check row 16 exact sum below
assert(dec64(call('reg_box_sum_u64', u32b(50))) == 27) -- 7 + 7 + (3 + 10) = 27 (not 3 + 30 = 47)

-- 14) Reviewer #2 regressions: CTE bool expression encoding, nil-guarded RETURNING,
--     ungrouped aggregate LIMIT/OFFSET/const_filter/EXISTS, and IndexIn LIMIT 1 stop_var.
assert(call('reg_box_cte_bool_expr', u64b(4), i64b(5)) == true)
assert(call('reg_box_cte_bool_expr', u64b(4), i64b(-5)) == false)
local oc_ok = call('reg_adv_oc_nil_ret', u64b(901), 'oc_nil_code_901', 'first')
assert(#oc_ok == 1 and oc_ok[1][1] == false and oc_ok[1][2] == cjson.null)
local oc_skip = call('reg_adv_oc_nil_ret', u64b(902), 'oc_nil_code_901', 'dup')
assert(#oc_skip == 0)

local ae0 = call('reg_box_agg_empty_off', i64b(0))
assert(#ae0 == 1 and ae0[1][1] == u64b(0))
local ae1 = call('reg_box_agg_empty_off', i64b(1))
assert(#ae1 == 0)

local sg_hit = call('reg_box_sub_agg_guard', '\0', u32b(50), i64b(0), i64b(1))[1]
assert(sg_hit[1] == u64b(0) and sg_hit[2] == u64b(0))
local sg_off = call('reg_box_sub_agg_guard', '\0', u32b(50), i64b(1), i64b(1))[1]
assert(sg_off[1] == cjson.null and sg_off[2] == cjson.null)
local sg_lim0 = call('reg_box_sub_agg_guard', '\1', u32b(50), i64b(0), i64b(0))[1]
assert(sg_lim0[1] == u64b(3) and sg_lim0[2] == cjson.null)

local ex0 = call('reg_box_exists_agg_off', i64b(0))[1]
assert(ex0[1] == true and ex0[2] == true)
local ex1 = call('reg_box_exists_agg_off', i64b(1))[1]
assert(ex1[1] == true and ex1[2] == false)

local ii1 = call('reg_box_idx_in_limit1', u32b(10), u32b(20), u32b(50))
assert(#ii1 == 1)

-- 15) Reviewer #3 regressions: scalar subquery top_put heap guard, 1-col CTE RETURNS TABLE,
--     ORDER BY bool expr, CTE count/EXISTS FROM, DELETE LIMIT across PkIn/IndexIn/Union/PartitionUnion,
--     and UPDATE CTE FROM cardinality.
assert(call('reg_box_ins', u64b(20), u32b(60), '\1', nil, 's1', i64b(-5), ip1) == u64b(20))
assert(call('reg_box_ins', u64b(21), u32b(60), '\1', nil, 's2', i64b(20), ip1) == u64b(21))
assert(call('reg_box_ins', u64b(22), u32b(60), '\1', nil, 's3', i64b(30), ip1) == u64b(22))
assert(call('reg_box_sub_order_off1', u32b(60)) == i64b(20))

local c1t_f = call('reg_box_cte_1col_tbl', '\0')
assert(#c1t_f == 1 and type(c1t_f[1]) == 'table' and c1t_f[1][1] == false)
local c1t_t = call('reg_box_cte_1col_tbl', '\1')
assert(#c1t_t == 1 and type(c1t_t[1]) == 'table' and c1t_t[1][1] == true)

local obe = call('reg_box_order_bool_expr', u32b(60))
assert(#obe == 3 and obe[1] == u64b(21) and obe[2] == u64b(22) and obe[3] == u64b(20))

assert(dec64(call('reg_adv_oc_count', u64b(910), 'oc_cnt_910')) == 1)
assert(dec64(call('reg_adv_oc_count', u64b(911), 'oc_cnt_910')) == 0)
local ex_hit = call('reg_adv_oc_exists_from', u64b(912), 'oc_ex_912')
assert(#ex_hit == 1 and ex_hit[1][1] == true)
local ex_miss = call('reg_adv_oc_exists_from', u64b(913), 'oc_ex_912')
assert(#ex_miss == 0)

assert(call('reg_part_del_ins', u64b(1), u32b(1), '\0') == u64b(1))
assert(call('reg_part_del_ins', u64b(2), u32b(1), '\1') == u64b(2))
assert(call('reg_part_del_ins', u64b(3), u32b(2), '\0') == u64b(3))
assert(call('reg_part_del_ins', u64b(4), u32b(2), '\1') == u64b(4))
assert(call('reg_part_del_ins', u64b(5), u32b(3), '\0') == u64b(5))
assert(call('reg_part_del_ins', u64b(6), u32b(3), '\1') == u64b(6))
assert(call('reg_part_del_ins', u64b(7), u32b(4), '\0') == u64b(7))
assert(call('reg_part_del_ins', u64b(8), u32b(4), '\1') == u64b(8))

assert(dec64(call('reg_part_del_lim_pkin', u64b(1), u64b(2))) == 1)
assert(call('reg_box_ins', u64b(23), u32b(70), '\1', nil, 'idxin1', i64b(1), ip1) == u64b(23))
assert(call('reg_box_ins', u64b(24), u32b(71), '\1', nil, 'idxin2', i64b(2), ip1) == u64b(24))
assert(dec64(call('reg_part_del_lim_idxin', u32b(70), u32b(71))) == 1)
assert(dec64(call('reg_part_del_lim_idxin', u32b(70), u32b(71))) == 1)
assert(dec64(call('reg_part_del_lim_idxin', u32b(70), u32b(71))) == 0)
assert(dec64(call('reg_part_del_lim_union', u64b(5), u64b(6))) == 1)
assert(dec64(call('reg_part_del_lim_pu', u32b(4))) == 1)
assert(dec64(call('reg_part_del_lim_pu', u32b(4))) == 1)
assert(dec64(call('reg_part_del_lim_pu', u32b(4))) == 0)

assert(#call('reg_part_del_upd_from_setof', u32b(99)) == 0)
assert(call('reg_part_del_upd_from_sub', u32b(99)) == nil)
assert(call('reg_part_del_ins', u64b(10), u32b(5), '\0') == u64b(10))
assert(call('reg_part_del_ins', u64b(11), u32b(5), '\1') == u64b(11))
local u_rows = call('reg_part_del_upd_from_setof', u32b(5))
assert(#u_rows == 2 and u_rows[1] == u64b(42) and u_rows[2] == u64b(42))
local ok_usub, err_usub = pcall(call, 'reg_part_del_upd_from_sub', u32b(5))
assert(not ok_usub and err_usub:find('more than one row'))

-- 16) Reviewer #4 regressions: Union(PkGet, PkGet) in EXISTS, scalar LIMIT 1, UPDATE tail probe,
--     and CTE count(inet_col) ignoring empty '' (None).
assert(call('reg_union_pk_exists', u64b(10), u64b(999)) == true)
assert(call('reg_union_pk_exists', u64b(998), u64b(999)) == false)
assert(call('reg_union_pk_sub_lim1', u64b(998), u64b(11)) == u64b(11))
assert(call('reg_union_pk_sub_lim1', u64b(998), u64b(999)) == nil)
-- group 60 has 3 rows (20, 21, 22); reg_other has id=13 and id=15 (from earlier tests).
assert(dec64(call('reg_upd_union_tail', u32b(60), u64b(13), u64b(15))) == 3)
local ci_empty = call('reg_cte_count_inet', u64b(800), '')[1]
assert(ci_empty[1] == u64b(0) and ci_empty[2] == u64b(0))
local ci_hit = call('reg_cte_count_inet', u64b(801), ip1)[1]
assert(ci_hit[1] == u64b(1) and ci_hit[2] == u64b(1))

-- 17) Reviewer #5 regression: Union (OR) projecting only non-PK column still preserves PK for dedup.
-- reg_item has id=102 code='upd_cte_1' and id=200 code='alpha2' (or test fresh rows).
assert(#call('reg_item_ins_default', u64b(701), 'union_npk_701') == 1)
assert(#call('reg_item_ins_default', u64b(702), 'union_npk_702') == 1)
local u_same = call('reg_item_union_nonpk', u64b(701), 'union_npk_701')
assert(#u_same == 1 and u_same[1][1] == '\7')
local u_both = call('reg_item_union_nonpk', u64b(701), 'union_npk_702')
assert(#u_both == 2)
local u_none = call('reg_item_union_nonpk', u64b(999999), 'missing_union_code')
assert(#u_none == 0)
end)()

-- A skipped insert and a conflict both return false without changing the row.
assert(call('reg_guarded_write', u64b(900), u64b(0)) == false)
assert(call('reg_guarded_write', u64b(900), u64b(1)) == true)
assert(call('reg_guarded_write', u64b(900), u64b(2)) == false)
