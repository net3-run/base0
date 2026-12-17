-- @rt ZERO1
local ZERO1 = '\0'

-- @rt ZERO4
local ZERO4 = '\0\0\0\0'

-- @rt ZERO8
local ZERO8 = '\0\0\0\0\0\0\0\0'

-- @rt ZERO16
local ZERO16 = '\0\0\0\0\0\0\0\0\0\0\0\0\0\0\0\0'

-- @rt ONE8
local ONE8 = '\0\0\0\0\0\0\0\1'

-- @rt U32_MAX
local U32_MAX = 4294967295

-- @rt CHUNK
local CHUNK = 1000

-- @rt sbyte
local sbyte = ('').byte

-- @rt schar
local schar = ('').char

-- @rt ssub
local ssub = ('').sub

-- @rt sfind
local sfind = ('').find

-- @rt sgsub
local sgsub = ('').gsub

-- @rt slower
local slower = ('').lower

-- @rt srep
local srep = ('').rep

-- @rt NULL
local NULL

-- @rt INV_MAP schar
local INV_MAP

-- @rt floor
local floor

-- @rt pack_init
local spack, sunpack

-- @rt tconcat
local tconcat

-- @rt tunpack
local tunpack

-- @rt reg_ro
local function reg_ro(name, fn)
  redis.register_function{
    function_name = name,
    callback = function(keys, args)
      redis.setresp(3)
-- @rtinit       if not _rt then _rt_init() end
      return fn(keys, args)
    end,
    flags = { 'no-writes' },
  }
end

-- @rt reg_rw
local function reg_rw(name, fn)
  redis.register_function(name, function(keys, args)
    redis.setresp(3)
-- @rtinit     if not _rt then _rt_init() end
    return fn(keys, args)
  end)
end

-- @rt HGET
local function HGET(k, f) return redis.call('HGET', k, f) end

-- @rt HEXISTS
local function HEXISTS(k, f) return redis.call('HEXISTS', k, f) end

-- @rt HSET
local function HSET(k, f, v) return redis.call('HSET', k, f, v) end

-- @rt HDEL
local function HDEL(k, f) return redis.call('HDEL', k, f) end

-- @rt HLEN
local function HLEN(k) return redis.call('HLEN', k) end

-- @rt ZADD
local function ZADD(k, m) return redis.call('ZADD', k, 0, m) end

-- @rt ZREM
local function ZREM(k, m) return redis.call('ZREM', k, m) end

-- @rt ZRANGE
local function ZRANGE(...) return redis.call('ZRANGE', ...) end

-- @rt HSET_M tunpack CHUNK
local function HSET_M(k, kv_li)
  local n = #kv_li
  for i = 1, n, CHUNK do
    local j = i + CHUNK - 1
    if j > n then j = n end
    redis.call('HSET', k, tunpack(kv_li, i, j))
  end
end

-- @rt HDEL_M tunpack CHUNK
local function HDEL_M(k, f_li)
  local n = #f_li
  local deleted = 0
  for i = 1, n, CHUNK do
    local j = i + CHUNK - 1
    if j > n then j = n end
    deleted = deleted + redis.call('HDEL', k, tunpack(f_li, i, j))
  end
  return deleted
end

-- @rt ZADD_M tunpack CHUNK
local function ZADD_M(k, zm_li)
  local n = #zm_li
  for i = 1, n, CHUNK do
    local j = i + CHUNK - 1
    if j > n then j = n end
    redis.call('ZADD', k, tunpack(zm_li, i, j))
  end
end

-- @rt ZREM_M tunpack CHUNK
local function ZREM_M(k, m_li)
  local n = #m_li
  for i = 1, n, CHUNK do
    local j = i + CHUNK - 1
    if j > n then j = n end
    redis.call('ZREM', k, tunpack(m_li, i, j))
  end
end

-- @rt claim_unique
local function claim_unique(seen, key, old, field)
  local s = seen[key]
  if not s then s = {} seen[key] = s end
  if old then s[old] = false end
  if not field then return true end
  if s[field] or (s[field] == nil and redis.call('HEXISTS', key, field) == 1) then return false end
  s[field] = true
  return true
end

-- @rt be4 pack_init floor
local function be4(n) return spack('>I4', floor(n)) end

-- @rt be4_dec pack_init
local function be4_dec(s, off)
  local v = sunpack('>I4', s, off)
  return v
end

-- @rt be8 pack_init floor
local function be8(n) return spack('>I8', floor(n)) end

-- @rt be8_i64_dec pack_init U32_MAX
local function be8_i64_dec(s, max_v)
  if s == nil then return max_v or U32_MAX end
  local hi, lo = sunpack('>I4I4', s)
  if hi >= 2147483648 then error('LIMIT must not be negative') end
  if hi > 0 or (max_v and lo > max_v) then error('LIMIT exceeds max_limit') end
  return lo
end

-- @rt be8_offset_dec pack_init
local function be8_offset_dec(s)
  if s == nil then return 0 end
  local hi, lo = sunpack('>I4I4', s)
  if hi >= 2147483648 then error('OFFSET must not be negative') end
  if hi > 232 then return 1000000000000 end
  return hi * 4294967296 + lo
end

-- @rt be8_inc pack_init U32_MAX
local function be8_inc(s)
  if not s then return nil end
  local hi, lo = sunpack('>I4I4', s)
  if lo < U32_MAX then return spack('>I4I4', hi, lo + 1) end
  if hi < U32_MAX then return spack('>I4I4', hi + 1, 0) end
  error('integer out of range')
end

-- @rt int_calc pack_init sbyte schar floor
local function int_calc(a, b, sign, signed)
  if not a or not b then return nil end
  if #a ~= #b then error('integer width mismatch') end
  local len = #a
  if len == 1 then
    local v = sbyte(a) + sign * sbyte(b)
    if v < 0 or v > 255 then error('integer out of range') end
    return schar(v)
  end
  if len == 8 then
    local a1, a2 = sunpack('>I4I4', a)
    local b1, b2 = sunpack('>I4I4', b)
    local v2 = a2 + sign * b2
    local r2 = v2 % 4294967296
    local v1 = a1 + sign * b1 + floor(v2 / 4294967296)
    local r1 = v1 % 4294967296
    local carry = floor(v1 / 4294967296)
    if signed then
      local neg = a1 >= 2147483648
      if (neg == (b1 >= 2147483648)) == (sign == 1) and neg ~= (r1 >= 2147483648) then
        error('integer out of range')
      end
    elseif carry ~= 0 then
      error('integer out of range')
    end
    return spack('>I4I4', r1, r2)
  end
  if len == 16 then
    local a1, a2, a3, a4 = sunpack('>I4I4I4I4', a)
    local b1, b2, b3, b4 = sunpack('>I4I4I4I4', b)
    local v4 = a4 + sign * b4
    local r4 = v4 % 4294967296
    local v3 = a3 + sign * b3 + floor(v4 / 4294967296)
    local r3 = v3 % 4294967296
    local v2 = a2 + sign * b2 + floor(v3 / 4294967296)
    local r2 = v2 % 4294967296
    local v1 = a1 + sign * b1 + floor(v2 / 4294967296)
    local r1 = v1 % 4294967296
    local carry = floor(v1 / 4294967296)
    if signed then
      local neg = a1 >= 2147483648
      if (neg == (b1 >= 2147483648)) == (sign == 1) and neg ~= (r1 >= 2147483648) then
        error('integer out of range')
      end
    elseif carry ~= 0 then
      error('integer out of range')
    end
    return spack('>I4I4I4I4', r1, r2, r3, r4)
  end
  local result, carry = '', 0
  for pos = len - 3, 1, -4 do
    local v = sunpack('>I4', a, pos) + sign * sunpack('>I4', b, pos) + carry
    result = spack('>I4', v % 4294967296) .. result
    carry = floor(v / 4294967296)
  end
  if signed then
    local neg = sbyte(a) >= 128
    if (neg == (sbyte(b) >= 128)) == (sign == 1) and neg ~= (sbyte(result) >= 128) then
      error('integer out of range')
    end
  elseif carry ~= 0 then
    error('integer out of range')
  end
  return result
end

-- @rt int_cast sbyte ssub srep
local function int_cast(raw, width, from_signed, to_signed)
  if not raw then return nil end
  local neg = from_signed and sbyte(raw) >= 128
  if neg and not to_signed then error('integer out of range') end
  local fill = neg and 255 or 0
  local drop = #raw - width
  for i = 1, drop do
    if sbyte(raw, i) ~= fill then error('integer out of range') end
  end
  if drop < 0 then return srep(neg and '\255' or '\0', -drop) .. raw end
  if to_signed and (sbyte(raw, drop + 1) >= 128) ~= neg then error('integer out of range') end
  return ssub(raw, drop + 1)
end

-- @rt required
local function required(v)
  if v == nil then error('not-null violation') end
  return v
end

-- @rt required_inet
local function required_inet(v)
  if v == nil or v == '' then error('not-null violation') end
  return v
end

-- @rt sql_concat
local function sql_concat(a, b)
  if a and b then return a .. b end
  return nil
end

-- @rt signed_ord sbyte schar ssub
local function signed_ord(s)
  local b = sbyte(s, 1)
  return schar(b >= 128 and b - 128 or b + 128) .. ssub(s, 2)
end

-- @rt sord8_at sbyte schar
local function sord8_at(s, a, b)
  local x1, x2, x3, x4, x5, x6, x7, x8 = sbyte(s, a, b)
  return schar(x1 >= 128 and x1 - 128 or x1 + 128, x2, x3, x4, x5, x6, x7, x8)
end

-- @rt sord16_at sbyte schar
local function sord16_at(s, a, b)
  local x1, x2, x3, x4, x5, x6, x7, x8, x9, x10, x11, x12, x13, x14, x15, x16 = sbyte(s, a, b)
  return schar(x1 >= 128 and x1 - 128 or x1 + 128, x2, x3, x4, x5, x6, x7, x8, x9, x10, x11, x12, x13, x14, x15, x16)
end

-- @rt inv1 sbyte schar
local function inv1(s) return schar(255 - sbyte(s, 1)) end

-- @rt inv1_at sbyte schar
local function inv1_at(s, a) return schar(255 - sbyte(s, a)) end

-- @rt inv4 sbyte schar
local function inv4(s)
  local x1, x2, x3, x4 = sbyte(s, 1, 4)
  return schar(255 - x1, 255 - x2, 255 - x3, 255 - x4)
end

-- @rt inv4_at sbyte schar
local function inv4_at(s, a, b)
  local x1, x2, x3, x4 = sbyte(s, a, b)
  return schar(255 - x1, 255 - x2, 255 - x3, 255 - x4)
end

-- @rt inv8 sbyte schar
local function inv8(s)
  local x1, x2, x3, x4, x5, x6, x7, x8 = sbyte(s, 1, 8)
  return schar(255 - x1, 255 - x2, 255 - x3, 255 - x4, 255 - x5, 255 - x6, 255 - x7, 255 - x8)
end

-- @rt inv8_at sbyte schar
local function inv8_at(s, a, b)
  local x1, x2, x3, x4, x5, x6, x7, x8 = sbyte(s, a, b)
  return schar(255 - x1, 255 - x2, 255 - x3, 255 - x4, 255 - x5, 255 - x6, 255 - x7, 255 - x8)
end

-- @rt sinv8_at sbyte schar
local function sinv8_at(s, a, b)
  local x1, x2, x3, x4, x5, x6, x7, x8 = sbyte(s, a, b)
  return schar(x1 >= 128 and 383 - x1 or 127 - x1, 255 - x2, 255 - x3, 255 - x4, 255 - x5, 255 - x6, 255 - x7, 255 - x8)
end

-- @rt inv16 pack_init U32_MAX
local function inv16(s)
  local a, b, c, d = sunpack('>I4I4I4I4', s)
  return spack('>I4I4I4I4', U32_MAX - a, U32_MAX - b, U32_MAX - c, U32_MAX - d)
end

-- @rt inv16_at sbyte schar
local function inv16_at(s, a, b)
  local x1, x2, x3, x4, x5, x6, x7, x8, x9, x10, x11, x12, x13, x14, x15, x16 = sbyte(s, a, b)
  return schar(
    255 - x1, 255 - x2, 255 - x3, 255 - x4, 255 - x5, 255 - x6, 255 - x7, 255 - x8,
    255 - x9, 255 - x10, 255 - x11, 255 - x12, 255 - x13, 255 - x14, 255 - x15, 255 - x16
  )
end

-- @rt sinv16_at sbyte schar
local function sinv16_at(s, a, b)
  local x1, x2, x3, x4, x5, x6, x7, x8, x9, x10, x11, x12, x13, x14, x15, x16 = sbyte(s, a, b)
  return schar(
    x1 >= 128 and 383 - x1 or 127 - x1,
    255 - x2, 255 - x3, 255 - x4, 255 - x5, 255 - x6, 255 - x7, 255 - x8,
    255 - x9, 255 - x10, 255 - x11, 255 - x12, 255 - x13, 255 - x14, 255 - x15, 255 - x16
  )
end

-- @rt inv sgsub INV_MAP
local function inv(s) return (sgsub(s, '.', INV_MAP)) end

-- @rt lex_esc sfind sgsub
local function lex_esc(s)
  if not sfind(s, '\0', 1, true) then return s .. '\0\0' end
  return sgsub(s, '%z', '\0\1') .. '\0\0'
end

-- @rt lex_next sbyte schar ssub
local function lex_next(s)
  local n = #s
  if n == 0 then return nil end
  local last = sbyte(s, n)
  if last < 255 then return ssub(s, 1, n - 1) .. schar(last + 1) end
  for i = n - 1, 1, -1 do
    local c = sbyte(s, i)
    if c < 255 then return ssub(s, 1, i - 1) .. schar(c + 1) end
  end
  return nil
end

-- @rt now_be8 be8
local function now_be8() return be8(tonumber(redis.call('TIME')[1])) end

-- @rt int_cmp sbyte
-- Lua string order depends on LC_COLLATE. Compare packed values bytewise.
local function int_cmp(a, b)
  local n = #a < #b and #a or #b
  for i = 1, n do
    local x, y = sbyte(a, i), sbyte(b, i)
    if x ~= y then return x - y end
  end
  return #a - #b
end

-- @rt be8_max int_cmp
local function be8_max(a, b)
  if not a or not b then return a or b end
  if int_cmp(a, b) >= 0 then return a end
  return b
end

-- @rt signed_max signed_ord int_cmp
local function signed_max(a, b)
  if not a or not b then return a or b end
  if int_cmp(signed_ord(a), signed_ord(b)) >= 0 then return a end
  return b
end

-- @rt var_enc schar be4
local function var_enc(v)
  local n = #v
  if n < 255 then return schar(n) .. v end
  return '\255' .. be4(n) .. v
end

-- @rt var_dec sbyte ssub be4_dec
local function var_dec(raw, pos)
  local n = sbyte(raw, pos)
  if not n then error('missing column length') end
  pos = pos + 1
  if n == 255 then
    if pos + 3 > #raw then error('truncated column length') end
    n = be4_dec(raw, pos)
    pos = pos + 4
  end
  local stop = pos + n
  if stop > #raw + 1 then error('truncated variable column') end
  return ssub(raw, pos, stop - 1), stop
end

-- @rt opt_raw_enc ZERO1
local function opt_raw_enc(v)
  if v == nil then return ZERO1 end
  return '\1' .. v
end

-- @rt opt_present sbyte
local function opt_present(raw, pos)
  local tag = sbyte(raw, pos)
  if tag == 1 then return true end
  if tag == 0 then return false end
  error('invalid nullable column tag')
end

-- @rt opt_fix_dec opt_present ssub
local function opt_fix_dec(raw, pos, w)
  if not opt_present(raw, pos) then return nil, pos + 1 end
  if pos + w > #raw then error('truncated fixed column') end
  return ssub(raw, pos + 1, pos + w), pos + 1 + w
end

-- @rt opt_tail_dec opt_present ssub
local function opt_tail_dec(raw, pos)
  if not opt_present(raw, pos) then return nil end
  return ssub(raw, pos + 1)
end

-- @rt opt_enc ZERO1 var_enc
local function opt_enc(v)
  if v == nil then return ZERO1 end
  return '\1' .. var_enc(v)
end

-- @rt opt_dec opt_present var_dec
local function opt_dec(raw, pos)
  if not opt_present(raw, pos) then return nil, pos + 1 end
  return var_dec(raw, pos + 1)
end

-- @rt inet_enc ZERO1
local function inet_enc(v)
  if v == nil or v == '' then return ZERO1 end
  return v
end

-- @rt inet_dec sbyte ssub
local function inet_dec(raw, pos)
  local tag = sbyte(raw, pos)
  if tag == 0 then return nil, pos + 1 end
  if (tag ~= 4 and tag ~= 16) or pos + tag > #raw then error('invalid inet column') end
  return ssub(raw, pos, pos + tag), pos + tag + 1
end

-- @rt bool_enc ZERO1
local function bool_enc(v)
  if v == nil then return nil end
  return v and '\001' or ZERO1
end

-- @rt sql_bool
local function sql_bool(v)
  if v == nil then return nil end
  return v == true or v == '\1'
end

-- @rt sql_not
local function sql_not(v)
  if v == nil then return nil end
  return not v
end

-- @rt sql_and
local function sql_and(a, b)
  if a == false or b == false then return false end
  return a and b
end

-- @rt sql_or
local function sql_or(a, b)
  if a or b then return true end
  if a == nil then return nil end
  return b
end

-- @rt bool_out NULL
local function bool_out(v)
  if v == nil then return NULL end
  return v
end

-- @rt inet_out NULL
local function inet_out(v)
  if v == nil or v == '' then return NULL end
  return v
end

-- @rt inet_nil
local function inet_nil(v)
  if v == nil or v == '' then return nil end
  return v
end

-- @rt lex_le lex_next
local function lex_le(b)
  local nxt = lex_next(b)
  return nxt and ('(' .. nxt) or '+'
end

-- @rt lex_gt lex_next
local function lex_gt(b)
  local nxt = lex_next(b)
  return nxt and ('[' .. nxt) or '+'
end

-- @rt zbound lex_next
local function zbound(pfx, zmin, zmax)
  if not zmin then zmin = (pfx == '') and '-' or ('[' .. pfx) end
  if not zmax then
    local nxt = (pfx ~= '') and lex_next(pfx) or nil
    zmax = nxt and ('(' .. nxt) or '+'
  end
  return zmin, zmax
end

-- @rt zcount zbound
local function zcount(key, pfx, zmin, zmax)
  if pfx == nil then return 0 end
  local bmin, bmax = zbound(pfx, zmin, zmax)
  return redis.call('ZLEXCOUNT', key, bmin, bmax)
end

-- @rt ztrim int_cmp sbyte ssub
local function ztrim(li, b, rev)
  local n = #li
  if n == 0 then return li end
  if rev then
    if b == '-' then return li end
    if b == '+' then return {} end
    local inc = sbyte(b, 1) == 91
    local bv = ssub(b, 2)
    local c = int_cmp(li[n], bv)
    if inc and c >= 0 or not inc and c > 0 then return li end
    c = int_cmp(li[1], bv)
    if inc and c < 0 or not inc and c <= 0 then return {} end
    local lo, hi = 1, n
    while lo < hi do
      local d = hi - lo
      local mid = lo + (d - d % 2) / 2
      local cm = int_cmp(li[mid], bv)
      if inc and cm >= 0 or not inc and cm > 0 then
        lo = mid + 1
      else
        hi = mid
      end
    end
    for i = lo, n do li[i] = nil end
    return li
  end
  if b == '+' then return li end
  if b == '-' then return {} end
  local inc = sbyte(b, 1) == 91
  local bv = ssub(b, 2)
  local c = int_cmp(li[n], bv)
  if inc and c <= 0 or not inc and c < 0 then return li end
  c = int_cmp(li[1], bv)
  if inc and c > 0 or not inc and c >= 0 then return {} end
  local lo, hi = 1, n
  while lo < hi do
    local d = hi - lo
    local mid = lo + (d - d % 2) / 2
    local cm = int_cmp(li[mid], bv)
    if inc and cm <= 0 or not inc and cm < 0 then
      lo = mid + 1
    else
      hi = mid
    end
  end
  for i = lo, n do li[i] = nil end
  return li
end

-- @rt zscan zbound ztrim
local function zscan(key, pfx, zmin, zmax, lim, rev, off)
  if pfx == nil or lim == 0 then return {} end
  zmin, zmax = zbound(pfx, zmin, zmax)
  if off and off > 0 then
    if rev then
      local s
      if zmax == '+' then
        s = off
      else
        local first = redis.call('ZRANGE', key, zmax, zmin, 'BYLEX', 'REV', 'LIMIT', 0, 1)
        if #first == 0 then return {} end
        local r0 = redis.call('ZREVRANK', key, first[1])
        if not r0 then return {} end
        s = r0 + off
      end
      if lim then
        return ztrim(redis.call('ZRANGE', key, s, s + lim - 1, 'REV'), zmin, true)
      end
      if zmin == '-' then
        return redis.call('ZRANGE', key, s, -1, 'REV')
      end
      local last = redis.call('ZRANGE', key, zmin, zmax, 'BYLEX', 'LIMIT', 0, 1)
      if #last == 0 then return {} end
      local r1 = redis.call('ZREVRANK', key, last[1])
      if not r1 or s > r1 then return {} end
      return redis.call('ZRANGE', key, s, r1, 'REV')
    end
    local s
    if zmin == '-' then
      s = off
    else
      local first = redis.call('ZRANGE', key, zmin, zmax, 'BYLEX', 'LIMIT', 0, 1)
      if #first == 0 then return {} end
      local r0 = redis.call('ZRANK', key, first[1])
      if not r0 then return {} end
      s = r0 + off
    end
    if lim then
      return ztrim(redis.call('ZRANGE', key, s, s + lim - 1), zmax, false)
    end
    if zmax == '+' then
      return redis.call('ZRANGE', key, s, -1)
    end
    local last = redis.call('ZRANGE', key, zmax, zmin, 'BYLEX', 'REV', 'LIMIT', 0, 1)
    if #last == 0 then return {} end
    local r1 = redis.call('ZRANK', key, last[1])
    if not r1 or s > r1 then return {} end
    return redis.call('ZRANGE', key, s, r1)
  end
  if rev then
    if lim then
      return redis.call('ZRANGE', key, zmax, zmin, 'BYLEX', 'REV', 'LIMIT', 0, lim)
    end
    return redis.call('ZRANGE', key, zmax, zmin, 'BYLEX', 'REV')
  end
  if lim then
    return redis.call('ZRANGE', key, zmin, zmax, 'BYLEX', 'LIMIT', 0, lim)
  end
  return redis.call('ZRANGE', key, zmin, zmax, 'BYLEX')
end

-- @rt pk_scan
local function pk_scan(key, asc, lim, off)
  if lim == 0 then return {} end
  local s = off or 0
  local e = lim and (s + lim - 1) or -1
  if asc then
    return redis.call('ZRANGE', key, s, e)
  end
  return redis.call('ZRANGE', key, s, e, 'REV')
end

-- @rt row_get
local function row_get(tbl, pk)
  if pk == nil then return nil end
  local raw = redis.call('HGET', tbl.t, pk)
  if not raw then return nil end
  return tbl.unpack(pk, raw)
end

-- @rt row_exists
local function row_exists(tbl, pk)
  if pk == nil then return false end
  return redis.call('HEXISTS', tbl.t, pk) == 1
end

-- @rt hmget_rows tunpack CHUNK
local function hmget_rows(tbl, pk_li)
  local n = #pk_li
  if n == 0 then return {} end
  local out, on = {}, 0
  local tkey, unpack_fn = tbl.t, tbl.unpack
  for i = 1, n, CHUNK do
    local j = i + CHUNK - 1
    if j > n then j = n end
    local raw_li = redis.call('HMGET', tkey, tunpack(pk_li, i, j))
    for k = 1, j - i + 1 do
      local raw = raw_li[k]
      if raw then
        on = on + 1
        out[on] = unpack_fn(pk_li[i + k - 1], raw)
      end
    end
  end
  return out
end

-- @rt hmget_raw tunpack CHUNK
local function hmget_raw(tkey, pk_li)
  local n = #pk_li
  if n == 0 then return {}, {} end
  local pks, raws, on = {}, {}, 0
  for i = 1, n, CHUNK do
    local j = i + CHUNK - 1
    if j > n then j = n end
    local raw_li = redis.call('HMGET', tkey, tunpack(pk_li, i, j))
    for k = 1, j - i + 1 do
      local raw = raw_li[k]
      if raw then
        on = on + 1
        pks[on] = pk_li[i + k - 1]
        raws[on] = raw
      end
    end
  end
  return pks, raws
end

-- @rt hmget_map tunpack CHUNK
local function hmget_map(tbl, fk_li, col)
  local out, uniq, n = {}, {}, 0
  for i = 1, #fk_li do
    local k = fk_li[i]
    if col then k = k[col] end
    if k ~= nil and out[k] == nil then
      out[k] = false
      n = n + 1
      uniq[n] = k
    end
  end
  if n == 0 then return out end
  local tkey, unpack_fn = tbl.t, tbl.unpack
  for i = 1, n, CHUNK do
    local j = i + CHUNK - 1
    if j > n then j = n end
    local raw_li = redis.call('HMGET', tkey, tunpack(uniq, i, j))
    for k = 1, j - i + 1 do
      local raw = raw_li[k]
      if raw then
        local pk = uniq[i + k - 1]
        out[pk] = unpack_fn(pk, raw)
      end
    end
  end
  return out
end

-- @rt hmget_raw_map tunpack CHUNK
local function hmget_raw_map(tkey, fk_li)
  local out, uniq, n = {}, {}, 0
  for i = 1, #fk_li do
    local k = fk_li[i]
    if k ~= nil and out[k] == nil then
      out[k] = false
      n = n + 1
      uniq[n] = k
    end
  end
  if n == 0 then return out end
  for i = 1, n, CHUNK do
    local j = i + CHUNK - 1
    if j > n then j = n end
    local raw_li = redis.call('HMGET', tkey, tunpack(uniq, i, j))
    for k = 1, j - i + 1 do
      local raw = raw_li[k]
      if raw then
        out[uniq[i + k - 1]] = raw
      end
    end
  end
  return out
end

-- @rt row_save
local function row_save(tbl, r)
  redis.call('HSET', tbl.t, r[tbl.pk], tbl.pack(r))
end

-- @rt uidx_exists
local function uidx_exists(hash, key)
  return key ~= nil and redis.call('HEXISTS', hash, key) == 1
end

-- @rt uidx_pk
local function uidx_pk(ukey_hash, ukey)
  if ukey == nil then return nil end
  return redis.call('HGET', ukey_hash, ukey)
end

-- @rt uidx_get row_get ssub
local function uidx_get(tbl, ukey_hash, ukey, has_inc)
  if ukey == nil then return nil end
  local pk = redis.call('HGET', ukey_hash, ukey)
  if not pk then return nil end
  if has_inc then pk = ssub(pk, 1, 8) end
  return row_get(tbl, pk)
end

-- @rt next_pk be8 pack_init sbyte floor
local function next_pk(key)
  local n = redis.call('INCR', key)
  if n < 9007199254740992 then return be8(n) end
  -- The integer reply may have rounded. Read the exact decimal sequence.
  local raw = redis.call('GET', key)
  local hi, lo = 0, 0
  for i = 1, #raw do
    local v = lo * 10 + sbyte(raw, i) - 48
    hi, lo = hi * 10 + floor(v / 4294967296), v % 4294967296
  end
  return spack('>I4I4', hi, lo)
end

-- @rt row_ins next_pk
local function row_ins(tbl, r)
  local pk = r[tbl.pk]
  if pk == nil then
    pk = next_pk(tbl.s)
    r[tbl.pk] = pk
    if redis.call('HSETNX', tbl.t, pk, tbl.pack(r)) == 0 then error('unique violation: primary key') end
  else
    redis.call('HSET', tbl.t, pk, tbl.pack(r))
  end
-- @pkz   if tbl.pkz then redis.call('ZADD', tbl.pkz, 0, pk) end
  if tbl.idx_add then tbl.idx_add(r) end
  return pk
end

-- @rt row_del
local function row_del(tbl, pk)
  if pk == nil then return 0 end
  if tbl.idx_del then
    local raw = redis.call('HGET', tbl.t, pk)
    if not raw then return 0 end
    tbl.idx_del(tbl.unpack(pk, raw))
  end
-- @pkz   if tbl.pkz then redis.call('ZREM', tbl.pkz, pk) end
  return redis.call('HDEL', tbl.t, pk)
end

-- @rt zdel_batch hmget_rows HDEL_M
local function zdel_batch(tbl, pk_li, rows, skip_z)
  if #pk_li == 0 then return 0 end
  if tbl.idx_del_batch then
    tbl.idx_del_batch(rows or hmget_rows(tbl, pk_li), skip_z)
  end
-- @pkz   if tbl.pkz then ZREM_M(tbl.pkz, pk_li) end
  return HDEL_M(tbl.t, pk_li)
end

-- @rt uidx_del row_del ssub
local function uidx_del(tbl, ukey_hash, ukey, has_inc)
  if ukey == nil then return 0 end
  local pk = redis.call('HGET', ukey_hash, ukey)
  if not pk then return 0 end
  if has_inc then pk = ssub(pk, 1, 8) end
  return row_del(tbl, pk)
end

-- @rt row_hit ssub
local function row_hit(tbl, ukey_hash, ukey_fn, r, has_inc)
  if ukey_hash then
    local uk = ukey_fn(r)
    if uk == nil then return nil end
    local pk = redis.call('HGET', ukey_hash, uk)
    if pk and has_inc then return ssub(pk, 1, 8) end
    return pk
  end
  local pk = r[tbl.pk]
  if pk ~= nil and redis.call('HEXISTS', tbl.t, pk) == 1 then return pk end
  return nil
end

-- @rt row_hit_get row_get ssub
local function row_hit_get(tbl, ukey_hash, ukey_fn, r, has_inc)
  if ukey_hash then
    local uk = ukey_fn(r)
    if uk == nil then return nil, nil end
    local pk = redis.call('HGET', ukey_hash, uk)
    if not pk then return nil, nil end
    if has_inc then pk = ssub(pk, 1, 8) end
    return pk, row_get(tbl, pk)
  end
  local pk = r[tbl.pk]
  if pk == nil then return nil, nil end
  local row = row_get(tbl, pk)
  if not row then return nil, nil end
  return pk, row
end

-- @rt row_intern row_hit_get row_ins
local function row_intern(tbl, ukey_hash, ukey_fn, r, has_inc)
  local _, row = row_hit_get(tbl, ukey_hash, ukey_fn, r, has_inc)
  if row then return row end
  row_ins(tbl, r)
  return r
end

-- @rt row_intern_pk row_hit row_ins
local function row_intern_pk(tbl, ukey_hash, ukey_fn, r, has_inc)
  local pk = row_hit(tbl, ukey_hash, ukey_fn, r, has_inc)
  if pk then return pk end
  return row_ins(tbl, r)
end

-- @rt row_conflict uidx_exists row_exists
local function row_conflict(tbl, hash, key_fn, row)
  if hash then return uidx_exists(hash, key_fn(row)) end
  return row_exists(tbl, row[tbl.pk])
end

-- @rt row_ins_nx row_conflict row_ins
local function row_ins_nx(tbl, ukey_hash, ukey_fn, r)
  if row_conflict(tbl, ukey_hash, ukey_fn, r) then return nil end
  row_ins(tbl, r)
  return r
end

-- @rt top_put floor
local function top_put(li, limit, key, value, k0)
  local n = #li
  local i = n + 1
  local item
  if n < limit then
    item = {}
    while i > 1 do
      local parent = floor(i / 2)
      if li[parent].k >= key then break end
      li[i], i = li[parent], parent
    end
  else
    i, item = 1, li[1]
    while 2 * i <= n do
      local child = 2 * i
      if child < n and li[child].k < li[child + 1].k then child = child + 1 end
      if li[child].k <= key then break end
      li[i], i = li[child], child
    end
  end
  item.k, item.v, item.k0, li[i] = key, value, k0, item
end

-- @rt cmp_k
local function cmp_k(a, b) return a.k < b.k end

-- @rt sort_vals cmp_k
local function sort_vals(li, off)
  table.sort(li, cmp_k)
  if off and off > 0 then
    local out, on = {}, 0
    for i = off + 1, #li do
      on = on + 1
      out[on] = li[i].v
    end
    return out
  end
  for i = 1, #li do li[i] = li[i].v end
  return li
end

-- @rt lex_dec sfind ssub sgsub
local function lex_dec(s, pos)
  local p = sfind(s, '\0\0', pos, true)
  local raw = ssub(s, pos, p - 1)
  if sfind(raw, '\0', 1, true) then raw = sgsub(raw, '%z\1', '\0') end
  return raw, p + 2
end

-- @rt cnt_adj
local function cnt_adj(ck, cf, d, gk)
  if d == 0 then return end
  local nv = redis.call('HINCRBY', ck, cf, d)
  if nv <= 0 then
    redis.call('HDEL', ck, cf)
    if gk then redis.call('ZREM', gk, cf) end
  elseif gk and nv == d then
    redis.call('ZADD', gk, 0, cf)
  end
end

-- @rt cnt_ref_adj cnt_adj
local function cnt_ref_adj(rk, rf, ck, cf, d, gk)
  if d == 0 then return end
  local nv = redis.call('HINCRBY', rk, rf, d)
  local ov = nv - d
  if nv <= 0 then
    redis.call('HDEL', rk, rf)
    if ov > 0 then cnt_adj(ck, cf, -1, gk) end
  elseif ov <= 0 then
    cnt_adj(ck, cf, 1, gk)
  end
end

-- @rt cnt_batch_flush cnt_adj
local function cnt_batch_flush(ck, dmap, gk)
  for f, d in pairs(dmap) do
    if d ~= 0 then cnt_adj(ck, f, d, gk) end
  end
end

-- @rt cnt_ref_batch_flush cnt_ref_adj
local function cnt_ref_batch_flush(rk, dmap, ck, kmap, gk)
  for rf, d in pairs(dmap) do
    if d ~= 0 then cnt_ref_adj(rk, rf, ck, kmap[rf], d, gk) end
  end
end

-- @rt cnt_hmget_sum tunpack CHUNK
local function cnt_hmget_sum(k, f_li)
  local uniq, seen, un = {}, {}, 0
  for i = 1, #f_li do
    local f = f_li[i]
    if f ~= nil and not seen[f] then
      seen[f] = true
      un = un + 1
      uniq[un] = f
    end
  end
  if un == 0 then return 0 end
  local sum = 0
  for i = 1, un, CHUNK do
    local j = i + CHUNK - 1
    if j > un then j = un end
    local vals = redis.call('HMGET', k, tunpack(uniq, i, j))
    for m = 1, j - i + 1 do
      local v = vals[m]
      if v then sum = sum + tonumber(v) end
    end
  end
  return sum
end
