local group = '\0\0\0\1'
local zero, hi = string.rep('\0', 16), string.rep('\255', 16)
local low = '\128' .. zero:sub(2)
local one = zero:sub(2) .. '\1'
assert(call('wide_low') == low)
assert(call('widen', hi:sub(1, 8)) == hi)
assert(not pcall(call, 'narrow', low))
assert(not pcall(call, 'calc_u128_add', hi, one))
assert(not pcall(call, 'calc_i128_sub', low, one))
assert(call('calc_i128_add', hi, one) == zero)
assert(call('wide_flag', u64b(1), u64b(0)) == true)
assert(call('wide_flag', u64b(0), u64b(1)) == false)

-- Use duplicates and exactly one row beyond a full scan page (CHUNK = 1000).
for i = 1, 1001 do
  local v = string.rep('\0', 8) .. u64b(i)
  assert(call('wide_add', u64b(i), group, i % 2 == 0 and low or zero, v, 'k' .. i) == u64b(i))
end
local original, reads = redis.call, 0
redis.call = function(cmd, ...)
  reads = reads + 1
  assert(cmd == 'ZRANGE')
  return original(cmd, ...)
end
local top = call('wide_top', group, u64b(3))
assert(reads == 2 and #top == 3 and top[1][1] == u64b(1001) and top[3][1] == u64b(999))
assert(call('wide_has', group) and not call('wide_has', '\0\0\0\2'))
assert(call('wide_has_count', '\0\0\0\2') and reads == 4)
redis.call = original
assert(call('wide_has_code', 'k1') and not call('wide_has_code', 'missing'))
assert(call('wide_match', u64b(1), group) == u64b(1))
assert(call('wide_one', group, u64b(0)) == nil)
assert(call('wide_one', group, u64b(1)) == u64b(1001))
assert(not pcall(call, 'wide_one', group, u64b(2)))
assert(call('wide_min', group) == low and call('wide_max', group, zero) == low)
assert(call('wide_count', group, zero) == u64b(501))

-- A conflict between candidates must leave the hash and both indexes intact.
local err = call('wide_conflict', group, 'duplicate')
assert(err.err and err.err:find('unique violation'))
assert(db.hashes['u:wide_code']['k2'] == u64b(2) and not db.hashes['u:wide_code'].duplicate)
local page = call('wide_page', group, zero, u64b(1001), u64b(1))
assert(page[1][1] == u64b(999) and page[1][3]:sub(9) == u64b(999))
assert(call('wide_retag', group, hi) == u64b(1001))
page = call('wide_page', group, zero, u64b(1001), u64b(1))
assert(page[1][1] == u64b(999) and page[1][3] == hi)
assert(call('wide_drop', group) == u64b(1001))
assert(not next(db.zsets['i:wide_by_score']) and not next(db.hashes['u:wide_code']))

-- The last candidate overflows after a qualifying row. Neither row may be deleted.
local high = '\127' .. hi:sub(2)
assert(call('wide_add', u64b(1), group, zero, one, 'first') == u64b(1))
assert(call('wide_add', u64b(2), group, high, one, 'last') == u64b(2))
assert(not pcall(call, 'wide_drop_checked', group, one))
assert(call('wide_has_code', 'first') and call('wide_has_code', 'last'))
assert(call('wide_drop_checked', group, hi) == u64b(0))
assert(call('wide_drop', group) == u64b(2))
assert(call('wide_add', u64b(3), group, zero, one, 'match') == u64b(3))
assert(call('wide_drop_checked', group, one) == u64b(1))
assert(not call('wide_has_code', 'match') and not call('wide_has', group))
