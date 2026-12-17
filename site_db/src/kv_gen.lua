#!lua name=site_db
local ZERO1 = '\0'
local ZERO8 = '\0\0\0\0\0\0\0\0'
local ONE8 = '\0\0\0\0\0\0\0\1'
local U32_MAX = 4294967295
local CHUNK = 1000
local sbyte = ('').byte
local schar = ('').char
local ssub = ('').sub
local sfind = ('').find
local sgsub = ('').gsub
local NULL
local floor
local spack, sunpack
local tconcat
local tunpack
local _rt = false
local function _rt_init()
  _rt = true
  NULL = cjson.null
  floor = math.floor
  if struct then
    spack = struct.pack
    sunpack = struct.unpack
  else
    spack = string.pack
    sunpack = string.unpack
  end
  tconcat = table.concat
  tunpack = table.unpack or unpack
end
local function reg_ro(name, fn)
  redis.register_function{
    function_name = name,
    callback = function(keys, args)
      redis.setresp(3)
      if not _rt then _rt_init() end
      return fn(keys, args)
    end,
    flags = { 'no-writes' },
  }
end
local function reg_rw(name, fn)
  redis.register_function(name, function(keys, args)
    redis.setresp(3)
    if not _rt then _rt_init() end
    return fn(keys, args)
  end)
end
local function HGET(k, f) return redis.call('HGET', k, f) end
local function HEXISTS(k, f) return redis.call('HEXISTS', k, f) end
local function HSET(k, f, v) return redis.call('HSET', k, f, v) end
local function HDEL(k, f) return redis.call('HDEL', k, f) end
local function ZADD(k, m) return redis.call('ZADD', k, 0, m) end
local function ZREM(k, m) return redis.call('ZREM', k, m) end
local function ZRANGE(...) return redis.call('ZRANGE', ...) end
local function HSET_M(k, kv_li)
  local n = #kv_li
  for i = 1, n, CHUNK do
    local j = i + CHUNK - 1
    if j > n then j = n end
    redis.call('HSET', k, tunpack(kv_li, i, j))
  end
end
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
local function ZADD_M(k, zm_li)
  local n = #zm_li
  for i = 1, n, CHUNK do
    local j = i + CHUNK - 1
    if j > n then j = n end
    redis.call('ZADD', k, tunpack(zm_li, i, j))
  end
end
local function ZREM_M(k, m_li)
  local n = #m_li
  for i = 1, n, CHUNK do
    local j = i + CHUNK - 1
    if j > n then j = n end
    redis.call('ZREM', k, tunpack(m_li, i, j))
  end
end
local function be4(n) return spack('>I4', floor(n)) end
local function be4_dec(s, off)
  local v = sunpack('>I4', s, off)
  return v
end
local function be8(n) return spack('>I8', floor(n)) end
local function be8_i64_dec(s, max_v)
  if s == nil then return max_v or U32_MAX end
  local hi, lo = sunpack('>I4I4', s)
  if hi >= 2147483648 then error('LIMIT must not be negative') end
  if hi > 0 or (max_v and lo > max_v) then error('LIMIT exceeds max_limit') end
  return lo
end
local function be8_inc(s)
  if not s then return nil end
  local hi, lo = sunpack('>I4I4', s)
  if lo < U32_MAX then return spack('>I4I4', hi, lo + 1) end
  if hi < U32_MAX then return spack('>I4I4', hi + 1, 0) end
  error('integer out of range')
end
local function required(v)
  if v == nil then error('not-null violation') end
  return v
end
local function inv1(s) return schar(255 - sbyte(s, 1)) end
local function inv1_at(s, a) return schar(255 - sbyte(s, a)) end
local function inv4(s)
  local x1, x2, x3, x4 = sbyte(s, 1, 4)
  return schar(255 - x1, 255 - x2, 255 - x3, 255 - x4)
end
local function inv4_at(s, a, b)
  local x1, x2, x3, x4 = sbyte(s, a, b)
  return schar(255 - x1, 255 - x2, 255 - x3, 255 - x4)
end
local function inv8(s)
  local x1, x2, x3, x4, x5, x6, x7, x8 = sbyte(s, 1, 8)
  return schar(255 - x1, 255 - x2, 255 - x3, 255 - x4, 255 - x5, 255 - x6, 255 - x7, 255 - x8)
end
local function inv8_at(s, a, b)
  local x1, x2, x3, x4, x5, x6, x7, x8 = sbyte(s, a, b)
  return schar(255 - x1, 255 - x2, 255 - x3, 255 - x4, 255 - x5, 255 - x6, 255 - x7, 255 - x8)
end
local function lex_esc(s)
  if not sfind(s, '\0', 1, true) then return s .. '\0\0' end
  return sgsub(s, '%z', '\0\1') .. '\0\0'
end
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
local function now_be8() return be8(tonumber(redis.call('TIME')[1])) end
-- Lua string order depends on LC_COLLATE. Compare packed values bytewise.
local function int_cmp(a, b)
  local n = #a < #b and #a or #b
  for i = 1, n do
    local x, y = sbyte(a, i), sbyte(b, i)
    if x ~= y then return x - y end
  end
  return #a - #b
end
local function be8_max(a, b)
  if not a or not b then return a or b end
  if int_cmp(a, b) >= 0 then return a end
  return b
end
local function var_enc(v)
  local n = #v
  if n < 255 then return schar(n) .. v end
  return '\255' .. be4(n) .. v
end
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
local function opt_raw_enc(v)
  if v == nil then return ZERO1 end
  return '\1' .. v
end
local function opt_present(raw, pos)
  local tag = sbyte(raw, pos)
  if tag == 1 then return true end
  if tag == 0 then return false end
  error('invalid nullable column tag')
end
local function opt_fix_dec(raw, pos, w)
  if not opt_present(raw, pos) then return nil, pos + 1 end
  if pos + w > #raw then error('truncated fixed column') end
  return ssub(raw, pos + 1, pos + w), pos + 1 + w
end
local function inet_enc(v)
  if v == nil or v == '' then return ZERO1 end
  return v
end
local function inet_dec(raw, pos)
  local tag = sbyte(raw, pos)
  if tag == 0 then return nil, pos + 1 end
  if (tag ~= 4 and tag ~= 16) or pos + tag > #raw then error('invalid inet column') end
  return ssub(raw, pos, pos + tag), pos + tag + 1
end
local function sql_and(a, b)
  if a == false or b == false then return false end
  return a and b
end
local function sql_or(a, b)
  if a or b then return true end
  if a == nil then return nil end
  return b
end
local function inet_out(v)
  if v == nil or v == '' then return NULL end
  return v
end
local function lex_le(b)
  local nxt = lex_next(b)
  return nxt and ('(' .. nxt) or '+'
end
local function lex_gt(b)
  local nxt = lex_next(b)
  return nxt and ('[' .. nxt) or '+'
end
local function zbound(pfx, zmin, zmax)
  if not zmin then zmin = (pfx == '') and '-' or ('[' .. pfx) end
  if not zmax then
    local nxt = (pfx ~= '') and lex_next(pfx) or nil
    zmax = nxt and ('(' .. nxt) or '+'
  end
  return zmin, zmax
end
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
local function pk_scan(key, asc, lim, off)
  if lim == 0 then return {} end
  local s = off or 0
  local e = lim and (s + lim - 1) or -1
  if asc then
    return redis.call('ZRANGE', key, s, e)
  end
  return redis.call('ZRANGE', key, s, e, 'REV')
end
local function row_get(tbl, pk)
  if pk == nil then return nil end
  local raw = redis.call('HGET', tbl.t, pk)
  if not raw then return nil end
  return tbl.unpack(pk, raw)
end
local function row_exists(tbl, pk)
  if pk == nil then return false end
  return redis.call('HEXISTS', tbl.t, pk) == 1
end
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
local function row_save(tbl, r)
  redis.call('HSET', tbl.t, r[tbl.pk], tbl.pack(r))
end
local function uidx_exists(hash, key)
  return key ~= nil and redis.call('HEXISTS', hash, key) == 1
end
local function uidx_pk(ukey_hash, ukey)
  if ukey == nil then return nil end
  return redis.call('HGET', ukey_hash, ukey)
end
local function uidx_get(tbl, ukey_hash, ukey, has_inc)
  if ukey == nil then return nil end
  local pk = redis.call('HGET', ukey_hash, ukey)
  if not pk then return nil end
  if has_inc then pk = ssub(pk, 1, 8) end
  return row_get(tbl, pk)
end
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
local function row_ins(tbl, r)
  local pk = r[tbl.pk]
  if pk == nil then
    pk = next_pk(tbl.s)
    r[tbl.pk] = pk
    if redis.call('HSETNX', tbl.t, pk, tbl.pack(r)) == 0 then error('unique violation: primary key') end
  else
    redis.call('HSET', tbl.t, pk, tbl.pack(r))
  end
  if tbl.pkz then redis.call('ZADD', tbl.pkz, 0, pk) end
  if tbl.idx_add then tbl.idx_add(r) end
  return pk
end
local function row_del(tbl, pk)
  if pk == nil then return 0 end
  if tbl.idx_del then
    local raw = redis.call('HGET', tbl.t, pk)
    if not raw then return 0 end
    tbl.idx_del(tbl.unpack(pk, raw))
  end
  if tbl.pkz then redis.call('ZREM', tbl.pkz, pk) end
  return redis.call('HDEL', tbl.t, pk)
end
local function zdel_batch(tbl, pk_li, rows, skip_z)
  if #pk_li == 0 then return 0 end
  if tbl.idx_del_batch then
    tbl.idx_del_batch(rows or hmget_rows(tbl, pk_li), skip_z)
  end
  if tbl.pkz then ZREM_M(tbl.pkz, pk_li) end
  return HDEL_M(tbl.t, pk_li)
end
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
local function row_intern(tbl, ukey_hash, ukey_fn, r, has_inc)
  local _, row = row_hit_get(tbl, ukey_hash, ukey_fn, r, has_inc)
  if row then return row end
  row_ins(tbl, r)
  return r
end
local function row_intern_pk(tbl, ukey_hash, ukey_fn, r, has_inc)
  local pk = row_hit(tbl, ukey_hash, ukey_fn, r, has_inc)
  if pk then return pk end
  return row_ins(tbl, r)
end
local function row_conflict(tbl, hash, key_fn, row)
  if hash then return uidx_exists(hash, key_fn(row)) end
  return row_exists(tbl, row[tbl.pk])
end
local function row_ins_nx(tbl, ukey_hash, ukey_fn, r)
  if row_conflict(tbl, ukey_hash, ukey_fn, r) then return nil end
  row_ins(tbl, r)
  return r
end

local T_audit_action = { t = 't:audit_action', pk = 'id', s = 's:audit_action' }

function T_audit_action.pack(r)
  return r.val
end

function T_audit_action.unpack(id_be8, raw)
  return { id = id_be8, val = raw }
end

function T_audit_action.uk_audit_action_val_uidx(r)
  return r.val
end

function T_audit_action.idx_add(r)
  HSET('u:audit_action_val_uidx', r.val, r.id)
end

local T_audit_log = { t = 't:audit_log', pk = 'id', s = 's:audit_log' }

function T_audit_log.pack(r)
  return tconcat({
    r.uid,
    r.device_id,
    r.action_id,
    r.op_id,
    r.site_id,
    r.org_id,
    r.project_id,
    r.ts,
    r.dispatch,
    inet_enc(r.ip),
    r.val,
  })
end

function T_audit_log.unpack(id_be8, raw)
  local r = { id = id_be8, uid = ssub(raw, 1, 8), device_id = ssub(raw, 9, 16), action_id = ssub(raw, 17, 24), op_id = ssub(raw, 25, 32), site_id = ssub(raw, 33, 40), org_id = ssub(raw, 41, 48), project_id = ssub(raw, 49, 56), ts = ssub(raw, 57, 64), dispatch = ssub(raw, 65, 65) }
  local pos = 66
  r.ip, pos = inet_dec(raw, pos)
  r.val = ssub(raw, pos)
  return r
end

function T_audit_log.idx_add(r)
  local _k1 = inv8(r.ts)
  local _k2 = inv8(r.id)
  local _k3 = _k1 .. _k2
  ZADD('i:audit_log_ts_idx', r.ts .. r.id)
  ZADD('i:audit_log_uid_ts_idx', r.uid .. _k3)
  ZADD('i:audit_log_action_ts_idx', r.action_id .. _k3)
  if r.op_id > ZERO8 then
    ZADD('i:audit_log_op_ts_idx', r.op_id .. _k3)
  end
  if r.device_id > ZERO8 then
    ZADD('i:audit_log_device_ts_idx', r.device_id .. _k3)
  end
  if r.ip ~= nil and r.ip ~= '' then
    ZADD('i:audit_log_ip_ts_idx', '\000' .. lex_esc(r.ip) .. _k3)
  end
end

function T_audit_log.idx_del(r)
  local _k1 = inv8(r.ts)
  local _k2 = inv8(r.id)
  local _k3 = _k1 .. _k2
  ZREM('i:audit_log_ts_idx', r.ts .. r.id)
  ZREM('i:audit_log_uid_ts_idx', r.uid .. _k3)
  ZREM('i:audit_log_action_ts_idx', r.action_id .. _k3)
  if r.op_id > ZERO8 then
    ZREM('i:audit_log_op_ts_idx', r.op_id .. _k3)
  end
  if r.device_id > ZERO8 then
    ZREM('i:audit_log_device_ts_idx', r.device_id .. _k3)
  end
  if r.ip ~= nil and r.ip ~= '' then
    ZREM('i:audit_log_ip_ts_idx', '\000' .. lex_esc(r.ip) .. _k3)
  end
end

function T_audit_log.idx_del_batch(row_li, skip_z)
  if #row_li == 0 then return end
  local z_0, zn_0, s_0 = {}, 0, (skip_z ~= 'i:audit_log_ts_idx')
  local z_1, zn_1, s_1 = {}, 0, (skip_z ~= 'i:audit_log_uid_ts_idx')
  local z_2, zn_2, s_2 = {}, 0, (skip_z ~= 'i:audit_log_action_ts_idx')
  local z_3, zn_3, s_3 = {}, 0, (skip_z ~= 'i:audit_log_op_ts_idx')
  local z_4, zn_4, s_4 = {}, 0, (skip_z ~= 'i:audit_log_device_ts_idx')
  local z_5, zn_5, s_5 = {}, 0, (skip_z ~= 'i:audit_log_ip_ts_idx')
  for i = 1, #row_li do
    local r = row_li[i]
    local _k1 = inv8(r.ts)
    local _k2 = inv8(r.id)
    local _k3 = _k1 .. _k2
    if s_0 then zn_0 = zn_0 + 1; z_0[zn_0] = r.ts .. r.id end
    if s_1 then zn_1 = zn_1 + 1; z_1[zn_1] = r.uid .. _k3 end
    if s_2 then zn_2 = zn_2 + 1; z_2[zn_2] = r.action_id .. _k3 end
    if r.op_id > ZERO8 then
      if s_3 then zn_3 = zn_3 + 1; z_3[zn_3] = r.op_id .. _k3 end
    end
    if r.device_id > ZERO8 then
      if s_4 then zn_4 = zn_4 + 1; z_4[zn_4] = r.device_id .. _k3 end
    end
    if r.ip ~= nil and r.ip ~= '' then
      if s_5 then zn_5 = zn_5 + 1; z_5[zn_5] = '\000' .. lex_esc(r.ip) .. _k3 end
    end
  end
  if zn_0 > 0 then ZREM_M('i:audit_log_ts_idx', z_0) end
  if zn_1 > 0 then ZREM_M('i:audit_log_uid_ts_idx', z_1) end
  if zn_2 > 0 then ZREM_M('i:audit_log_action_ts_idx', z_2) end
  if zn_3 > 0 then ZREM_M('i:audit_log_op_ts_idx', z_3) end
  if zn_4 > 0 then ZREM_M('i:audit_log_device_ts_idx', z_4) end
  if zn_5 > 0 then ZREM_M('i:audit_log_ip_ts_idx', z_5) end
end

local T_bill_channel = { t = 't:bill_channel', pk = 'id', s = 's:bill_channel', pkz = 'pk:bill_channel' }

function T_bill_channel.pack(r)
  return r.enabled .. var_enc(r.merchant_ref) .. r.label
end

function T_bill_channel.unpack(id_be8, raw)
  local r = { id = id_be8, enabled = ssub(raw, 1, 1) }
  local pos = 2
  r.merchant_ref, pos = var_dec(raw, pos)
  r.label = ssub(raw, pos)
  return r
end

function T_bill_channel.uk_bill_channel_ref(r)
  return r.merchant_ref
end

function T_bill_channel.idx_add(r)
  HSET('u:bill_channel_ref', r.merchant_ref, r.id)
end

local T_bill_channel_currency = { t = 't:bill_channel_currency', pk = 'id', s = 's:bill_channel_currency' }

function T_bill_channel_currency.pack(r)
  return r.channel_id .. r.enabled .. r.paid_code
end

function T_bill_channel_currency.unpack(id_be8, raw)
  return { id = id_be8, channel_id = ssub(raw, 1, 8), enabled = ssub(raw, 9, 9), paid_code = ssub(raw, 10) }
end

function T_bill_channel_currency.uk_bill_channel_currency_pair(r)
  return r.channel_id .. r.paid_code
end

function T_bill_channel_currency.idx_add(r)
  HSET('u:bill_channel_currency_pair', r.channel_id .. r.paid_code, r.id)
  ZADD('i:bill_channel_currency_channel', r.channel_id .. r.enabled .. r.id)
end

local T_bill_link = { t = 't:bill_link', pk = 'id', s = 's:bill_link' }

function T_bill_link.pack(r)
  return r.org_id .. r.method_id .. r.uid .. r.member_id .. r.owner_uid .. r.priority .. r.cap_minor .. r.currency
end

function T_bill_link.unpack(id_be8, raw)
  return { id = id_be8, org_id = ssub(raw, 1, 8), method_id = ssub(raw, 9, 16), uid = ssub(raw, 17, 24), member_id = ssub(raw, 25, 32), owner_uid = ssub(raw, 33, 40), priority = ssub(raw, 41, 44), cap_minor = ssub(raw, 45, 52), currency = ssub(raw, 53) }
end

function T_bill_link.uk_bill_link_pair(r)
  return r.org_id .. r.method_id
end

function T_bill_link.idx_add(r)
  HSET('u:bill_link_pair', r.org_id .. r.method_id, r.id)
  ZADD('i:bill_link_method', r.method_id .. r.id)
  ZADD('i:bill_link_order', r.org_id .. r.priority .. r.id)
end

function T_bill_link.idx_del(r)
  HDEL('u:bill_link_pair', r.org_id .. r.method_id)
  ZREM('i:bill_link_method', r.method_id .. r.id)
  ZREM('i:bill_link_order', r.org_id .. r.priority .. r.id)
end

function T_bill_link.idx_del_batch(row_li, skip_z)
  if #row_li == 0 then return end
  local u_0, un_0 = {}, 0
  local z_1, zn_1, s_1 = {}, 0, (skip_z ~= 'i:bill_link_method')
  local z_2, zn_2, s_2 = {}, 0, (skip_z ~= 'i:bill_link_order')
  for i = 1, #row_li do
    local r = row_li[i]
    un_0 = un_0 + 1; u_0[un_0] = r.org_id .. r.method_id
    if s_1 then zn_1 = zn_1 + 1; z_1[zn_1] = r.method_id .. r.id end
    if s_2 then zn_2 = zn_2 + 1; z_2[zn_2] = r.org_id .. r.priority .. r.id end
  end
  if un_0 > 0 then HDEL_M('u:bill_link_pair', u_0) end
  if zn_1 > 0 then ZREM_M('i:bill_link_method', z_1) end
  if zn_2 > 0 then ZREM_M('i:bill_link_order', z_2) end
end

local T_bill_loss = { t = 't:bill_loss', pk = 'id', s = 's:bill_loss' }

function T_bill_loss.pack(r)
  return r.org_id .. r.channel_id .. r.loss_ppm .. r.paid_code
end

function T_bill_loss.unpack(id_be8, raw)
  return { id = id_be8, org_id = ssub(raw, 1, 8), channel_id = ssub(raw, 9, 16), loss_ppm = ssub(raw, 17, 20), paid_code = ssub(raw, 21) }
end

function T_bill_loss.uk_bill_loss_pair(r)
  return r.org_id .. r.channel_id .. r.paid_code
end

function T_bill_loss.idx_add(r)
  HSET('u:bill_loss_pair', r.org_id .. r.channel_id .. r.paid_code, r.id .. r.loss_ppm)
end

local T_bill_method = { t = 't:bill_method', pk = 'id', s = 's:bill_method' }

function T_bill_method.pack(r)
  return r.uid .. r.channel_id .. r.active .. var_enc(r.vault_ref) .. r.label
end

function T_bill_method.unpack(id_be8, raw)
  local r = { id = id_be8, uid = ssub(raw, 1, 8), channel_id = ssub(raw, 9, 16), active = ssub(raw, 17, 17) }
  local pos = 18
  r.vault_ref, pos = var_dec(raw, pos)
  r.label = ssub(raw, pos)
  return r
end

function T_bill_method.uk_bill_method_ref(r)
  return r.channel_id .. r.vault_ref
end

function T_bill_method.idx_add(r)
  HSET('u:bill_method_ref', r.channel_id .. r.vault_ref, r.id)
  ZADD('i:bill_method_user', r.uid .. r.id)
end

local T_bill_policy = { t = 't:bill_policy', pk = 'id', s = 's:bill_policy' }

function T_bill_policy.pack(r)
  return tconcat({
    r.org_id,
    r.cpu_million_ms_minor,
    r.gb_month_minor,
    r.auto_max_minor,
    r.period,
    r.free,
    r.free_cpu_us,
    r.free_byte,
    r.limited,
    r.cap_minor,
    r.as_of_ms,
    r.binding_id,
    r.last_id,
    r.estimated_minor,
    r.currency_id,
  })
end

function T_bill_policy.unpack(id_be8, raw)
  return { id = id_be8, org_id = ssub(raw, 1, 8), cpu_million_ms_minor = ssub(raw, 9, 16), gb_month_minor = ssub(raw, 17, 24), auto_max_minor = ssub(raw, 25, 32), period = ssub(raw, 33, 36), free = ssub(raw, 37, 37), free_cpu_us = ssub(raw, 38, 53), free_byte = ssub(raw, 54, 61), limited = ssub(raw, 62, 62), cap_minor = ssub(raw, 63, 70), as_of_ms = ssub(raw, 71, 78), binding_id = ssub(raw, 79, 86), last_id = ssub(raw, 87, 94), estimated_minor = ssub(raw, 95, 110), currency_id = ssub(raw, 111, 118) }
end

function T_bill_policy.uk_bill_policy_month(r)
  return r.org_id .. r.period
end

function T_bill_policy.idx_add(r)
  HSET('u:bill_policy_month', r.org_id .. r.period, r.id)
end

local T_bill_price = { t = 't:bill_price', pk = 'id', s = 's:bill_price' }

function T_bill_price.pack(r)
  return r.policy_id .. r.category .. r.cpu_million_ms_minor .. r.gb_month_minor .. r.product
end

function T_bill_price.unpack(id_be8, raw)
  return { id = id_be8, policy_id = ssub(raw, 1, 8), category = ssub(raw, 9, 9), cpu_million_ms_minor = ssub(raw, 10, 17), gb_month_minor = ssub(raw, 18, 25), product = ssub(raw, 26) }
end

function T_bill_price.uk_bill_price_product(r)
  return r.policy_id .. r.category .. r.product
end

function T_bill_price.idx_add(r)
  HSET('u:bill_price_product', r.policy_id .. r.category .. r.product, r.id)
end

local T_bill_project_ref = { t = 't:bill_project_ref', pk = 'id', s = 's:bill_project_ref' }

function T_bill_project_ref.pack(r)
  return r.binding_id .. r.period .. r.ref_set .. r.ref_id
end

function T_bill_project_ref.unpack(id_be8, raw)
  return { id = id_be8, binding_id = ssub(raw, 1, 8), period = ssub(raw, 9, 12), ref_set = ssub(raw, 13, 13), ref_id = ssub(raw, 14, 21) }
end

function T_bill_project_ref.uk_bill_project_ref_month(r)
  return r.binding_id .. r.period
end

function T_bill_project_ref.idx_add(r)
  HSET('u:bill_project_ref_month', r.binding_id .. r.period, r.id)
  ZADD('i:bill_project_ref_month', r.binding_id .. r.period .. r.id)
end

local T_bill_receipt = { t = 't:bill_receipt', pk = 'id', s = 's:bill_receipt' }

function T_bill_receipt.pack(r)
  return tconcat({
    r.book_atom,
    r.base_atom,
    r.paid_minor,
    r.loss_minor,
    r.channel_id,
    r.org_id,
    r.paid_ms,
    r.loss_ppm,
    var_enc(r.book_code),
    var_enc(r.base_code),
    var_enc(r.paid_code),
    var_enc(r.quote_ref),
    r.payment_ref,
  })
end

function T_bill_receipt.unpack(id_be8, raw)
  local r = { id = id_be8, book_atom = ssub(raw, 1, 16), base_atom = ssub(raw, 17, 32), paid_minor = ssub(raw, 33, 48), loss_minor = ssub(raw, 49, 64), channel_id = ssub(raw, 65, 72), org_id = ssub(raw, 73, 80), paid_ms = ssub(raw, 81, 88), loss_ppm = ssub(raw, 89, 92) }
  local pos = 93
  r.book_code, pos = var_dec(raw, pos)
  r.base_code, pos = var_dec(raw, pos)
  r.paid_code, pos = var_dec(raw, pos)
  r.quote_ref, pos = var_dec(raw, pos)
  r.payment_ref = ssub(raw, pos)
  return r
end

function T_bill_receipt.uk_bill_receipt_payment(r)
  return r.payment_ref
end

function T_bill_receipt.idx_add(r)
  HSET('u:bill_receipt_payment', r.payment_ref, r.id)
  ZADD('i:bill_receipt_org', r.org_id .. inv8(r.id))
end

local T_bill_share = { t = 't:bill_share', pk = 'id', s = 's:bill_share' }

function T_bill_share.pack(r)
  return r.usage_id .. r.as_of_ms .. r.pos .. r.user_id .. r.cpu_us .. r.live_byte .. r.byte_day
end

function T_bill_share.unpack(id_be8, raw)
  return { id = id_be8, usage_id = ssub(raw, 1, 8), as_of_ms = ssub(raw, 9, 16), pos = ssub(raw, 17, 24), user_id = ssub(raw, 25, 32), cpu_us = ssub(raw, 33, 48), live_byte = ssub(raw, 49, 56), byte_day = ssub(raw, 57, 72) }
end

function T_bill_share.uk_bill_share_pos(r)
  return r.usage_id .. r.pos
end

function T_bill_share.idx_add(r)
  HSET('u:bill_share_pos', r.usage_id .. r.pos, r.id)
  ZADD('i:bill_share_page', r.usage_id .. r.as_of_ms .. r.pos .. r.id)
end

local T_bill_statement = { t = 't:bill_statement', pk = 'id', s = 's:bill_statement' }

function T_bill_statement.pack(r)
  return tconcat({
    r.org_id,
    r.period,
    r.policy_id,
    r.end_ms,
    r.last_id,
    r.cpu_us,
    r.live_byte,
    r.byte_day,
    r.amount_minor,
    r.source_ref,
  })
end

function T_bill_statement.unpack(id_be8, raw)
  return { id = id_be8, org_id = ssub(raw, 1, 8), period = ssub(raw, 9, 12), policy_id = ssub(raw, 13, 20), end_ms = ssub(raw, 21, 28), last_id = ssub(raw, 29, 36), cpu_us = ssub(raw, 37, 52), live_byte = ssub(raw, 53, 60), byte_day = ssub(raw, 61, 76), amount_minor = ssub(raw, 77, 92), source_ref = ssub(raw, 93) }
end

function T_bill_statement.uk_bill_statement_month(r)
  return r.org_id .. r.period
end

function T_bill_statement.idx_add(r)
  HSET('u:bill_statement_month', r.org_id .. r.period, r.id)
  ZADD('i:bill_statement_month', r.org_id .. r.period .. r.id)
end

local T_bill_usage = { t = 't:bill_usage', pk = 'id', s = 's:bill_usage' }

function T_bill_usage.pack(r)
  return tconcat({
    r.cpu_us,
    r.byte_day,
    r.share_cnt,
    r.project_id,
    r.ref_set,
    r.ref_id,
    r.origin,
    r.db_id,
    r.as_of_ms,
    r.live_byte,
    r.period,
    r.org_id,
    var_enc(r.engine),
    r.label,
  })
end

function T_bill_usage.unpack(id_be8, raw)
  local r = { id = id_be8, cpu_us = ssub(raw, 1, 16), byte_day = ssub(raw, 17, 32), share_cnt = ssub(raw, 33, 40), project_id = ssub(raw, 41, 48), ref_set = ssub(raw, 49, 49), ref_id = ssub(raw, 50, 57), origin = ssub(raw, 58, 65), db_id = ssub(raw, 66, 73), as_of_ms = ssub(raw, 74, 81), live_byte = ssub(raw, 82, 89), period = ssub(raw, 90, 93), org_id = ssub(raw, 94, 101) }
  local pos = 102
  r.engine, pos = var_dec(raw, pos)
  r.label = ssub(raw, pos)
  return r
end

function T_bill_usage.uk_bill_usage_resource(r)
  return r.period .. r.origin .. lex_esc(r.engine) .. r.db_id
end

function T_bill_usage.idx_add(r)
  local _k1 = r.org_id .. r.id
  HSET('u:bill_usage_resource', r.period .. r.origin .. lex_esc(r.engine) .. r.db_id, r.id)
  ZADD('i:bill_usage_org', r.period .. _k1)
  ZADD('i:bill_usage_project', r.period .. r.project_id .. _k1)
end

local T_fx_currency = { t = 't:fx_currency', pk = 'id', s = 's:fx_currency', pkz = 'pk:fx_currency' }

function T_fx_currency.pack(r)
  return r.minor_digits .. r.enabled .. r.code
end

function T_fx_currency.unpack(id_be8, raw)
  return { id = id_be8, minor_digits = ssub(raw, 1, 1), enabled = ssub(raw, 2, 2), code = ssub(raw, 3) }
end

function T_fx_currency.uk_fx_currency_code(r)
  return r.code
end

function T_fx_currency.idx_add(r)
  HSET('u:fx_currency_code', r.code, r.id)
end

local T_fx_rate = { t = 't:fx_rate', pk = 'id', s = 's:fx_rate' }

function T_fx_rate.pack(r)
  return r.rate_e12 .. r.base_id .. r.quote_id .. r.valid_ms .. r.expires_ms .. r.source_ref
end

function T_fx_rate.unpack(id_be8, raw)
  return { id = id_be8, rate_e12 = ssub(raw, 1, 16), base_id = ssub(raw, 17, 24), quote_id = ssub(raw, 25, 32), valid_ms = ssub(raw, 33, 40), expires_ms = ssub(raw, 41, 48), source_ref = ssub(raw, 49) }
end

function T_fx_rate.uk_fx_pair_time(r)
  return r.base_id .. r.quote_id .. r.valid_ms
end

function T_fx_rate.idx_add(r)
  HSET('u:fx_pair_time', r.base_id .. r.quote_id .. r.valid_ms, r.id)
  ZADD('i:fx_pair_time', r.base_id .. r.quote_id .. inv8(r.valid_ms) .. r.id)
end

local T_iam_admin = { t = 't:iam_admin', pk = 'uid', s = 's:iam_admin' }

function T_iam_admin.pack(r)
  return r.op_id .. r.ts .. r.role
end

function T_iam_admin.unpack(id_be8, raw)
  return { uid = id_be8, op_id = ssub(raw, 1, 8), ts = ssub(raw, 9, 16), role = ssub(raw, 17, 17) }
end

function T_iam_admin.idx_add(r)
  ZADD('i:iam_admin_role_uid_idx', inv1(r.role) .. r.uid .. r.op_id .. r.ts)
end

function T_iam_admin.idx_del(r)
  ZREM('i:iam_admin_role_uid_idx', inv1(r.role) .. r.uid .. r.op_id .. r.ts)
end

local T_iam_agent = { t = 't:iam_agent', pk = 'id', s = 's:iam_agent' }

function T_iam_agent.pack(r)
  return r.hash .. r.val
end

function T_iam_agent.unpack(id_be8, raw)
  return { id = id_be8, hash = ssub(raw, 1, 16), val = ssub(raw, 17) }
end

function T_iam_agent.uk_iam_agent_hash_uidx(r)
  return r.hash
end

function T_iam_agent.idx_add(r)
  HSET('u:iam_agent_hash_uidx', r.hash, r.id)
end

local T_iam_device = { t = 't:iam_device', pk = 'id', s = 's:iam_device' }

function T_iam_device.pack(r)
  return r.agent_id .. r.token
end

function T_iam_device.unpack(id_be8, raw)
  return { id = id_be8, agent_id = ssub(raw, 1, 8), token = ssub(raw, 9) }
end

function T_iam_device.uk_iam_device_token_uidx(r)
  return r.token
end

function T_iam_device.idx_add(r)
  HSET('u:iam_device_token_uidx', r.token, r.id .. r.agent_id)
end

function T_iam_device.idx_del(r)
  HDEL('u:iam_device_token_uidx', r.token)
end

local T_iam_host = { t = 't:iam_host', pk = 'id', s = 's:iam_host' }

function T_iam_host.pack(r)
  return r.val
end

function T_iam_host.unpack(id_be8, raw)
  return { id = id_be8, val = raw }
end

function T_iam_host.uk_iam_host_val_uidx(r)
  return r.val
end

function T_iam_host.idx_add(r)
  HSET('u:iam_host_val_uidx', r.val, r.id)
end

local T_iam_mail = { t = 't:iam_mail', pk = 'id', s = 's:iam_mail' }

function T_iam_mail.pack(r)
  return r.host_id .. r.prefix
end

function T_iam_mail.unpack(id_be8, raw)
  return { id = id_be8, host_id = ssub(raw, 1, 8), prefix = ssub(raw, 9) }
end

function T_iam_mail.uk_iam_mail_host_prefix_uidx(r)
  return r.host_id .. r.prefix
end

function T_iam_mail.idx_add(r)
  HSET('u:iam_mail_host_prefix_uidx', r.host_id .. r.prefix, r.id)
end

local T_iam_signed = { t = 't:iam_signed', pk = 'id', s = 's:iam_signed' }

function T_iam_signed.pack(r)
  return r.device_id .. r.uid .. r.ts
end

function T_iam_signed.unpack(id_be8, raw)
  return { id = id_be8, device_id = ssub(raw, 1, 8), uid = ssub(raw, 9, 16), ts = ssub(raw, 17, 24) }
end

function T_iam_signed.uk_iam_signed_device_uid_uidx(r)
  return r.device_id .. r.uid
end

function T_iam_signed.idx_add(r)
  local _k1 = inv8(r.ts)
  local _k2 = inv8(r.id)
  local _k3 = _k1 .. _k2
  HSET('u:iam_signed_device_uid_uidx', r.device_id .. r.uid, r.id)
  if r.ts > ZERO8 then
    ZADD('i:iam_signed_active_device_idx', r.device_id .. _k3 .. r.uid)
    ZADD('i:iam_signed_active_uid_idx', r.uid .. _k3 .. r.device_id)
  end
  if r.ts == ZERO8 then
    ZADD('i:iam_signed_history_device_idx', r.device_id .. _k2 .. r.uid)
  end
end

function T_iam_signed.idx_del(r)
  local _k1 = inv8(r.ts)
  local _k2 = inv8(r.id)
  local _k3 = _k1 .. _k2
  HDEL('u:iam_signed_device_uid_uidx', r.device_id .. r.uid)
  if r.ts > ZERO8 then
    ZREM('i:iam_signed_active_device_idx', r.device_id .. _k3 .. r.uid)
    ZREM('i:iam_signed_active_uid_idx', r.uid .. _k3 .. r.device_id)
  end
  if r.ts == ZERO8 then
    ZREM('i:iam_signed_history_device_idx', r.device_id .. _k2 .. r.uid)
  end
end

function T_iam_signed.idx_del_batch(row_li, skip_z)
  if #row_li == 0 then return end
  local u_0, un_0 = {}, 0
  local z_1, zn_1, s_1 = {}, 0, (skip_z ~= 'i:iam_signed_active_device_idx')
  local z_2, zn_2, s_2 = {}, 0, (skip_z ~= 'i:iam_signed_active_uid_idx')
  local z_3, zn_3, s_3 = {}, 0, (skip_z ~= 'i:iam_signed_history_device_idx')
  for i = 1, #row_li do
    local r = row_li[i]
    local _k1 = inv8(r.ts)
    local _k2 = inv8(r.id)
    local _k3 = _k1 .. _k2
    un_0 = un_0 + 1; u_0[un_0] = r.device_id .. r.uid
    if r.ts > ZERO8 then
      if s_1 then zn_1 = zn_1 + 1; z_1[zn_1] = r.device_id .. _k3 .. r.uid end
      if s_2 then zn_2 = zn_2 + 1; z_2[zn_2] = r.uid .. _k3 .. r.device_id end
    end
    if r.ts == ZERO8 then
      if s_3 then zn_3 = zn_3 + 1; z_3[zn_3] = r.device_id .. _k2 .. r.uid end
    end
  end
  if un_0 > 0 then HDEL_M('u:iam_signed_device_uid_uidx', u_0) end
  if zn_1 > 0 then ZREM_M('i:iam_signed_active_device_idx', z_1) end
  if zn_2 > 0 then ZREM_M('i:iam_signed_active_uid_idx', z_2) end
  if zn_3 > 0 then ZREM_M('i:iam_signed_history_device_idx', z_3) end
end

local T_iam_uid = { t = 't:iam_uid', pk = 'id', s = 's:iam_uid' }

function T_iam_uid.pack(r)
  return r.name
end

function T_iam_uid.unpack(id_be8, raw)
  return { id = id_be8, name = raw }
end

local T_iam_user_mail = { t = 't:iam_user_mail', pk = 'mail_id', s = 's:iam_user_mail' }

function T_iam_user_mail.pack(r)
  return r.uid .. r.ts
end

function T_iam_user_mail.unpack(id_be8, raw)
  return { mail_id = id_be8, uid = ssub(raw, 1, 8), ts = ssub(raw, 9, 16) }
end

function T_iam_user_mail.idx_add(r)
  ZADD('i:iam_user_mail_uid_ts_idx', r.uid .. inv8(r.ts) .. inv8(r.mail_id))
end

function T_iam_user_mail.idx_del(r)
  ZREM('i:iam_user_mail_uid_ts_idx', r.uid .. inv8(r.ts) .. inv8(r.mail_id))
end

function T_iam_user_mail.idx_del_batch(row_li, skip_z)
  if #row_li == 0 then return end
  local z_0, zn_0, s_0 = {}, 0, (skip_z ~= 'i:iam_user_mail_uid_ts_idx')
  for i = 1, #row_li do
    local r = row_li[i]
    if s_0 then zn_0 = zn_0 + 1; z_0[zn_0] = r.uid .. inv8(r.ts) .. inv8(r.mail_id) end
  end
  if zn_0 > 0 then ZREM_M('i:iam_user_mail_uid_ts_idx', z_0) end
end

local T_mig = { t = 't:mig', pk = 'id', s = 's:mig' }

function T_mig.pack(r)
  return r.ts .. r.ver .. r.scope
end

function T_mig.unpack(id_be8, raw)
  return { id = id_be8, ts = ssub(raw, 1, 8), ver = ssub(raw, 9, 12), scope = ssub(raw, 13, 13) }
end

function T_mig.uk_mig_scope_ver_uidx(r)
  return r.scope .. r.ver
end

function T_mig.idx_add(r)
  HSET('u:mig_scope_ver_uidx', r.scope .. r.ver, r.id)
  ZADD('i:mig_scope_ver_uidx', r.scope .. inv4(r.ver) .. r.id)
end

local T_org = { t = 't:org', pk = 'id', s = 's:org' }

function T_org.pack(r)
  return r.owner_uid .. r.creator_uid .. var_enc(r.app) .. var_enc(r.customer) .. r.name
end

function T_org.unpack(id_be8, raw)
  local r = { id = id_be8, owner_uid = ssub(raw, 1, 8), creator_uid = ssub(raw, 9, 16) }
  local pos = 17
  r.app, pos = var_dec(raw, pos)
  r.customer, pos = var_dec(raw, pos)
  r.name = ssub(raw, pos)
  return r
end

function T_org.uk_org_customer(r)
  return lex_esc(r.app) .. r.customer
end

function T_org.idx_add(r)
  HSET('u:org_customer', lex_esc(r.app) .. r.customer, r.id)
  ZADD('i:org_owner', r.owner_uid .. r.id)
end

local T_org_db_request = { t = 't:org_db_request', pk = 'id', s = 's:org_db_request' }

function T_org_db_request.pack(r)
  return r.project_id .. r.request_id .. r.member_id .. r.origin .. r.ref_set .. r.ref_id .. var_enc(r.engine) .. r.name
end

function T_org_db_request.unpack(id_be8, raw)
  local r = { id = id_be8, project_id = ssub(raw, 1, 8), request_id = ssub(raw, 9, 16), member_id = ssub(raw, 17, 24), origin = ssub(raw, 25, 32), ref_set = ssub(raw, 33, 33), ref_id = ssub(raw, 34, 41) }
  local pos = 42
  r.engine, pos = var_dec(raw, pos)
  r.name = ssub(raw, pos)
  return r
end

function T_org_db_request.uk_org_db_request_key(r)
  return r.project_id .. r.request_id
end

function T_org_db_request.uk_org_db_request_name(r)
  return r.project_id .. lex_esc(r.engine) .. r.name
end

function T_org_db_request.idx_add(r)
  HSET('u:org_db_request_key', r.project_id .. r.request_id, r.id)
  ZADD('i:org_db_request_key', r.project_id .. r.request_id .. r.id)
  HSET('u:org_db_request_name', r.project_id .. lex_esc(r.engine) .. r.name, r.id)
end

local T_org_member = { t = 't:org_member', pk = 'id', s = 's:org_member' }

function T_org_member.pack(r)
  return r.org_id .. r.uid .. r.role
end

function T_org_member.unpack(id_be8, raw)
  return { id = id_be8, org_id = ssub(raw, 1, 8), uid = ssub(raw, 9, 16), role = ssub(raw, 17, 17) }
end

function T_org_member.uk_org_member_key(r)
  return r.org_id .. r.uid
end

function T_org_member.idx_add(r)
  HSET('u:org_member_key', r.org_id .. r.uid, r.id .. r.role)
  ZADD('i:org_member_key', r.org_id .. r.uid .. r.id)
  ZADD('i:org_member_uid', r.uid .. r.org_id .. r.id)
end

function T_org_member.idx_del(r)
  HDEL('u:org_member_key', r.org_id .. r.uid)
  ZREM('i:org_member_key', r.org_id .. r.uid .. r.id)
  ZREM('i:org_member_uid', r.uid .. r.org_id .. r.id)
end

function T_org_member.idx_del_batch(row_li, skip_z)
  if #row_li == 0 then return end
  local u_0, un_0 = {}, 0
  local z_0, zn_0, s_0 = {}, 0, (skip_z ~= 'i:org_member_key')
  local z_1, zn_1, s_1 = {}, 0, (skip_z ~= 'i:org_member_uid')
  for i = 1, #row_li do
    local r = row_li[i]
    un_0 = un_0 + 1; u_0[un_0] = r.org_id .. r.uid
    if s_0 then zn_0 = zn_0 + 1; z_0[zn_0] = r.org_id .. r.uid .. r.id end
    if s_1 then zn_1 = zn_1 + 1; z_1[zn_1] = r.uid .. r.org_id .. r.id end
  end
  if un_0 > 0 then HDEL_M('u:org_member_key', u_0) end
  if zn_0 > 0 then ZREM_M('i:org_member_key', z_0) end
  if zn_1 > 0 then ZREM_M('i:org_member_uid', z_1) end
end

local T_org_project = { t = 't:org_project', pk = 'id', s = 's:org_project' }

function T_org_project.pack(r)
  return r.org_id .. r.creator_uid .. opt_raw_enc(r.cap_minor) .. r.name
end

function T_org_project.unpack(id_be8, raw)
  local r = { id = id_be8, org_id = ssub(raw, 1, 8), creator_uid = ssub(raw, 9, 16) }
  local pos = 17
  r.cap_minor, pos = opt_fix_dec(raw, pos, 8)
  r.name = ssub(raw, pos)
  return r
end

function T_org_project.uk_org_project_name(r)
  return r.org_id .. r.name
end

function T_org_project.idx_add(r)
  HSET('u:org_project_name', r.org_id .. r.name, r.id)
  ZADD('i:org_project_org', r.org_id .. r.id)
end

local T_org_project_db = { t = 't:org_project_db', pk = 'id', s = 's:org_project_db' }

function T_org_project_db.pack(r)
  return tconcat({
    r.project_id,
    r.org_id,
    r.first_period,
    r.origin,
    r.db_id,
    r.ref_set,
    r.ref_id,
    opt_raw_enc(r.ticket_id),
    r.engine,
  })
end

function T_org_project_db.unpack(id_be8, raw)
  local r = { id = id_be8, project_id = ssub(raw, 1, 8), org_id = ssub(raw, 9, 16), first_period = ssub(raw, 17, 20), origin = ssub(raw, 21, 28), db_id = ssub(raw, 29, 36), ref_set = ssub(raw, 37, 37), ref_id = ssub(raw, 38, 45) }
  local pos = 46
  r.ticket_id, pos = opt_fix_dec(raw, pos, 8)
  r.engine = ssub(raw, pos)
  return r
end

function T_org_project_db.uk_org_project_db_resource(r)
  return r.origin .. lex_esc(r.engine) .. r.db_id
end

function T_org_project_db.uk_org_project_db_ticket(r)
  if r.ticket_id == nil then return nil end
  return r.ticket_id
end

function T_org_project_db.idx_add(r)
  HSET('u:org_project_db_resource', r.origin .. lex_esc(r.engine) .. r.db_id, r.id .. r.project_id)
  ZADD('i:org_project_db_project', r.project_id .. r.id)
  local uk_2 = T_org_project_db.uk_org_project_db_ticket(r)
  if uk_2 ~= nil then HSET('u:org_project_db_ticket', uk_2, r.id .. r.db_id) end
  ZADD('i:org_project_db_payer', r.org_id .. r.id)
end

local T_org_project_member = { t = 't:org_project_member', pk = 'id', s = 's:org_project_member' }

function T_org_project_member.pack(r)
  return r.project_id .. r.member_id .. r.role
end

function T_org_project_member.unpack(id_be8, raw)
  return { id = id_be8, project_id = ssub(raw, 1, 8), member_id = ssub(raw, 9, 16), role = ssub(raw, 17, 17) }
end

function T_org_project_member.uk_org_project_member_key(r)
  return r.project_id .. r.member_id
end

function T_org_project_member.idx_add(r)
  HSET('u:org_project_member_key', r.project_id .. r.member_id, r.id .. r.role)
  ZADD('i:org_project_member_by_member', r.member_id .. r.project_id .. r.id)
end

function T_org_project_member.idx_del(r)
  HDEL('u:org_project_member_key', r.project_id .. r.member_id)
  ZREM('i:org_project_member_by_member', r.member_id .. r.project_id .. r.id)
end

function T_org_project_member.idx_del_batch(row_li, skip_z)
  if #row_li == 0 then return end
  local u_0, un_0 = {}, 0
  local z_1, zn_1, s_1 = {}, 0, (skip_z ~= 'i:org_project_member_by_member')
  for i = 1, #row_li do
    local r = row_li[i]
    un_0 = un_0 + 1; u_0[un_0] = r.project_id .. r.member_id
    if s_1 then zn_1 = zn_1 + 1; z_1[zn_1] = r.member_id .. r.project_id .. r.id end
  end
  if un_0 > 0 then HDEL_M('u:org_project_member_key', u_0) end
  if zn_1 > 0 then ZREM_M('i:org_project_member_by_member', z_1) end
end

local T_report_month = { t = 't:report_month', pk = 'id', s = 's:report_month' }

function T_report_month.pack(r)
  return r.period .. r.statement_id .. r.end_ms .. r.cpu_us .. r.live_byte .. r.byte_day .. r.amount_minor .. r.currency
end

function T_report_month.unpack(id_be8, raw)
  return { id = id_be8, period = ssub(raw, 1, 4), statement_id = ssub(raw, 5, 12), end_ms = ssub(raw, 13, 20), cpu_us = ssub(raw, 21, 36), live_byte = ssub(raw, 37, 44), byte_day = ssub(raw, 45, 60), amount_minor = ssub(raw, 61, 76), currency = ssub(raw, 77) }
end

function T_report_month.uk_report_month_period(r)
  return r.period
end

function T_report_month.idx_add(r)
  HSET('u:report_month_period', r.period, r.id)
end

local T_report_owner = { t = 't:report_owner', pk = 'id', s = 's:report_owner' }

function T_report_owner.pack(r)
  return r.slot .. r.site_id .. r.org_id
end

function T_report_owner.unpack(id_be8, raw)
  return { id = id_be8, slot = ssub(raw, 1, 1), site_id = ssub(raw, 2, 9), org_id = ssub(raw, 10, 17) }
end

function T_report_owner.uk_report_owner_slot(r)
  return r.slot
end

function T_report_owner.idx_add(r)
  HSET('u:report_owner_slot', r.slot, r.id)
end

function T_audit_log.reserve(cmd)
  local id = next_pk(T_audit_log.s)
  if row_exists(T_audit_log, id) then error('duplicate audit key') end
  local action = row_intern_pk(T_audit_action, 'u:audit_action_val_uidx', T_audit_action.uk_audit_action_val_uidx, { val = cmd })
  return { id = id, action_id = action, dispatch = '\001', ts = now_be8(), val = '' }
end

reg_rw('audit_log_action_id', function(keys, args)
  local ins_1 = row_intern_pk(T_audit_action, 'u:audit_action_val_uidx', T_audit_action.uk_audit_action_val_uidx, { val = required(args[1]) })
  return ins_1
end)

reg_rw('audit_log_add', function(keys, args)
  local ins_1 = row_intern_pk(T_audit_action, 'u:audit_action_val_uidx', T_audit_action.uk_audit_action_val_uidx, { val = required(args[3]) })
  local cte_act_id = ins_1
  local ins_2 = { uid = required(args[1]), device_id = required(args[2]), action_id = cte_act_id, op_id = required(args[4]), site_id = ZERO8, org_id = ZERO8, project_id = ZERO8, ts = now_be8(), dispatch = '\000', ip = args[5], val = required(args[6]) }
  row_ins(T_audit_log, ins_2)
  return ins_2.id
end)

reg_ro('audit_log_by_action', function(keys, args)
  local has_cur = sbyte(args[2], 1) == 1
  local lim = be4_dec(args[3])
  if lim == 0 then return { {}, NULL } end
  if lim > 1000 then error('LIMIT exceeds max_limit') end
  local sub_1
  local u_act_3 = uidx_pk('u:audit_action_val_uidx', args[1])
  if u_act_3 then
    sub_1 = u_act_3
  end
  local pfx_4 = sub_1
  if pfx_4 == nil then return { {}, NULL } end
  local lo, hi = zbound(pfx_4, nil, nil)
  if lo == '+' or hi == '-' then return { {}, NULL } end
  if has_cur then
    local ck = pfx_4 .. inv8(args[4]) .. inv8(args[5])
    local cb = '(' .. ck
    if lo == '-' then lo = cb else
      local lp, cp = ssub(lo, 2), ssub(cb, 2)
      if cp > lp or (cp == lp and ssub(cb, 1, 1) == '(') then lo = cb end
    end
  end
  local res_6, rn_7, last_cur_8 = {}, 0, NULL
  local scanned_9 = 0
  local budget_10 = lim * 8
  if budget_10 < 4000 then budget_10 = 4000 end
  local batch_11 = lim + 1
  while true do
    local z_12 = ZRANGE('i:audit_log_action_ts_idx', lo, hi, 'BYLEX', 'LIMIT', 0, batch_11)
    local zn = #z_12
    if zn == 0 then break end
    scanned_9 = scanned_9 + zn
    local last_m = z_12[zn]
    for i = 1, #z_12 do
      z_12[i] = inv8_at(z_12[i], 17, 24)
    end
    local rows_13 = hmget_rows(T_audit_log, z_12)
    for i = 1, #rows_13 do
      local r0_14 = rows_13[i]
      local ok_15 = true
      if ok_15 then
        if rn_7 == lim then return { res_6, last_cur_8 } end
        rn_7 = rn_7 + 1
        res_6[rn_7] = { r0_14.id, r0_14.uid, r0_14.device_id, r0_14.action_id, (args[1] or NULL), r0_14.op_id, r0_14.ts, inet_out(r0_14.ip), r0_14.val, r0_14.dispatch, r0_14.org_id, r0_14.project_id, r0_14.site_id }
        last_cur_8 = { r0_14.ts, r0_14.id }
      end
    end
    if zn < batch_11 then return { res_6, NULL } end
    lo = '(' .. last_m
    if scanned_9 >= budget_10 then
      return { res_6, { inv8_at(last_m, 9, 16), inv8_at(last_m, 17, 24) } }
    end
    batch_11 = lim * 2
    if batch_11 < 64 then batch_11 = 64 elseif batch_11 > 512 then batch_11 = 512 end
  end
  return { res_6, NULL }
end)

reg_ro('audit_log_by_device', function(keys, args)
  local has_cur = sbyte(args[2], 1) == 1
  local lim = be4_dec(args[3])
  if lim == 0 then return { {}, NULL } end
  if lim > 1000 then error('LIMIT exceeds max_limit') end
  local pfx_1 = args[1]
  if pfx_1 == nil then return { {}, NULL } end
  local lo, hi = zbound(pfx_1, nil, nil)
  if lo == '+' or hi == '-' then return { {}, NULL } end
  if has_cur then
    local ck = pfx_1 .. inv8(args[4]) .. inv8(args[5])
    local cb = '(' .. ck
    if lo == '-' then lo = cb else
      local lp, cp = ssub(lo, 2), ssub(cb, 2)
      if cp > lp or (cp == lp and ssub(cb, 1, 1) == '(') then lo = cb end
    end
  end
  local res_3, rn_4, last_cur_5 = {}, 0, NULL
  local scanned_6 = 0
  local budget_7 = lim * 8
  if budget_7 < 4000 then budget_7 = 4000 end
  local batch_8 = lim + 1
  while true do
    local z_9 = ZRANGE('i:audit_log_device_ts_idx', lo, hi, 'BYLEX', 'LIMIT', 0, batch_8)
    local zn = #z_9
    if zn == 0 then break end
    scanned_6 = scanned_6 + zn
    local last_m = z_9[zn]
    for i = 1, #z_9 do
      z_9[i] = inv8_at(z_9[i], 17, 24)
    end
    local rows_10 = hmget_rows(T_audit_log, z_9)
    local fks_12, fn_13 = {}, 0
    for i = 1, #rows_10 do
      local r0_11 = rows_10[i]
      fn_13 = fn_13 + 1; fks_12[fn_13] = r0_11.action_id
    end
    local jmap_14 = hmget_map(T_audit_action, fks_12)
    for i = 1, #rows_10 do
      local r0_11 = rows_10[i]
      local ok_15 = true
      local jr_0_16
      if ok_15 then
        jr_0_16 = jmap_14[r0_11.action_id]
        if not jr_0_16 then ok_15 = false end
      end
      if ok_15 then
        if rn_4 == lim then return { res_3, last_cur_5 } end
        rn_4 = rn_4 + 1
        res_3[rn_4] = { r0_11.id, r0_11.uid, r0_11.device_id, r0_11.action_id, jr_0_16.val, r0_11.op_id, r0_11.ts, inet_out(r0_11.ip), r0_11.val, r0_11.dispatch, r0_11.org_id, r0_11.project_id, r0_11.site_id }
        last_cur_5 = { r0_11.ts, r0_11.id }
      end
    end
    if zn < batch_8 then return { res_3, NULL } end
    lo = '(' .. last_m
    if scanned_6 >= budget_7 then
      return { res_3, { inv8_at(last_m, 9, 16), inv8_at(last_m, 17, 24) } }
    end
    batch_8 = lim * 2
    if batch_8 < 64 then batch_8 = 64 elseif batch_8 > 512 then batch_8 = 512 end
  end
  return { res_3, NULL }
end)

reg_ro('audit_log_by_ip', function(keys, args)
  local has_cur = sbyte(args[2], 1) == 1
  local lim = be4_dec(args[3])
  if lim == 0 then return { {}, NULL } end
  if lim > 1000 then error('LIMIT exceeds max_limit') end
  local key_1 = args[1]
  local pfx_2 = ((key_1 ~= nil and key_1 ~= '') and ('\000' .. lex_esc(key_1)) or nil)
  if pfx_2 == nil then return { {}, NULL } end
  local lo, hi = zbound(pfx_2, nil, nil)
  if lo == '+' or hi == '-' then return { {}, NULL } end
  if has_cur then
    local ck = pfx_2 .. inv8(args[4]) .. inv8(args[5])
    local cb = '(' .. ck
    if lo == '-' then lo = cb else
      local lp, cp = ssub(lo, 2), ssub(cb, 2)
      if cp > lp or (cp == lp and ssub(cb, 1, 1) == '(') then lo = cb end
    end
  end
  local res_4, rn_5, last_cur_6 = {}, 0, NULL
  local scanned_7 = 0
  local budget_8 = lim * 8
  if budget_8 < 4000 then budget_8 = 4000 end
  local batch_9 = lim + 1
  while true do
    local z_10 = ZRANGE('i:audit_log_ip_ts_idx', lo, hi, 'BYLEX', 'LIMIT', 0, batch_9)
    local zn = #z_10
    if zn == 0 then break end
    scanned_7 = scanned_7 + zn
    local last_m = z_10[zn]
    for i = 1, #z_10 do
      z_10[i] = inv8_at(z_10[i], -8, -1)
    end
    local rows_11 = hmget_rows(T_audit_log, z_10)
    local fks_13, fn_14 = {}, 0
    for i = 1, #rows_11 do
      local r0_12 = rows_11[i]
      fn_14 = fn_14 + 1; fks_13[fn_14] = r0_12.action_id
    end
    local jmap_15 = hmget_map(T_audit_action, fks_13)
    for i = 1, #rows_11 do
      local r0_12 = rows_11[i]
      local ok_16 = true
      local jr_0_17
      if ok_16 then
        jr_0_17 = jmap_15[r0_12.action_id]
        if not jr_0_17 then ok_16 = false end
      end
      if ok_16 then
        if rn_5 == lim then return { res_4, last_cur_6 } end
        rn_5 = rn_5 + 1
        res_4[rn_5] = { r0_12.id, r0_12.uid, r0_12.device_id, r0_12.action_id, jr_0_17.val, r0_12.op_id, r0_12.ts, inet_out(r0_12.ip), r0_12.val, r0_12.dispatch, r0_12.org_id, r0_12.project_id, r0_12.site_id }
        last_cur_6 = { r0_12.ts, r0_12.id }
      end
    end
    if zn < batch_9 then return { res_4, NULL } end
    lo = '(' .. last_m
    if scanned_7 >= budget_8 then
      return { res_4, { inv8_at(last_m, -16, -9), inv8_at(last_m, -8, -1) } }
    end
    batch_9 = lim * 2
    if batch_9 < 64 then batch_9 = 64 elseif batch_9 > 512 then batch_9 = 512 end
  end
  return { res_4, NULL }
end)

reg_ro('audit_log_by_op', function(keys, args)
  local has_cur = sbyte(args[2], 1) == 1
  local lim = be4_dec(args[3])
  if lim == 0 then return { {}, NULL } end
  if lim > 1000 then error('LIMIT exceeds max_limit') end
  local pfx_1 = args[1]
  if pfx_1 == nil then return { {}, NULL } end
  local lo, hi = zbound(pfx_1, nil, nil)
  if lo == '+' or hi == '-' then return { {}, NULL } end
  if has_cur then
    local ck = pfx_1 .. inv8(args[4]) .. inv8(args[5])
    local cb = '(' .. ck
    if lo == '-' then lo = cb else
      local lp, cp = ssub(lo, 2), ssub(cb, 2)
      if cp > lp or (cp == lp and ssub(cb, 1, 1) == '(') then lo = cb end
    end
  end
  local res_3, rn_4, last_cur_5 = {}, 0, NULL
  local scanned_6 = 0
  local budget_7 = lim * 8
  if budget_7 < 4000 then budget_7 = 4000 end
  local batch_8 = lim + 1
  while true do
    local z_9 = ZRANGE('i:audit_log_op_ts_idx', lo, hi, 'BYLEX', 'LIMIT', 0, batch_8)
    local zn = #z_9
    if zn == 0 then break end
    scanned_6 = scanned_6 + zn
    local last_m = z_9[zn]
    for i = 1, #z_9 do
      z_9[i] = inv8_at(z_9[i], 17, 24)
    end
    local rows_10 = hmget_rows(T_audit_log, z_9)
    local fks_12, fn_13 = {}, 0
    for i = 1, #rows_10 do
      local r0_11 = rows_10[i]
      fn_13 = fn_13 + 1; fks_12[fn_13] = r0_11.action_id
    end
    local jmap_14 = hmget_map(T_audit_action, fks_12)
    for i = 1, #rows_10 do
      local r0_11 = rows_10[i]
      local ok_15 = true
      local jr_0_16
      if ok_15 then
        jr_0_16 = jmap_14[r0_11.action_id]
        if not jr_0_16 then ok_15 = false end
      end
      if ok_15 then
        if rn_4 == lim then return { res_3, last_cur_5 } end
        rn_4 = rn_4 + 1
        res_3[rn_4] = { r0_11.id, r0_11.uid, r0_11.device_id, r0_11.action_id, jr_0_16.val, r0_11.op_id, r0_11.ts, inet_out(r0_11.ip), r0_11.val, r0_11.dispatch, r0_11.org_id, r0_11.project_id, r0_11.site_id }
        last_cur_5 = { r0_11.ts, r0_11.id }
      end
    end
    if zn < batch_8 then return { res_3, NULL } end
    lo = '(' .. last_m
    if scanned_6 >= budget_7 then
      return { res_3, { inv8_at(last_m, 9, 16), inv8_at(last_m, 17, 24) } }
    end
    batch_8 = lim * 2
    if batch_8 < 64 then batch_8 = 64 elseif batch_8 > 512 then batch_8 = 512 end
  end
  return { res_3, NULL }
end)

reg_ro('audit_log_by_uid', function(keys, args)
  local has_cur = sbyte(args[2], 1) == 1
  local lim = be4_dec(args[3])
  if lim == 0 then return { {}, NULL } end
  if lim > 1000 then error('LIMIT exceeds max_limit') end
  local pfx_1 = args[1]
  if pfx_1 == nil then return { {}, NULL } end
  local lo, hi = zbound(pfx_1, nil, nil)
  if lo == '+' or hi == '-' then return { {}, NULL } end
  if has_cur then
    local ck = pfx_1 .. inv8(args[4]) .. inv8(args[5])
    local cb = '(' .. ck
    if lo == '-' then lo = cb else
      local lp, cp = ssub(lo, 2), ssub(cb, 2)
      if cp > lp or (cp == lp and ssub(cb, 1, 1) == '(') then lo = cb end
    end
  end
  local res_3, rn_4, last_cur_5 = {}, 0, NULL
  local scanned_6 = 0
  local budget_7 = lim * 8
  if budget_7 < 4000 then budget_7 = 4000 end
  local batch_8 = lim + 1
  while true do
    local z_9 = ZRANGE('i:audit_log_uid_ts_idx', lo, hi, 'BYLEX', 'LIMIT', 0, batch_8)
    local zn = #z_9
    if zn == 0 then break end
    scanned_6 = scanned_6 + zn
    local last_m = z_9[zn]
    for i = 1, #z_9 do
      z_9[i] = inv8_at(z_9[i], 17, 24)
    end
    local rows_10 = hmget_rows(T_audit_log, z_9)
    local fks_12, fn_13 = {}, 0
    for i = 1, #rows_10 do
      local r0_11 = rows_10[i]
      fn_13 = fn_13 + 1; fks_12[fn_13] = r0_11.action_id
    end
    local jmap_14 = hmget_map(T_audit_action, fks_12)
    for i = 1, #rows_10 do
      local r0_11 = rows_10[i]
      local ok_15 = true
      local jr_0_16
      if ok_15 then
        jr_0_16 = jmap_14[r0_11.action_id]
        if not jr_0_16 then ok_15 = false end
      end
      if ok_15 then
        if rn_4 == lim then return { res_3, last_cur_5 } end
        rn_4 = rn_4 + 1
        res_3[rn_4] = { r0_11.id, r0_11.uid, r0_11.device_id, r0_11.action_id, jr_0_16.val, r0_11.op_id, r0_11.ts, inet_out(r0_11.ip), r0_11.val, r0_11.dispatch, r0_11.org_id, r0_11.project_id, r0_11.site_id }
        last_cur_5 = { r0_11.ts, r0_11.id }
      end
    end
    if zn < batch_8 then return { res_3, NULL } end
    lo = '(' .. last_m
    if scanned_6 >= budget_7 then
      return { res_3, { inv8_at(last_m, 9, 16), inv8_at(last_m, 17, 24) } }
    end
    batch_8 = lim * 2
    if batch_8 < 64 then batch_8 = 64 elseif batch_8 > 512 then batch_8 = 512 end
  end
  return { res_3, NULL }
end)

reg_rw('audit_log_purge_before', function(keys, args)
  local limit_1 = be8_i64_dec(args[2], 1000)
  local cte_r = 0
  if limit_1 > 0 then
    local key_2 = args[1]
    local z_3 = (key_2 ~= nil and zscan('i:audit_log_ts_idx', '', nil, '(' .. key_2, limit_1) or {})
    local del_3 = 0
    if #z_3 > 0 then
      local pk_3 = {}
      for i = 1, #z_3 do pk_3[i] = ssub(z_3[i], 9, 16) end
      ZREM_M('i:audit_log_ts_idx', z_3)
      del_3 = zdel_batch(T_audit_log, pk_3, nil, 'i:audit_log_ts_idx')
    end
    cte_r = del_3
  end
  return be8(cte_r)
end)

function T_audit_log.fx_add_apply(keys, args)
  if not ((args[1] ~= nil and args[2] ~= nil and (args[1] ~= args[2]))) then return nil end
  if not ((args[3] ~= nil and args[4] ~= nil and (int_cmp(args[3], args[4]) <= 0))) then return nil end
  if not ((args[4] ~= nil and args[5] ~= nil and (int_cmp(args[4], args[5]) < 0))) then return nil end
  local key_1 = args[1]
  local key_2 = args[2]
  local pfx_3 = ((key_1 ~= nil and key_2 ~= nil) and (key_1 .. key_2) or nil)
  local key_4 = args[3]
  if not ((not (((key_4 ~= nil and pfx_3 and zscan('i:fx_pair_time', pfx_3, nil, lex_le(pfx_3 .. inv8(key_4)), 1) or {})[1] ~= nil)))) then return nil end
  if not ((args[6] ~= nil and (int_cmp(args[6], '\000\000\000\000\000\000\000\000\000\000\000\000\000\000\000\000') > 0))) then return nil end
  if not ((args[7] ~= nil and (args[7] ~= ''))) then return nil end
  local ex_5 = false
  local r_fx_currency_6 = row_get(T_fx_currency, args[1])
  if r_fx_currency_6 then
    if (r_fx_currency_6.enabled == '\001') then
      ex_5 = true
    end
  end
  if not (ex_5) then return nil end
  local ex_7 = false
  local r_fx_currency_8 = row_get(T_fx_currency, args[2])
  if r_fx_currency_8 then
    if (r_fx_currency_8.enabled == '\001') then
      ex_7 = true
    end
  end
  if not (ex_7) then return nil end
  local cte_ok_base_id = args[1]
  local ins_9 = row_ins_nx(T_fx_rate, 'u:fx_pair_time', T_fx_rate.uk_fx_pair_time, { rate_e12 = required(args[6]), base_id = required(cte_ok_base_id), quote_id = required(args[2]), valid_ms = required(args[4]), expires_ms = required(args[5]), source_ref = required(args[7]) })
  if not ins_9 then return nil end
  return ins_9.id
end

reg_rw('fx_add', function(keys, args)
  if #args ~= 7 or #args[1] ~= 8 or #args[2] ~= 8 or #args[3] ~= 8 or #args[4] ~= 8 or #args[5] ~= 8 or #args[6] ~= 16 then error('invalid command arguments') end
  local event = T_audit_log.reserve('fx_add')
  local result = T_audit_log.fx_add_apply(keys, args)
  if type(result) == 'table' and result.err then return result end
  if not result then return result end
  event.uid, event.op_id, event.device_id = ZERO8, ZERO8, ZERO8
  event.org_id, event.project_id, event.site_id = ZERO8, ZERO8, ZERO8
  row_ins(T_audit_log, event)
  return result
end)

reg_ro('fx_at', function(keys, args)
  local sub_2
  local key_4 = args[1]
  local key_5 = args[2]
  local pfx_6 = ((key_4 ~= nil and key_5 ~= nil) and (key_4 .. key_5) or nil)
  local key_7 = args[3]
  local z_8 = (key_7 ~= nil and pfx_6 and zscan('i:fx_pair_time', pfx_6, '[' .. pfx_6 .. inv8(key_7), nil, 1) or {})
  for i = 1, #z_8 do
    local zm_9 = z_8[i]
    sub_2 = ssub(zm_9, -8, -1)
  end
  local r_r_1 = row_get(T_fx_rate, sub_2)
  if r_r_1 then
    if (args[3] ~= nil and (int_cmp(r_r_1.expires_ms, args[3]) > 0)) then
      local ex_10 = false
      local r_fx_currency_11 = row_get(T_fx_currency, args[1])
      if r_fx_currency_11 then
        if (r_fx_currency_11.enabled == '\001') then
          ex_10 = true
        end
      end
      if ex_10 then
        local ex_12 = false
        local r_fx_currency_13 = row_get(T_fx_currency, args[2])
        if r_fx_currency_13 then
          if (r_fx_currency_13.enabled == '\001') then
            ex_12 = true
          end
        end
        if ex_12 then
          return { { r_r_1.id, r_r_1.rate_e12, r_r_1.expires_ms, r_r_1.source_ref } }
        end
      end
    end
  end
  return {}
end)

function T_audit_log.fx_currency_disable_apply(keys, args)
  local cte_r = 0
  local r_fx_currency_1 = row_get(T_fx_currency, args[1])
  if r_fx_currency_1 then
    if (r_fx_currency_1.enabled == '\001') then
      local upd_2 = '\000'
      r_fx_currency_1.enabled = upd_2
      row_save(T_fx_currency, r_fx_currency_1)
      cte_r = cte_r + 1
    end
  end
  return (cte_r > 0)
end

reg_rw('fx_currency_disable', function(keys, args)
  if #args ~= 1 or #args[1] ~= 8 then error('invalid command arguments') end
  local event = T_audit_log.reserve('fx_currency_disable')
  local result = T_audit_log.fx_currency_disable_apply(keys, args)
  if type(result) == 'table' and result.err then return result end
  if not result then return result end
  event.uid, event.op_id, event.device_id = ZERO8, ZERO8, ZERO8
  event.org_id, event.project_id, event.site_id = ZERO8, ZERO8, ZERO8
  row_ins(T_audit_log, event)
  return result
end)

function T_audit_log.fx_currency_enable_apply(keys, args)
  local cte_r = 0
  local r_fx_currency_1 = row_get(T_fx_currency, args[1])
  if r_fx_currency_1 then
    if (r_fx_currency_1.enabled == '\000') then
      local upd_2 = '\001'
      r_fx_currency_1.enabled = upd_2
      row_save(T_fx_currency, r_fx_currency_1)
      cte_r = cte_r + 1
    end
  end
  return (cte_r > 0)
end

reg_rw('fx_currency_enable', function(keys, args)
  if #args ~= 1 or #args[1] ~= 8 then error('invalid command arguments') end
  local event = T_audit_log.reserve('fx_currency_enable')
  local result = T_audit_log.fx_currency_enable_apply(keys, args)
  if type(result) == 'table' and result.err then return result end
  if not result then return result end
  event.uid, event.op_id, event.device_id = ZERO8, ZERO8, ZERO8
  event.org_id, event.project_id, event.site_id = ZERO8, ZERO8, ZERO8
  row_ins(T_audit_log, event)
  return result
end)

reg_ro('fx_currency_get', function(keys, args)
  local r_c_3 = uidx_get(T_fx_currency, 'u:fx_currency_code', args[1])
  if r_c_3 then
    return { { r_c_3.id, r_c_3.minor_digits, r_c_3.enabled } }
  end
  return {}
end)

reg_ro('fx_currency_li', function(keys, args)
  local pks_2 = pk_scan('pk:fx_currency', true, 1001)
  if #pks_2 == 0 then return {} end
  if #pks_2 > 1000 then error('result exceeds max_limit') end
  local pks_3, raws_4 = hmget_raw('t:fx_currency', pks_2)
  local res_6 = {}
  local rn_7 = 0
  for i = 1, #raws_4 do
    local raw_5 = raws_4[i]
    rn_7 = rn_7 + 1; res_6[rn_7] = { pks_3[i], ssub(raw_5, 3), ssub(raw_5, 1, 1), ssub(raw_5, 2, 2) }
  end
  return res_6
end)

reg_rw('fx_currency_seed', function(keys, args)
  local ins_1 = { id = ONE8, minor_digits = '\002', enabled = '\001', code = 'USD' }
  if row_conflict(T_fx_currency, nil, nil, ins_1) then
    ins_1 = nil
  else
    if HEXISTS('u:fx_currency_code', T_fx_currency.uk_fx_currency_code(ins_1)) == 1 then return redis.error_reply('ERR unique violation: fx_currency_code') end
    row_ins(T_fx_currency, ins_1)
  end
  local ins_2 = { id = '\000\000\000\000\000\000\000\002', minor_digits = '\002', enabled = '\000', code = 'CNY' }
  if row_conflict(T_fx_currency, nil, nil, ins_2) then
    ins_2 = nil
  else
    if HEXISTS('u:fx_currency_code', T_fx_currency.uk_fx_currency_code(ins_2)) == 1 then return redis.error_reply('ERR unique violation: fx_currency_code') end
    row_ins(T_fx_currency, ins_2)
  end
  local ins_3 = { id = '\000\000\000\000\000\000\000\003', minor_digits = '\002', enabled = '\000', code = 'EUR' }
  if row_conflict(T_fx_currency, nil, nil, ins_3) then
    ins_3 = nil
  else
    if HEXISTS('u:fx_currency_code', T_fx_currency.uk_fx_currency_code(ins_3)) == 1 then return redis.error_reply('ERR unique violation: fx_currency_code') end
    row_ins(T_fx_currency, ins_3)
  end
  local ins_4 = { id = '\000\000\000\000\000\000\000\004', minor_digits = '\002', enabled = '\000', code = 'GBP' }
  if row_conflict(T_fx_currency, nil, nil, ins_4) then
    ins_4 = nil
  else
    if HEXISTS('u:fx_currency_code', T_fx_currency.uk_fx_currency_code(ins_4)) == 1 then return redis.error_reply('ERR unique violation: fx_currency_code') end
    row_ins(T_fx_currency, ins_4)
  end
  local ins_5 = { id = '\000\000\000\000\000\000\000\005', minor_digits = '\000', enabled = '\000', code = 'JPY' }
  if row_conflict(T_fx_currency, nil, nil, ins_5) then
    ins_5 = nil
  else
    if HEXISTS('u:fx_currency_code', T_fx_currency.uk_fx_currency_code(ins_5)) == 1 then return redis.error_reply('ERR unique violation: fx_currency_code') end
    row_ins(T_fx_currency, ins_5)
  end
  local ins_6 = { id = '\000\000\000\000\000\000\000\006', minor_digits = '\002', enabled = '\000', code = 'HKD' }
  if row_conflict(T_fx_currency, nil, nil, ins_6) then
    ins_6 = nil
  else
    if HEXISTS('u:fx_currency_code', T_fx_currency.uk_fx_currency_code(ins_6)) == 1 then return redis.error_reply('ERR unique violation: fx_currency_code') end
    row_ins(T_fx_currency, ins_6)
  end
  local ins_7 = { id = '\000\000\000\000\000\000\000\007', minor_digits = '\002', enabled = '\000', code = 'SGD' }
  if row_conflict(T_fx_currency, nil, nil, ins_7) then
    ins_7 = nil
  else
    if HEXISTS('u:fx_currency_code', T_fx_currency.uk_fx_currency_code(ins_7)) == 1 then return redis.error_reply('ERR unique violation: fx_currency_code') end
    row_ins(T_fx_currency, ins_7)
  end
  local ins_8 = { id = '\000\000\000\000\000\000\000\008', minor_digits = '\002', enabled = '\000', code = 'CAD' }
  if row_conflict(T_fx_currency, nil, nil, ins_8) then
    ins_8 = nil
  else
    if HEXISTS('u:fx_currency_code', T_fx_currency.uk_fx_currency_code(ins_8)) == 1 then return redis.error_reply('ERR unique violation: fx_currency_code') end
    row_ins(T_fx_currency, ins_8)
  end
  local ins_9 = { id = '\000\000\000\000\000\000\000\009', minor_digits = '\002', enabled = '\000', code = 'AUD' }
  if row_conflict(T_fx_currency, nil, nil, ins_9) then
    ins_9 = nil
  else
    if HEXISTS('u:fx_currency_code', T_fx_currency.uk_fx_currency_code(ins_9)) == 1 then return redis.error_reply('ERR unique violation: fx_currency_code') end
    row_ins(T_fx_currency, ins_9)
  end
  local ins_10 = { id = '\000\000\000\000\000\000\000\010', minor_digits = '\002', enabled = '\000', code = 'CHF' }
  if row_conflict(T_fx_currency, nil, nil, ins_10) then
    ins_10 = nil
  else
    if HEXISTS('u:fx_currency_code', T_fx_currency.uk_fx_currency_code(ins_10)) == 1 then return redis.error_reply('ERR unique violation: fx_currency_code') end
    row_ins(T_fx_currency, ins_10)
  end
  local ins_11 = { id = '\000\000\000\000\000\000\000\011', minor_digits = '\000', enabled = '\000', code = 'KRW' }
  if row_conflict(T_fx_currency, nil, nil, ins_11) then
    ins_11 = nil
  else
    if HEXISTS('u:fx_currency_code', T_fx_currency.uk_fx_currency_code(ins_11)) == 1 then return redis.error_reply('ERR unique violation: fx_currency_code') end
    row_ins(T_fx_currency, ins_11)
  end
  local ins_12 = { id = '\000\000\000\000\000\000\000\012', minor_digits = '\002', enabled = '\000', code = 'INR' }
  if row_conflict(T_fx_currency, nil, nil, ins_12) then
    ins_12 = nil
  else
    if HEXISTS('u:fx_currency_code', T_fx_currency.uk_fx_currency_code(ins_12)) == 1 then return redis.error_reply('ERR unique violation: fx_currency_code') end
    row_ins(T_fx_currency, ins_12)
  end
  if not ins_12 then return end
  return
end)

reg_ro('fx_get', function(keys, args)
  local r_r_2 = row_get(T_fx_rate, args[1])
  if r_r_2 then
    return { { r_r_2.base_id, r_r_2.quote_id, r_r_2.valid_ms, r_r_2.expires_ms, r_r_2.rate_e12, r_r_2.source_ref } }
  end
  return {}
end)

reg_ro('fx_history', function(keys, args)
  local key_2 = args[1]
  local key_3 = args[2]
  local pfx_4 = ((key_2 ~= nil and key_3 ~= nil) and (key_2 .. key_3) or nil)
  local key_5 = args[3]
  local z_6 = (key_5 ~= nil and pfx_4 and zscan('i:fx_pair_time', pfx_4, lex_gt(pfx_4 .. inv8(key_5)), nil, 50) or {})
  if #z_6 == 0 then return {} end
  for i = 1, #z_6 do
    z_6[i] = ssub(z_6[i], -8, -1)
  end
  local pks_7, raws_8 = hmget_raw('t:fx_rate', z_6)
  local res_10 = {}
  local rn_11 = 0
  for i = 1, #raws_8 do
    local raw_9 = raws_8[i]
    rn_11 = rn_11 + 1; res_10[rn_11] = { pks_7[i], ssub(raw_9, 33, 40), ssub(raw_9, 41, 48), ssub(raw_9, 1, 16), ssub(raw_9, 49) }
  end
  return res_10
end)

reg_ro('iam_admin_li', function(keys, args)
  local z_2 = zscan('i:iam_admin_role_uid_idx', '', nil, nil, 1001)
  if #z_2 > 1000 then error('result exceeds max_limit') end
  for i = 1, #z_2 do
    local zm_1 = z_2[i]
    z_2[i] = { ssub(zm_1, 2, 9), ssub(zm_1, -16, -9), ssub(zm_1, -8, -1), inv1_at(zm_1, 1) }
  end
  return z_2
end)

function T_audit_log.iam_admin_rm_apply(keys, args)
  local cte_r = row_del(T_iam_admin, args[1])
  return (cte_r > 0)
end

reg_rw('iam_admin_rm', function(keys, args)
  if #args ~= 1 or #args[1] ~= 8 then error('invalid command arguments') end
  local event = T_audit_log.reserve('iam_admin_rm')
  local result = T_audit_log.iam_admin_rm_apply(keys, args)
  if type(result) == 'table' and result.err then return result end
  if not result then return result end
  event.uid, event.op_id, event.device_id = args[1], ZERO8, ZERO8
  event.org_id, event.project_id, event.site_id = ZERO8, ZERO8, ZERO8
  row_ins(T_audit_log, event)
  return result
end)

reg_ro('iam_admin_role', function(keys, args)
  local pk_3 = args[1]
  local raw_2 = (pk_3 ~= nil) and HGET('t:iam_admin', pk_3) or nil
  if raw_2 then
    local v_a_4 = ssub(raw_2, 17, 17)
    return v_a_4
  end
  return nil
end)

function T_audit_log.iam_admin_set_apply(keys, args)
  local ins_1 = { uid = required(args[1]), op_id = required(args[2]), ts = now_be8(), role = required(args[3]) }
  local hit_id_1, cur_1 = row_hit_get(T_iam_admin, nil, nil, ins_1)
  if hit_id_1 then
    local upd_2 = ins_1.op_id
    local upd_3 = ins_1.ts
    local upd_4 = ins_1.role
    local oz_0_7 = inv1(cur_1.role) .. cur_1.uid .. cur_1.op_id .. cur_1.ts
    cur_1.op_id = upd_2
    cur_1.ts = upd_3
    cur_1.role = upd_4
    local nz_0_8 = inv1(cur_1.role) .. cur_1.uid .. cur_1.op_id .. cur_1.ts
    row_save(T_iam_admin, cur_1)
    if oz_0_7 ~= nz_0_8 then
      if oz_0_7 ~= nil then ZREM('i:iam_admin_role_uid_idx', oz_0_7) end
      if nz_0_8 ~= nil then ZADD('i:iam_admin_role_uid_idx', nz_0_8) end
    end
  else
    row_ins(T_iam_admin, ins_1)
  end
  return
end

reg_rw('iam_admin_set', function(keys, args)
  if #args ~= 3 or #args[1] ~= 8 or #args[2] ~= 8 or #args[3] ~= 1 then error('invalid command arguments') end
  local event = T_audit_log.reserve('iam_admin_set')
  local result = T_audit_log.iam_admin_set_apply(keys, args)
  if type(result) == 'table' and result.err then return result end
  event.uid, event.op_id, event.device_id = args[1], args[2], ZERO8
  event.org_id, event.project_id, event.site_id = ZERO8, ZERO8, ZERO8
  row_ins(T_audit_log, event)
  return result
end)

reg_ro('iam_agent_get', function(keys, args)
  local pk_3 = args[1]
  local raw_2 = (pk_3 ~= nil) and HGET('t:iam_agent', pk_3) or nil
  if raw_2 then
    local v_a_4 = ssub(raw_2, 17)
    return v_a_4
  end
  return nil
end)

reg_ro('iam_agent_id_by_hash', function(keys, args)
  local u_a_1 = uidx_pk('u:iam_agent_hash_uidx', args[1])
  if u_a_1 then
    return u_a_1
  end
  return nil
end)

function T_audit_log.iam_agent_intern_apply(keys, args)
  local ins_1 = row_intern_pk(T_iam_agent, 'u:iam_agent_hash_uidx', T_iam_agent.uk_iam_agent_hash_uidx, { hash = required(args[1]), val = required(args[2]) })
  return ins_1
end

reg_rw('iam_agent_intern', function(keys, args)
  if #args ~= 2 or #args[1] ~= 16 then error('invalid command arguments') end
  local event = T_audit_log.reserve('iam_agent_intern')
  local result = T_audit_log.iam_agent_intern_apply(keys, args)
  if type(result) == 'table' and result.err then return result end
  if not result then return result end
  event.uid, event.op_id, event.device_id = ZERO8, ZERO8, ZERO8
  event.org_id, event.project_id, event.site_id = ZERO8, ZERO8, ZERO8
  row_ins(T_audit_log, event)
  return result
end)

function T_audit_log.iam_device_add_apply(keys, args)
  local ins_1 = { agent_id = required(args[1]), token = required(args[2]) }
  if HEXISTS('u:iam_device_token_uidx', T_iam_device.uk_iam_device_token_uidx(ins_1)) == 1 then return redis.error_reply('ERR unique violation: iam_device_token_uidx') end
  row_ins(T_iam_device, ins_1)
  return ins_1.id
end

reg_rw('iam_device_add', function(keys, args)
  if #args ~= 2 or #args[1] ~= 8 then error('invalid command arguments') end
  local event = T_audit_log.reserve('iam_device_add')
  local result = T_audit_log.iam_device_add_apply(keys, args)
  if type(result) == 'table' and result.err then return result end
  if not result then return result end
  event.uid, event.op_id, event.device_id = ZERO8, ZERO8, result
  event.org_id, event.project_id, event.site_id = ZERO8, ZERO8, ZERO8
  row_ins(T_audit_log, event)
  return result
end)

reg_ro('iam_device_by_token', function(keys, args)
  local u_d_2 = uidx_pk('u:iam_device_token_uidx', args[1])
  if u_d_2 then
    return { { ssub(u_d_2, 1, 8), ssub(u_d_2, 9, 16) } }
  end
  return {}
end)

function T_audit_log.iam_device_rm_apply(keys, args)
  local keys_1, rows_1, nk_1 = {}, {}, 0
  local z_2 = zscan('i:iam_signed_active_device_idx', args[1])
  for i = 1, #z_2 do
    local zm_3 = z_2[i]
    local r_iam_signed_4 = row_get(T_iam_signed, inv8_at(zm_3, 17, 24))
    if r_iam_signed_4 then
      if row_exists(T_iam_device, args[1]) then
        nk_1 = nk_1 + 1; keys_1[nk_1] = r_iam_signed_4.id; rows_1[nk_1] = r_iam_signed_4
      end
    end
  end
  local z_5 = zscan('i:iam_signed_history_device_idx', args[1])
  for i = 1, #z_5 do
    local zm_6 = z_5[i]
    local r_iam_signed_7 = row_get(T_iam_signed, inv8_at(zm_6, 9, 16))
    if r_iam_signed_7 then
      if row_exists(T_iam_device, args[1]) then
        nk_1 = nk_1 + 1; keys_1[nk_1] = r_iam_signed_7.id; rows_1[nk_1] = r_iam_signed_7
      end
    end
  end
  zdel_batch(T_iam_signed, keys_1, rows_1)
  local cte_r = row_del(T_iam_device, args[1])
  return (cte_r > 0)
end

reg_rw('iam_device_rm', function(keys, args)
  if #args ~= 1 or #args[1] ~= 8 then error('invalid command arguments') end
  local event = T_audit_log.reserve('iam_device_rm')
  local result = T_audit_log.iam_device_rm_apply(keys, args)
  if type(result) == 'table' and result.err then return result end
  if not result then return result end
  event.uid, event.op_id, event.device_id = ZERO8, ZERO8, args[1]
  event.org_id, event.project_id, event.site_id = ZERO8, ZERO8, ZERO8
  row_ins(T_audit_log, event)
  return result
end)

function T_audit_log.iam_device_set_agent_apply(keys, args)
  local cte_r = 0
  local r_iam_device_1 = row_get(T_iam_device, args[1])
  if r_iam_device_1 then
    local upd_2 = required(args[2])
    r_iam_device_1.agent_id = upd_2
    row_save(T_iam_device, r_iam_device_1)
    HSET('u:iam_device_token_uidx', T_iam_device.uk_iam_device_token_uidx(r_iam_device_1), r_iam_device_1.id .. r_iam_device_1.agent_id)
    cte_r = cte_r + 1
  end
  return (cte_r > 0)
end

reg_rw('iam_device_set_agent', function(keys, args)
  if #args ~= 2 or #args[1] ~= 8 or #args[2] ~= 8 then error('invalid command arguments') end
  local event = T_audit_log.reserve('iam_device_set_agent')
  local result = T_audit_log.iam_device_set_agent_apply(keys, args)
  if type(result) == 'table' and result.err then return result end
  if not result then return result end
  event.uid, event.op_id, event.device_id = ZERO8, ZERO8, args[1]
  event.org_id, event.project_id, event.site_id = ZERO8, ZERO8, ZERO8
  row_ins(T_audit_log, event)
  return result
end)

function T_audit_log.iam_mail_bind_apply(keys, args)
  local sub_1
  local zm_2 = zscan('i:iam_user_mail_uid_ts_idx', args[1], nil, nil, 1)[1]
  sub_1 = (zm_2 and inv8_at(zm_2, 9, 16))
  local coal_3 = sub_1
  if coal_3 == nil then
    coal_3 = ZERO8
  end
  local cte_next_ts_ts = be8_max(now_be8(), be8_inc(coal_3))
  local ins_4 = row_intern_pk(T_iam_host, 'u:iam_host_val_uidx', T_iam_host.uk_iam_host_val_uidx, { val = required(args[2]) })
  local cte_h_id = ins_4
  local ins_5 = row_intern_pk(T_iam_mail, 'u:iam_mail_host_prefix_uidx', T_iam_mail.uk_iam_mail_host_prefix_uidx, { host_id = cte_h_id, prefix = required(args[3]) })
  local cte_m_id = ins_5
  local ins_6 = { mail_id = cte_m_id, uid = required(args[1]), ts = cte_next_ts_ts }
  local hit_id_6, cur_6 = row_hit_get(T_iam_user_mail, nil, nil, ins_6)
  local ins_ok_6 = true
  if hit_id_6 then
    if (cur_6.uid == ins_6.uid) then
      local upd_7 = ins_6.ts
      local oz_0_10 = cur_6.uid .. inv8(cur_6.ts) .. inv8(cur_6.mail_id)
      cur_6.ts = upd_7
      local nz_0_11 = cur_6.uid .. inv8(cur_6.ts) .. inv8(cur_6.mail_id)
      row_save(T_iam_user_mail, cur_6)
      if oz_0_10 ~= nz_0_11 then
        if oz_0_10 ~= nil then ZREM('i:iam_user_mail_uid_ts_idx', oz_0_10) end
        if nz_0_11 ~= nil then ZADD('i:iam_user_mail_uid_ts_idx', nz_0_11) end
      end
      ins_6 = cur_6
    else
      ins_ok_6 = false
    end
  else
    row_ins(T_iam_user_mail, ins_6)
  end
  if not ins_ok_6 then return nil end
  return ins_6.mail_id
end

reg_rw('iam_mail_bind', function(keys, args)
  if #args ~= 3 or #args[1] ~= 8 then error('invalid command arguments') end
  local event = T_audit_log.reserve('iam_mail_bind')
  local result = T_audit_log.iam_mail_bind_apply(keys, args)
  if type(result) == 'table' and result.err then return result end
  if not result then return result end
  event.uid, event.op_id, event.device_id = args[1], ZERO8, ZERO8
  event.org_id, event.project_id, event.site_id = ZERO8, ZERO8, ZERO8
  row_ins(T_audit_log, event)
  return result
end)

function T_audit_log.iam_mail_intern_apply(keys, args)
  local ins_1 = row_intern_pk(T_iam_host, 'u:iam_host_val_uidx', T_iam_host.uk_iam_host_val_uidx, { val = required(args[1]) })
  local cte_h_id = ins_1
  local ins_2 = row_intern_pk(T_iam_mail, 'u:iam_mail_host_prefix_uidx', T_iam_mail.uk_iam_mail_host_prefix_uidx, { host_id = cte_h_id, prefix = required(args[2]) })
  return ins_2
end

reg_rw('iam_mail_intern', function(keys, args)
  if #args ~= 2 then error('invalid command arguments') end
  local event = T_audit_log.reserve('iam_mail_intern')
  local result = T_audit_log.iam_mail_intern_apply(keys, args)
  if type(result) == 'table' and result.err then return result end
  if not result then return result end
  event.uid, event.op_id, event.device_id = ZERO8, ZERO8, ZERO8
  event.org_id, event.project_id, event.site_id = ZERO8, ZERO8, ZERO8
  row_ins(T_audit_log, event)
  return result
end)

reg_ro('iam_mail_li', function(keys, args)
  local z_2 = zscan('i:iam_user_mail_uid_ts_idx', args[1])
  if #z_2 == 0 then return {} end
  local fks_3, fn_4 = {}, 0
  for i = 1, #z_2 do
    local zm_1 = z_2[i]
    fn_4 = fn_4 + 1; fks_3[fn_4] = inv8_at(zm_1, 17, 24)
  end
  local map_5 = hmget_raw_map('t:iam_mail', fks_3)
  local fks_7, fn_8 = {}, 0
  for i = 1, #z_2 do
    local zm_1 = z_2[i]
    local v_m_6 = map_5[fks_3[i]]
    if v_m_6 then
      fn_8 = fn_8 + 1; fks_7[fn_8] = ssub(v_m_6, 1, 8)
    end
  end
  local map_9 = hmget_raw_map('t:iam_host', fks_7)
  local res_11 = {}
  local rn_12 = 0
  for i = 1, #z_2 do
    local zm_1 = z_2[i]
    local v_m_6 = map_5[fks_3[i]]
    if v_m_6 then
      local v_h_10 = map_9[ssub(v_m_6, 1, 8)]
      if v_h_10 then
        rn_12 = rn_12 + 1; res_11[rn_12] = { fks_3[i], ((ssub(v_m_6, 9) .. '@') .. v_h_10), inv8_at(zm_1, 9, 16) }
        if rn_12 > 1000 then error('result exceeds max_limit') end
      end
    end
  end
  return res_11
end)

reg_ro('iam_mail_primary', function(keys, args)
  local pfx_2 = args[1]
  if pfx_2 == nil then return {} end
  local res_3 = {}
  local cur_4 = nil
  while #res_3 < 1 do
    local need_5 = 1 - #res_3
    if need_5 > CHUNK then need_5 = CHUNK end
    local z_6 = zscan('i:iam_user_mail_uid_ts_idx', pfx_2, cur_4, nil, need_5)
    if #z_6 == 0 then break end
    local last_7 = z_6[#z_6]
    local fks_8, fn_9 = {}, 0
    for i = 1, #z_6 do
      local zm_1 = z_6[i]
      fn_9 = fn_9 + 1; fks_8[fn_9] = inv8_at(zm_1, 17, 24)
    end
    local map_10 = hmget_raw_map('t:iam_mail', fks_8)
    local fks_12, fn_13 = {}, 0
    for i = 1, #z_6 do
      local zm_1 = z_6[i]
      local v_m_11 = map_10[fks_8[i]]
      if v_m_11 then
        fn_13 = fn_13 + 1; fks_12[fn_13] = ssub(v_m_11, 1, 8)
      end
    end
    local map_14 = hmget_raw_map('t:iam_host', fks_12)
    local rn_16 = #res_3
    for i = 1, #z_6 do
      local zm_1 = z_6[i]
      local v_m_11 = map_10[fks_8[i]]
      if v_m_11 then
        local v_h_15 = map_14[ssub(v_m_11, 1, 8)]
        if v_h_15 then
          rn_16 = rn_16 + 1; res_3[rn_16] = { fks_8[i], ((ssub(v_m_11, 9) .. '@') .. v_h_15), inv8_at(zm_1, 9, 16) }
          if rn_16 >= 1 then break end
        end
      end
    end
    if #z_6 < need_5 or #res_3 >= 1 then break end
    cur_4 = '(' .. last_7
  end
  return res_3
end)

function T_audit_log.iam_mail_set_primary_apply(keys, args)
  local sub_1
  local zm_2 = zscan('i:iam_user_mail_uid_ts_idx', args[1], nil, nil, 1)[1]
  sub_1 = (zm_2 and inv8_at(zm_2, 9, 16))
  local coal_3 = sub_1
  if coal_3 == nil then
    coal_3 = ZERO8
  end
  local cte_next_ts_ts = be8_max(now_be8(), be8_inc(coal_3))
  local cte_r = 0
  local r_um_4 = row_get(T_iam_user_mail, args[2])
  if r_um_4 then
    if (r_um_4.uid == args[1]) then
      local upd_5 = cte_next_ts_ts
      local oz_0_8 = r_um_4.uid .. inv8(r_um_4.ts) .. inv8(r_um_4.mail_id)
      r_um_4.ts = upd_5
      local nz_0_9 = r_um_4.uid .. inv8(r_um_4.ts) .. inv8(r_um_4.mail_id)
      row_save(T_iam_user_mail, r_um_4)
      if oz_0_8 ~= nz_0_9 then
        if oz_0_8 ~= nil then ZREM('i:iam_user_mail_uid_ts_idx', oz_0_8) end
        if nz_0_9 ~= nil then ZADD('i:iam_user_mail_uid_ts_idx', nz_0_9) end
      end
      cte_r = cte_r + 1
    end
  end
  return (cte_r > 0)
end

reg_rw('iam_mail_set_primary', function(keys, args)
  if #args ~= 2 or #args[1] ~= 8 or #args[2] ~= 8 then error('invalid command arguments') end
  local event = T_audit_log.reserve('iam_mail_set_primary')
  local result = T_audit_log.iam_mail_set_primary_apply(keys, args)
  if type(result) == 'table' and result.err then return result end
  if not result then return result end
  event.uid, event.op_id, event.device_id = args[1], ZERO8, ZERO8
  event.org_id, event.project_id, event.site_id = ZERO8, ZERO8, ZERO8
  row_ins(T_audit_log, event)
  return result
end)

reg_ro('iam_mail_uid_by_addr', function(keys, args)
  local u_h_1 = uidx_pk('u:iam_host_val_uidx', args[1])
  if u_h_1 then
    local key_2 = args[2]
    local u_m_3 = uidx_pk('u:iam_mail_host_prefix_uidx', ((key_2 ~= nil) and (u_h_1 .. key_2) or nil))
    if u_m_3 then
      local raw_5 = HGET('t:iam_user_mail', u_m_3)
      if raw_5 then
        local v_um_6 = ssub(raw_5, 1, 8)
        return v_um_6
      end
    end
  end
  return nil
end)

function T_audit_log.iam_mail_unbind_apply(keys, args)
  local keys_1, rows_1, nk_1 = {}, {}, 0
  local seen_1 = {}
  local r_h_2 = uidx_get(T_iam_host, 'u:iam_host_val_uidx', args[2])
  if r_h_2 then
    local key_3 = args[3]
    local r_m_4 = uidx_get(T_iam_mail, 'u:iam_mail_host_prefix_uidx', ((key_3 ~= nil) and (r_h_2.id .. key_3) or nil))
    if r_m_4 then
      local r_um_5 = row_get(T_iam_user_mail, r_m_4.id)
      if r_um_5 then
        if (r_um_5.uid == args[1]) then
          if not seen_1[r_um_5.mail_id] then
            seen_1[r_um_5.mail_id] = true
            nk_1 = nk_1 + 1; keys_1[nk_1] = r_um_5.mail_id; rows_1[nk_1] = r_um_5
          end
        end
      end
    end
  end
  local cte_r = zdel_batch(T_iam_user_mail, keys_1, rows_1)
  return (cte_r > 0)
end

reg_rw('iam_mail_unbind', function(keys, args)
  if #args ~= 3 or #args[1] ~= 8 then error('invalid command arguments') end
  local event = T_audit_log.reserve('iam_mail_unbind')
  local result = T_audit_log.iam_mail_unbind_apply(keys, args)
  if type(result) == 'table' and result.err then return result end
  if not result then return result end
  event.uid, event.op_id, event.device_id = args[1], ZERO8, ZERO8
  event.org_id, event.project_id, event.site_id = ZERO8, ZERO8, ZERO8
  row_ins(T_audit_log, event)
  return result
end)

reg_ro('iam_signed_cur_uid', function(keys, args)
  local zm_1 = zscan('i:iam_signed_active_device_idx', args[1], nil, nil, 1)[1]
  return (zm_1 and ssub(zm_1, -8, -1))
end)

reg_ro('iam_signed_device_li', function(keys, args)
  local z_2 = zscan('i:iam_signed_active_uid_idx', args[1], nil, nil, 1001)
  if #z_2 > 1000 then error('result exceeds max_limit') end
  for i = 1, #z_2 do
    local zm_1 = z_2[i]
    z_2[i] = { ssub(zm_1, -8, -1), inv8_at(zm_1, 9, 16) }
  end
  return z_2
end)

reg_ro('iam_signed_history_uid_li', function(keys, args)
  local z_2 = zscan('i:iam_signed_history_device_idx', args[1], nil, nil, 4097)
  if #z_2 > 4096 then error('result exceeds max_limit') end
  for i = 1, #z_2 do
    local zm_1 = z_2[i]
    z_2[i] = ssub(zm_1, -8, -1)
  end
  return z_2
end)

function T_audit_log.iam_signed_sign_in_apply(keys, args)
  local sub_1
  local zm_2 = zscan('i:iam_signed_active_device_idx', args[1], nil, nil, 1)[1]
  sub_1 = (zm_2 and inv8_at(zm_2, 9, 16))
  local coal_3 = sub_1
  if coal_3 == nil then
    coal_3 = ZERO8
  end
  local cte_next_ts_ts = be8_max(now_be8(), be8_inc(coal_3))
  local ins_4 = { device_id = required(args[1]), uid = required(args[2]), ts = cte_next_ts_ts }
  local hit_id_4, cur_4 = row_hit_get(T_iam_signed, 'u:iam_signed_device_uid_uidx', T_iam_signed.uk_iam_signed_device_uid_uidx, ins_4)
  if hit_id_4 then
    local upd_5 = ins_4.ts
    local _ok1 = inv8(cur_4.ts)
    local _ok2 = inv8(cur_4.id)
    local _ok3 = _ok1 .. _ok2
    local oz_1_10 = (cur_4.ts > ZERO8) and (cur_4.device_id .. _ok3 .. cur_4.uid) or nil
    local oz_2_11 = (cur_4.ts > ZERO8) and (cur_4.uid .. _ok3 .. cur_4.device_id) or nil
    local oz_3_12 = (cur_4.ts == ZERO8) and (cur_4.device_id .. _ok2 .. cur_4.uid) or nil
    cur_4.ts = upd_5
    local _nk1 = inv8(cur_4.ts)
    local _nk2 = _nk1 .. _ok2
    local nz_1_13 = (cur_4.ts > ZERO8) and (cur_4.device_id .. _nk2 .. cur_4.uid) or nil
    local nz_2_14 = (cur_4.ts > ZERO8) and (cur_4.uid .. _nk2 .. cur_4.device_id) or nil
    local nz_3_15 = (cur_4.ts == ZERO8) and (cur_4.device_id .. _ok2 .. cur_4.uid) or nil
    row_save(T_iam_signed, cur_4)
    if oz_1_10 ~= nz_1_13 then
      if oz_1_10 ~= nil then ZREM('i:iam_signed_active_device_idx', oz_1_10) end
      if nz_1_13 ~= nil then ZADD('i:iam_signed_active_device_idx', nz_1_13) end
    end
    if oz_2_11 ~= nz_2_14 then
      if oz_2_11 ~= nil then ZREM('i:iam_signed_active_uid_idx', oz_2_11) end
      if nz_2_14 ~= nil then ZADD('i:iam_signed_active_uid_idx', nz_2_14) end
    end
    if oz_3_12 ~= nz_3_15 then
      if oz_3_12 ~= nil then ZREM('i:iam_signed_history_device_idx', oz_3_12) end
      if nz_3_15 ~= nil then ZADD('i:iam_signed_history_device_idx', nz_3_15) end
    end
    ins_4 = cur_4
  else
    row_ins(T_iam_signed, ins_4)
  end
  return ins_4.ts
end

reg_rw('iam_signed_sign_in', function(keys, args)
  if #args ~= 2 or #args[1] ~= 8 or #args[2] ~= 8 then error('invalid command arguments') end
  local event = T_audit_log.reserve('iam_signed_sign_in')
  local result = T_audit_log.iam_signed_sign_in_apply(keys, args)
  if type(result) == 'table' and result.err then return result end
  if not result then return result end
  event.uid, event.op_id, event.device_id = args[2], ZERO8, args[1]
  event.org_id, event.project_id, event.site_id = ZERO8, ZERO8, ZERO8
  row_ins(T_audit_log, event)
  return result
end)

function T_audit_log.iam_signed_sign_out_apply(keys, args)
  local cte_r = 0
  local key_1 = args[1]
  local key_2 = args[2]
  local r_iam_signed_3 = uidx_get(T_iam_signed, 'u:iam_signed_device_uid_uidx', ((key_1 ~= nil and key_2 ~= nil) and (key_1 .. key_2) or nil))
  if r_iam_signed_3 then
    if (int_cmp(r_iam_signed_3.ts, ZERO8) > 0) then
      local upd_4 = ZERO8
      local _ok1 = inv8(r_iam_signed_3.ts)
      local _ok2 = inv8(r_iam_signed_3.id)
      local _ok3 = _ok1 .. _ok2
      local oz_1_9 = r_iam_signed_3.device_id .. _ok3 .. r_iam_signed_3.uid
      local oz_2_10 = r_iam_signed_3.uid .. _ok3 .. r_iam_signed_3.device_id
      r_iam_signed_3.ts = upd_4
      local nz_3_11 = r_iam_signed_3.device_id .. _ok2 .. r_iam_signed_3.uid
      row_save(T_iam_signed, r_iam_signed_3)
      if oz_1_9 ~= nil then ZREM('i:iam_signed_active_device_idx', oz_1_9) end
      if oz_2_10 ~= nil then ZREM('i:iam_signed_active_uid_idx', oz_2_10) end
      if nz_3_11 ~= nil then ZADD('i:iam_signed_history_device_idx', nz_3_11) end
      cte_r = cte_r + 1
    end
  end
  return (cte_r > 0)
end

reg_rw('iam_signed_sign_out', function(keys, args)
  if #args ~= 2 or #args[1] ~= 8 or #args[2] ~= 8 then error('invalid command arguments') end
  local event = T_audit_log.reserve('iam_signed_sign_out')
  local result = T_audit_log.iam_signed_sign_out_apply(keys, args)
  if type(result) == 'table' and result.err then return result end
  if not result then return result end
  event.uid, event.op_id, event.device_id = args[2], ZERO8, args[1]
  event.org_id, event.project_id, event.site_id = ZERO8, ZERO8, ZERO8
  row_ins(T_audit_log, event)
  return result
end)

function T_audit_log.iam_signed_sign_out_device_apply(keys, args)
  local cte_r = 0
  local put_t_4, nt_4 = {}, 0
  local rem_1_1, nr_1_1 = {}, 0
  local rem_2_2, nr_2_2 = {}, 0
  local add_3_3, na_3_3 = {}, 0
  local z_5 = zscan('i:iam_signed_active_device_idx', args[1])
  for i = 1, #z_5 do
    local zm_6 = z_5[i]
    local c_id_7 = inv8_at(zm_6, 17, 24)
    local c_device_id_8 = ssub(zm_6, 1, 8)
    local c_uid_9 = ssub(zm_6, -8, -1)
    local upd_10 = ZERO8
    put_t_4[nt_4 + 1], put_t_4[nt_4 + 2], nt_4 = c_id_7, c_device_id_8 .. c_uid_9 .. upd_10, nt_4 + 2
    nr_1_1 = nr_1_1 + 1; rem_1_1[nr_1_1] = zm_6
    nr_2_2 = nr_2_2 + 1; rem_2_2[nr_2_2] = c_uid_9 .. ssub(zm_6, 9, 24) .. c_device_id_8
    add_3_3[na_3_3 + 1], add_3_3[na_3_3 + 2], na_3_3 = 0, c_device_id_8 .. ssub(zm_6, 17, 24) .. c_uid_9, na_3_3 + 2
    cte_r = cte_r + 1
  end
  if nr_1_1 > 0 then ZREM_M('i:iam_signed_active_device_idx', rem_1_1) end
  if nr_2_2 > 0 then ZREM_M('i:iam_signed_active_uid_idx', rem_2_2) end
  if na_3_3 > 0 then ZADD_M('i:iam_signed_history_device_idx', add_3_3) end
  if nt_4 > 0 then HSET_M('t:iam_signed', put_t_4) end
  return be8(cte_r)
end

reg_rw('iam_signed_sign_out_device', function(keys, args)
  if #args ~= 1 or #args[1] ~= 8 then error('invalid command arguments') end
  local event = T_audit_log.reserve('iam_signed_sign_out_device')
  local result = T_audit_log.iam_signed_sign_out_device_apply(keys, args)
  if type(result) == 'table' and result.err then return result end
  if not result or result == ZERO8 then return result end
  event.uid, event.op_id, event.device_id = ZERO8, ZERO8, args[1]
  event.org_id, event.project_id, event.site_id = ZERO8, ZERO8, ZERO8
  row_ins(T_audit_log, event)
  return result
end)

function T_audit_log.iam_signed_sign_out_uid_apply(keys, args)
  local cte_r = 0
  local put_t_4, nt_4 = {}, 0
  local rem_1_1, nr_1_1 = {}, 0
  local rem_2_2, nr_2_2 = {}, 0
  local add_3_3, na_3_3 = {}, 0
  local z_5 = zscan('i:iam_signed_active_uid_idx', args[1])
  for i = 1, #z_5 do
    local zm_6 = z_5[i]
    local c_id_7 = inv8_at(zm_6, 17, 24)
    local c_device_id_8 = ssub(zm_6, -8, -1)
    local c_uid_9 = ssub(zm_6, 1, 8)
    local upd_10 = ZERO8
    put_t_4[nt_4 + 1], put_t_4[nt_4 + 2], nt_4 = c_id_7, c_device_id_8 .. c_uid_9 .. upd_10, nt_4 + 2
    nr_1_1 = nr_1_1 + 1; rem_1_1[nr_1_1] = c_device_id_8 .. ssub(zm_6, 9, 24) .. c_uid_9
    nr_2_2 = nr_2_2 + 1; rem_2_2[nr_2_2] = zm_6
    add_3_3[na_3_3 + 1], add_3_3[na_3_3 + 2], na_3_3 = 0, c_device_id_8 .. ssub(zm_6, 17, 24) .. c_uid_9, na_3_3 + 2
    cte_r = cte_r + 1
  end
  if nr_1_1 > 0 then ZREM_M('i:iam_signed_active_device_idx', rem_1_1) end
  if nr_2_2 > 0 then ZREM_M('i:iam_signed_active_uid_idx', rem_2_2) end
  if na_3_3 > 0 then ZADD_M('i:iam_signed_history_device_idx', add_3_3) end
  if nt_4 > 0 then HSET_M('t:iam_signed', put_t_4) end
  return be8(cte_r)
end

reg_rw('iam_signed_sign_out_uid', function(keys, args)
  if #args ~= 1 or #args[1] ~= 8 then error('invalid command arguments') end
  local event = T_audit_log.reserve('iam_signed_sign_out_uid')
  local result = T_audit_log.iam_signed_sign_out_uid_apply(keys, args)
  if type(result) == 'table' and result.err then return result end
  if not result or result == ZERO8 then return result end
  event.uid, event.op_id, event.device_id = args[1], ZERO8, ZERO8
  event.org_id, event.project_id, event.site_id = ZERO8, ZERO8, ZERO8
  row_ins(T_audit_log, event)
  return result
end)

reg_ro('iam_signed_uid_li', function(keys, args)
  local z_2 = zscan('i:iam_signed_active_device_idx', args[1], nil, nil, 4097)
  if #z_2 > 4096 then error('result exceeds max_limit') end
  for i = 1, #z_2 do
    local zm_1 = z_2[i]
    z_2[i] = { ssub(zm_1, -8, -1), inv8_at(zm_1, 9, 16) }
  end
  return z_2
end)

function T_audit_log.iam_uid_add_apply(keys, args)
  local ins_1 = { name = required(args[1]) }
  row_ins(T_iam_uid, ins_1)
  return ins_1.id
end

reg_rw('iam_uid_add', function(keys, args)
  if #args ~= 1 then error('invalid command arguments') end
  local event = T_audit_log.reserve('iam_uid_add')
  local result = T_audit_log.iam_uid_add_apply(keys, args)
  if type(result) == 'table' and result.err then return result end
  if not result then return result end
  event.uid, event.op_id, event.device_id = result, ZERO8, ZERO8
  event.org_id, event.project_id, event.site_id = ZERO8, ZERO8, ZERO8
  row_ins(T_audit_log, event)
  return result
end)

reg_ro('iam_uid_get', function(keys, args)
  local r_u_2 = row_get(T_iam_uid, args[1])
  if r_u_2 then
    return { { r_u_2.id, r_u_2.name } }
  end
  return {}
end)

function T_audit_log.iam_uid_rename_apply(keys, args)
  local cte_r = 0
  local r_iam_uid_1 = row_get(T_iam_uid, args[1])
  if r_iam_uid_1 then
    local upd_2 = required(args[2])
    r_iam_uid_1.name = upd_2
    row_save(T_iam_uid, r_iam_uid_1)
    cte_r = cte_r + 1
  end
  return (cte_r > 0)
end

reg_rw('iam_uid_rename', function(keys, args)
  if #args ~= 2 or #args[1] ~= 8 then error('invalid command arguments') end
  local event = T_audit_log.reserve('iam_uid_rename')
  local result = T_audit_log.iam_uid_rename_apply(keys, args)
  if type(result) == 'table' and result.err then return result end
  if not result then return result end
  event.uid, event.op_id, event.device_id = args[1], ZERO8, ZERO8
  event.org_id, event.project_id, event.site_id = ZERO8, ZERO8, ZERO8
  row_ins(T_audit_log, event)
  return result
end)

reg_ro('mig_latest', function(keys, args)
  local zm_1 = zscan('i:mig_scope_ver_uidx', args[1], nil, nil, 1)[1]
  return (zm_1 and inv4_at(zm_1, 2, 5))
end)

reg_rw('mig_record', function(keys, args)
  local ins_1 = row_ins_nx(T_mig, 'u:mig_scope_ver_uidx', T_mig.uk_mig_scope_ver_uidx, { ts = now_be8(), ver = required(args[2]), scope = required(args[1]) })
  if not ins_1 then return end
  return
end)

reg_ro('org_joined', function(keys, args)
  local has_cur = sbyte(args[2], 1) == 1
  local lim = be4_dec(args[3])
  if lim == 0 then return { {}, NULL } end
  if lim > 1000 then error('LIMIT exceeds max_limit') end
  local pfx_1 = args[1]
  if pfx_1 == nil then return { {}, NULL } end
  local lo, hi = zbound(pfx_1, nil, nil)
  if lo == '+' or hi == '-' then return { {}, NULL } end
  if has_cur then
    local ck = pfx_1 .. args[4]
    local nxt = lex_next(ck)
    if not nxt then return { {}, NULL } end
    local cb = '[' .. nxt
    if lo == '-' then lo = cb else
      local lp, cp = ssub(lo, 2), ssub(cb, 2)
      if cp > lp or (cp == lp and ssub(cb, 1, 1) == '(') then lo = cb end
    end
  end
  local res_3, rn_4, last_cur_5 = {}, 0, NULL
  local scanned_6 = 0
  local budget_7 = lim * 8
  if budget_7 < 4000 then budget_7 = 4000 end
  local batch_8 = lim + 1
  while true do
    local z_9 = ZRANGE('i:org_member_uid', lo, hi, 'BYLEX', 'LIMIT', 0, batch_8)
    local zn = #z_9
    if zn == 0 then break end
    scanned_6 = scanned_6 + zn
    local last_m = z_9[zn]
    for i = 1, #z_9 do
      local zm_2 = z_9[i]
      local ok_10 = true
      if ok_10 then
        if rn_4 == lim then return { res_3, last_cur_5 } end
        rn_4 = rn_4 + 1
        res_3[rn_4] = { ssub(zm_2, 9, 16) }
        last_cur_5 = ssub(zm_2, 9, 16)
      end
    end
    if zn < batch_8 then return { res_3, NULL } end
    lo = '(' .. last_m
    if scanned_6 >= budget_7 then
      return { res_3, ssub(last_m, 9, 16) }
    end
    batch_8 = lim * 2
    if batch_8 < 64 then batch_8 = 64 elseif batch_8 > 512 then batch_8 = 512 end
  end
  return { res_3, NULL }
end)

reg_ro('org_owned', function(keys, args)
  local has_cur = sbyte(args[2], 1) == 1
  local lim = be4_dec(args[3])
  if lim == 0 then return { {}, NULL } end
  if lim > 1000 then error('LIMIT exceeds max_limit') end
  local pfx_1 = args[1]
  if pfx_1 == nil then return { {}, NULL } end
  local lo, hi = zbound(pfx_1, nil, nil)
  if lo == '+' or hi == '-' then return { {}, NULL } end
  if has_cur then
    local ck = pfx_1 .. args[4]
    local cb = '(' .. ck
    if lo == '-' then lo = cb else
      local lp, cp = ssub(lo, 2), ssub(cb, 2)
      if cp > lp or (cp == lp and ssub(cb, 1, 1) == '(') then lo = cb end
    end
  end
  local res_3, rn_4, last_cur_5 = {}, 0, NULL
  local scanned_6 = 0
  local budget_7 = lim * 8
  if budget_7 < 4000 then budget_7 = 4000 end
  local batch_8 = lim + 1
  while true do
    local z_9 = ZRANGE('i:org_owner', lo, hi, 'BYLEX', 'LIMIT', 0, batch_8)
    local zn = #z_9
    if zn == 0 then break end
    scanned_6 = scanned_6 + zn
    local last_m = z_9[zn]
    for i = 1, #z_9 do
      z_9[i] = ssub(z_9[i], 9, 16)
    end
    local rows_10 = hmget_rows(T_org, z_9)
    for i = 1, #rows_10 do
      local r0_11 = rows_10[i]
      local ok_12 = true
      if ok_12 then
        if rn_4 == lim then return { res_3, last_cur_5 } end
        rn_4 = rn_4 + 1
        res_3[rn_4] = { r0_11.id, r0_11.name }
        last_cur_5 = r0_11.id
      end
    end
    if zn < batch_8 then return { res_3, NULL } end
    lo = '(' .. last_m
    if scanned_6 >= budget_7 then
      return { res_3, ssub(last_m, 9, 16) }
    end
    batch_8 = lim * 2
    if batch_8 < 64 then batch_8 = 64 elseif batch_8 > 512 then batch_8 = 512 end
  end
  return { res_3, NULL }
end)

function T_audit_log.org_project_bind_apply(keys, args)
  if not ((args[5] ~= nil and (args[5] ~= ''))) then return nil end
  if not (((args[7] == '\001') or ((args[7] == '\000') and (args[8] == ZERO8)))) then return nil end
  local ex_1 = false
  local r_org_project_2 = row_get(T_org_project, args[3])
  if r_org_project_2 then
    if (r_org_project_2.org_id == args[2]) then
      ex_1 = true
    end
  end
  if not (ex_1) then return nil end
  local ex_3 = false
  local r_org_4 = row_get(T_org, args[2])
  if r_org_4 then
    if (r_org_4.owner_uid == args[1]) then
      ex_3 = true
    end
  end
  local ex_5 = false
  local key_6 = args[2]
  local key_7 = args[1]
  local r_m_8 = uidx_get(T_org_member, 'u:org_member_key', ((key_6 ~= nil and key_7 ~= nil) and (key_6 .. key_7) or nil), true)
  if r_m_8 then
    local ex_9 = false
    local key_10 = args[3]
    local r_org_project_member_11 = uidx_get(T_org_project_member, 'u:org_project_member_key', ((key_10 ~= nil) and (key_10 .. r_m_8.id) or nil), true)
    if r_org_project_member_11 then
      if (r_org_project_member_11.role == '\003') then
        ex_9 = true
      end
    end
    if ((r_m_8.role == '\003') or ex_9) then
      ex_5 = true
    end
  end
  if not ((ex_3 or ex_5)) then return nil end
  local cte_allowed_project_id = args[3]
  local ins_12 = { project_id = required(cte_allowed_project_id), org_id = required(args[2]), first_period = '\000\000\000\000', origin = required(args[4]), db_id = required(args[6]), ref_set = required(args[7]), ref_id = required(args[8]), engine = required(args[5]) }
  local hit_id_12, cur_12 = row_hit_get(T_org_project_db, 'u:org_project_db_resource', T_org_project_db.uk_org_project_db_resource, ins_12, true)
  local ins_ok_12 = true
  if hit_id_12 then
    if (((cur_12.project_id == ins_12.project_id) and (cur_12.ref_set == ins_12.ref_set)) and (cur_12.ref_id == ins_12.ref_id)) then
      local upd_13 = ins_12.project_id
      local oz_1_17 = cur_12.project_id .. cur_12.id
      cur_12.project_id = upd_13
      local nz_1_18 = cur_12.project_id .. cur_12.id
      row_save(T_org_project_db, cur_12)
      HSET('u:org_project_db_resource', T_org_project_db.uk_org_project_db_resource(cur_12), cur_12.id .. cur_12.project_id)
      if oz_1_17 ~= nz_1_18 then
        if oz_1_17 ~= nil then ZREM('i:org_project_db_project', oz_1_17) end
        if nz_1_18 ~= nil then ZADD('i:org_project_db_project', nz_1_18) end
      end
      ins_12 = cur_12
    else
      ins_ok_12 = false
    end
  else
    local ug_2_19 = T_org_project_db.uk_org_project_db_ticket(ins_12)
    if ug_2_19 ~= nil and HEXISTS('u:org_project_db_ticket', ug_2_19) == 1 then return redis.error_reply('ERR unique violation: org_project_db_ticket') end
    row_ins(T_org_project_db, ins_12)
  end
  if not ins_ok_12 then return nil end
  return ins_12.id
end

reg_rw('org_project_bind', function(keys, args)
  if #args ~= 8 or #args[1] ~= 8 or #args[2] ~= 8 or #args[3] ~= 8 or #args[4] ~= 8 or #args[6] ~= 8 or #args[7] ~= 1 or #args[8] ~= 8 then error('invalid command arguments') end
  local event = T_audit_log.reserve('org_project_bind')
  local result = T_audit_log.org_project_bind_apply(keys, args)
  if type(result) == 'table' and result.err then return result end
  if not result then return result end
  event.uid, event.op_id, event.device_id = args[1], ZERO8, ZERO8
  event.org_id, event.project_id, event.site_id = args[2], args[3], ZERO8
  row_ins(T_audit_log, event)
  return result
end)

reg_ro('org_project_cap', function(keys, args)
  local r_p_1 = row_get(T_org_project, args[1])
  if r_p_1 then
    return r_p_1.cap_minor
  end
  return nil
end)

function T_audit_log.org_project_claim_apply(keys, args)
  local cte_changed = 0
  local r_org_db_request_1 = row_get(T_org_db_request, args[4])
  if r_org_db_request_1 then
    if (r_org_db_request_1.project_id == args[3]) and (r_org_db_request_1.member_id == args[5]) and (args[6] ~= nil and args[5] ~= nil and (args[6] ~= args[5])) then
      local ex_2 = false
      local r_org_3 = row_get(T_org, args[2])
      if r_org_3 then
        if (r_org_3.owner_uid == args[1]) then
          ex_2 = true
        end
      end
      if ex_2 then
        local ex_4 = false
        local r_org_member_5 = row_get(T_org_member, args[6])
        if r_org_member_5 then
          if (r_org_member_5.org_id == args[2]) and (r_org_member_5.uid == args[1]) then
            ex_4 = true
          end
        end
        if ex_4 then
          local ex_6 = false
          local r_org_project_7 = row_get(T_org_project, args[3])
          if r_org_project_7 then
            if (r_org_project_7.org_id == args[2]) then
              ex_6 = true
            end
          end
          if ex_6 then
            if (not (uidx_exists('u:org_project_db_ticket', args[4]))) then
              local upd_8 = required(args[6])
              r_org_db_request_1.member_id = upd_8
              row_save(T_org_db_request, r_org_db_request_1)
              cte_changed = cte_changed + 1
            end
          end
        end
      end
    end
  end
  return (cte_changed > 0)
end

reg_rw('org_project_claim', function(keys, args)
  if #args ~= 6 or #args[1] ~= 8 or #args[2] ~= 8 or #args[3] ~= 8 or #args[4] ~= 8 or #args[5] ~= 8 or #args[6] ~= 8 then error('invalid command arguments') end
  local event = T_audit_log.reserve('org_project_claim')
  local result = T_audit_log.org_project_claim_apply(keys, args)
  if type(result) == 'table' and result.err then return result end
  if not result then return result end
  event.uid, event.op_id, event.device_id = args[1], ZERO8, ZERO8
  event.org_id, event.project_id, event.site_id = args[2], args[3], ZERO8
  row_ins(T_audit_log, event)
  return result
end)

function T_audit_log.org_project_clear_cap_apply(keys, args)
  local cte_changed = 0
  local r_org_project_1 = row_get(T_org_project, args[2])
  if r_org_project_1 then
    local ex_2 = false
    local r_o_3 = row_get(T_org, r_org_project_1.org_id)
    if r_o_3 then
      if (r_o_3.owner_uid == args[1]) then
        ex_2 = true
      end
    end
    if ex_2 then
      local upd_4 = nil
      r_org_project_1.cap_minor = upd_4
      row_save(T_org_project, r_org_project_1)
      cte_changed = cte_changed + 1
    end
  end
  return (cte_changed > 0)
end

reg_rw('org_project_clear_cap', function(keys, args)
  if #args ~= 2 or #args[1] ~= 8 or #args[2] ~= 8 then error('invalid command arguments') end
  local event = T_audit_log.reserve('org_project_clear_cap')
  local result = T_audit_log.org_project_clear_cap_apply(keys, args)
  if type(result) == 'table' and result.err then return result end
  if not result then return result end
  event.uid, event.op_id, event.device_id = args[1], ZERO8, ZERO8
  event.org_id, event.project_id, event.site_id = ZERO8, args[2], ZERO8
  row_ins(T_audit_log, event)
  return result
end)

reg_ro('org_project_db_li', function(keys, args)
  local has_cur = sbyte(args[2], 1) == 1
  local lim = be4_dec(args[3])
  if lim == 0 then return { {}, NULL } end
  if lim > 1000 then error('LIMIT exceeds max_limit') end
  local pfx_1 = args[1]
  if pfx_1 == nil then return { {}, NULL } end
  local lo, hi = zbound(pfx_1, nil, nil)
  if lo == '+' or hi == '-' then return { {}, NULL } end
  if has_cur then
    local ck = pfx_1 .. args[4]
    local cb = '(' .. ck
    if lo == '-' then lo = cb else
      local lp, cp = ssub(lo, 2), ssub(cb, 2)
      if cp > lp or (cp == lp and ssub(cb, 1, 1) == '(') then lo = cb end
    end
  end
  local res_3, rn_4, last_cur_5 = {}, 0, NULL
  local scanned_6 = 0
  local budget_7 = lim * 8
  if budget_7 < 4000 then budget_7 = 4000 end
  local batch_8 = lim + 1
  while true do
    local z_9 = ZRANGE('i:org_project_db_project', lo, hi, 'BYLEX', 'LIMIT', 0, batch_8)
    local zn = #z_9
    if zn == 0 then break end
    scanned_6 = scanned_6 + zn
    local last_m = z_9[zn]
    for i = 1, #z_9 do
      z_9[i] = ssub(z_9[i], 9, 16)
    end
    local rows_10 = hmget_rows(T_org_project_db, z_9)
    for i = 1, #rows_10 do
      local r0_11 = rows_10[i]
      local ok_12 = true
      if ok_12 then
        if rn_4 == lim then return { res_3, last_cur_5 } end
        rn_4 = rn_4 + 1
        res_3[rn_4] = { r0_11.id, r0_11.origin, r0_11.engine, r0_11.db_id }
        last_cur_5 = r0_11.id
      end
    end
    if zn < batch_8 then return { res_3, NULL } end
    lo = '(' .. last_m
    if scanned_6 >= budget_7 then
      return { res_3, ssub(last_m, 9, 16) }
    end
    batch_8 = lim * 2
    if batch_8 < 64 then batch_8 = 64 elseif batch_8 > 512 then batch_8 = 512 end
  end
  return { res_3, NULL }
end)

function T_audit_log.org_project_ensure_apply(keys, args)
  if not ((args[3] ~= nil and (args[3] ~= ''))) then return nil end
  local ex_1 = false
  local r_org_2 = row_get(T_org, args[1])
  if r_org_2 then
    if (r_org_2.owner_uid == args[2]) then
      ex_1 = true
    end
  end
  local ex_3 = false
  local key_4 = args[1]
  local key_5 = args[2]
  local r_org_member_6 = uidx_get(T_org_member, 'u:org_member_key', ((key_4 ~= nil and key_5 ~= nil) and (key_4 .. key_5) or nil), true)
  if r_org_member_6 then
    if (r_org_member_6.role == '\003') then
      ex_3 = true
    end
  end
  if not ((ex_1 or ex_3)) then return nil end
  local cte_allowed_org_id = args[1]
  local ins_7 = row_intern_pk(T_org_project, 'u:org_project_name', T_org_project.uk_org_project_name, { org_id = required(cte_allowed_org_id), creator_uid = required(args[2]), name = required(args[3]) })
  return ins_7
end

reg_rw('org_project_ensure', function(keys, args)
  if #args ~= 3 or #args[1] ~= 8 or #args[2] ~= 8 then error('invalid command arguments') end
  local event = T_audit_log.reserve('org_project_ensure')
  local result = T_audit_log.org_project_ensure_apply(keys, args)
  if type(result) == 'table' and result.err then return result end
  if not result then return result end
  event.uid, event.op_id, event.device_id = args[2], ZERO8, ZERO8
  event.org_id, event.project_id, event.site_id = args[1], result, ZERO8
  row_ins(T_audit_log, event)
  return result
end)

function T_audit_log.org_project_finish_apply(keys, args)
  if not ((args[11] ~= nil and (int_cmp(args[11], '\000\003\001\137') >= 0))) then return nil end
  if not ((args[11] ~= nil and (int_cmp(args[11], '\000\015A\231') <= 0))) then return nil end
  if not ((args[8] ~= nil and (int_cmp(args[8], ZERO8) > 0))) then return nil end
  local v_1 = now_be8()
  if not ((args[12] ~= nil and (int_cmp(v_1, args[12]) >= 0))) then return nil end
  local v_2 = now_be8()
  if not ((args[13] ~= nil and (int_cmp(v_2, args[13]) < 0))) then return nil end
  local ex_3 = false
  local r_org_project_4 = row_get(T_org_project, args[3])
  if r_org_project_4 then
    if (r_org_project_4.org_id == args[2]) then
      ex_3 = true
    end
  end
  if not (ex_3) then return nil end
  local ex_5 = false
  local r_m_6 = row_get(T_org_member, args[4])
  if r_m_6 then
    if (r_m_6.org_id == args[2]) and (r_m_6.uid == args[1]) then
      local ex_7 = false
      local r_org_8 = row_get(T_org, args[2])
      if r_org_8 then
        if (r_org_8.owner_uid == args[1]) then
          ex_7 = true
        end
      end
      local ex_9 = false
      local key_10 = args[3]
      local key_11 = args[4]
      local r_org_project_member_12 = uidx_get(T_org_project_member, 'u:org_project_member_key', ((key_10 ~= nil and key_11 ~= nil) and (key_10 .. key_11) or nil), true)
      if r_org_project_member_12 then
        if (r_org_project_member_12.role == '\003') then
          ex_9 = true
        end
      end
      if (((r_m_6.role == '\003') or ex_7) or ex_9) then
        ex_5 = true
      end
    end
  end
  if not (ex_5) then return nil end
  local ex_13 = false
  local r_t_14 = row_get(T_org_db_request, args[5])
  if r_t_14 then
    if (r_t_14.project_id == args[3]) and (r_t_14.member_id == args[4]) and (r_t_14.origin == args[6]) and (r_t_14.engine == args[7]) and (r_t_14.ref_set == args[9]) and (r_t_14.ref_id == args[10]) then
      ex_13 = true
    end
  end
  if not (ex_13) then return nil end
  if not ((not (uidx_exists('u:org_project_db_ticket', args[5])))) then return nil end
  local cte_allowed_project_id = args[3]
  local ins_15 = { project_id = required(cte_allowed_project_id), org_id = required(args[2]), first_period = required(args[11]), origin = required(args[6]), db_id = required(args[8]), ticket_id = args[5], ref_set = required(args[9]), ref_id = required(args[10]), engine = required(args[7]) }
  if row_conflict(T_org_project_db, 'u:org_project_db_resource', T_org_project_db.uk_org_project_db_resource, ins_15) then
    ins_15 = nil
  else
    local ug_2_16 = T_org_project_db.uk_org_project_db_ticket(ins_15)
    if ug_2_16 ~= nil and HEXISTS('u:org_project_db_ticket', ug_2_16) == 1 then return redis.error_reply('ERR unique violation: org_project_db_ticket') end
    row_ins(T_org_project_db, ins_15)
  end
  if not ins_15 then return nil end
  return ins_15.id
end

reg_rw('org_project_finish', function(keys, args)
  if #args ~= 13 or #args[1] ~= 8 or #args[2] ~= 8 or #args[3] ~= 8 or #args[4] ~= 8 or #args[5] ~= 8 or #args[6] ~= 8 or #args[8] ~= 8 or #args[9] ~= 1 or #args[10] ~= 8 or #args[11] ~= 4 or #args[12] ~= 8 or #args[13] ~= 8 then error('invalid command arguments') end
  local event = T_audit_log.reserve('org_project_finish')
  local result = T_audit_log.org_project_finish_apply(keys, args)
  if type(result) == 'table' and result.err then return result end
  if not result then return result end
  event.uid, event.op_id, event.device_id = args[1], ZERO8, ZERO8
  event.org_id, event.project_id, event.site_id = args[2], args[3], ZERO8
  row_ins(T_audit_log, event)
  return result
end)

reg_ro('org_project_get', function(keys, args)
  local r_p_2 = row_get(T_org_project, args[1])
  if r_p_2 then
    return { { r_p_2.org_id, r_p_2.creator_uid, r_p_2.name } }
  end
  return {}
end)

reg_ro('org_project_granted', function(keys, args)
  local has_cur = sbyte(args[2], 1) == 1
  local lim = be4_dec(args[3])
  if lim == 0 then return { {}, NULL } end
  if lim > 1000 then error('LIMIT exceeds max_limit') end
  local pfx_1 = args[1]
  if pfx_1 == nil then return { {}, NULL } end
  local lo, hi = zbound(pfx_1, nil, nil)
  if lo == '+' or hi == '-' then return { {}, NULL } end
  if has_cur then
    local ck = pfx_1 .. args[4]
    local nxt = lex_next(ck)
    if not nxt then return { {}, NULL } end
    local cb = '[' .. nxt
    if lo == '-' then lo = cb else
      local lp, cp = ssub(lo, 2), ssub(cb, 2)
      if cp > lp or (cp == lp and ssub(cb, 1, 1) == '(') then lo = cb end
    end
  end
  local res_3, rn_4, last_cur_5 = {}, 0, NULL
  local scanned_6 = 0
  local budget_7 = lim * 8
  if budget_7 < 4000 then budget_7 = 4000 end
  local batch_8 = lim + 1
  while true do
    local z_9 = ZRANGE('i:org_project_member_by_member', lo, hi, 'BYLEX', 'LIMIT', 0, batch_8)
    local zn = #z_9
    if zn == 0 then break end
    scanned_6 = scanned_6 + zn
    local last_m = z_9[zn]
    for i = 1, #z_9 do
      z_9[i] = ssub(z_9[i], -8, -1)
    end
    local rows_10 = hmget_rows(T_org_project_member, z_9)
    for i = 1, #rows_10 do
      local r0_11 = rows_10[i]
      local ok_12 = true
      if ok_12 then
        if rn_4 == lim then return { res_3, last_cur_5 } end
        rn_4 = rn_4 + 1
        res_3[rn_4] = { r0_11.project_id, r0_11.role }
        last_cur_5 = r0_11.project_id
      end
    end
    if zn < batch_8 then return { res_3, NULL } end
    lo = '(' .. last_m
    if scanned_6 >= budget_7 then
      return { res_3, ssub(last_m, 9, 16) }
    end
    batch_8 = lim * 2
    if batch_8 < 64 then batch_8 = 64 elseif batch_8 > 512 then batch_8 = 512 end
  end
  return { res_3, NULL }
end)

function T_audit_log.org_project_join_org_apply(keys, args)
  if not ((args[1] ~= nil and args[3] ~= nil and (args[1] ~= args[3]))) then return nil end
  if not ((args[4] ~= nil and (int_cmp(args[4], '\001') >= 0))) then return nil end
  if not ((args[4] ~= nil and (int_cmp(args[4], '\003') <= 0))) then return nil end
  if not (row_exists(T_iam_uid, args[3])) then return nil end
  local ex_1 = false
  local r_org_2 = row_get(T_org, args[2])
  if r_org_2 then
    if (r_org_2.owner_uid == args[1]) then
      ex_1 = true
    end
  end
  if not (ex_1) then return nil end
  local cte_allowed_uid = args[3]
  local ins_3 = { org_id = required(args[2]), uid = required(cte_allowed_uid), role = required(args[4]) }
  local hit_id_3, cur_3 = row_hit_get(T_org_member, 'u:org_member_key', T_org_member.uk_org_member_key, ins_3, true)
  if hit_id_3 then
    local upd_4 = ins_3.role
    cur_3.role = upd_4
    row_save(T_org_member, cur_3)
    HSET('u:org_member_key', T_org_member.uk_org_member_key(cur_3), cur_3.id .. cur_3.role)
    ins_3 = cur_3
  else
    row_ins(T_org_member, ins_3)
  end
  return ins_3.id
end

reg_rw('org_project_join_org', function(keys, args)
  if #args ~= 4 or #args[1] ~= 8 or #args[2] ~= 8 or #args[3] ~= 8 or #args[4] ~= 1 then error('invalid command arguments') end
  local event = T_audit_log.reserve('org_project_join_org')
  local result = T_audit_log.org_project_join_org_apply(keys, args)
  if type(result) == 'table' and result.err then return result end
  if not result then return result end
  event.uid, event.op_id, event.device_id = args[3], args[1], ZERO8
  event.org_id, event.project_id, event.site_id = args[2], ZERO8, ZERO8
  row_ins(T_audit_log, event)
  return result
end)

function T_audit_log.org_project_leave_org_apply(keys, args)
  local keys_1, rows_1, nk_1 = {}, {}, 0
  local key_2 = args[2]
  local key_3 = args[3]
  local r_org_member_4 = uidx_get(T_org_member, 'u:org_member_key', ((key_2 ~= nil and key_3 ~= nil) and (key_2 .. key_3) or nil), true)
  if r_org_member_4 then
    if (args[1] ~= nil and args[3] ~= nil and (args[1] ~= args[3])) then
      local ex_5 = false
      local r_org_6 = row_get(T_org, args[2])
      if r_org_6 then
        if (r_org_6.owner_uid == args[1]) then
          ex_5 = true
        end
      end
      if ex_5 then
        nk_1 = nk_1 + 1; keys_1[nk_1] = r_org_member_4.id; rows_1[nk_1] = r_org_member_4
      end
    end
  end
  local cte_r = zdel_batch(T_org_member, keys_1, rows_1)
  return (cte_r > 0)
end

reg_rw('org_project_leave_org', function(keys, args)
  if #args ~= 3 or #args[1] ~= 8 or #args[2] ~= 8 or #args[3] ~= 8 then error('invalid command arguments') end
  local event = T_audit_log.reserve('org_project_leave_org')
  local result = T_audit_log.org_project_leave_org_apply(keys, args)
  if type(result) == 'table' and result.err then return result end
  if not result then return result end
  event.uid, event.op_id, event.device_id = args[3], args[1], ZERO8
  event.org_id, event.project_id, event.site_id = args[2], ZERO8, ZERO8
  row_ins(T_audit_log, event)
  return result
end)

reg_ro('org_project_li', function(keys, args)
  local has_cur = sbyte(args[2], 1) == 1
  local lim = be4_dec(args[3])
  if lim == 0 then return { {}, NULL } end
  if lim > 1000 then error('LIMIT exceeds max_limit') end
  local pfx_1 = args[1]
  if pfx_1 == nil then return { {}, NULL } end
  local lo, hi = zbound(pfx_1, nil, nil)
  if lo == '+' or hi == '-' then return { {}, NULL } end
  if has_cur then
    local ck = pfx_1 .. args[4]
    local cb = '(' .. ck
    if lo == '-' then lo = cb else
      local lp, cp = ssub(lo, 2), ssub(cb, 2)
      if cp > lp or (cp == lp and ssub(cb, 1, 1) == '(') then lo = cb end
    end
  end
  local res_3, rn_4, last_cur_5 = {}, 0, NULL
  local scanned_6 = 0
  local budget_7 = lim * 8
  if budget_7 < 4000 then budget_7 = 4000 end
  local batch_8 = lim + 1
  while true do
    local z_9 = ZRANGE('i:org_project_org', lo, hi, 'BYLEX', 'LIMIT', 0, batch_8)
    local zn = #z_9
    if zn == 0 then break end
    scanned_6 = scanned_6 + zn
    local last_m = z_9[zn]
    for i = 1, #z_9 do
      z_9[i] = ssub(z_9[i], 9, 16)
    end
    local rows_10 = hmget_rows(T_org_project, z_9)
    for i = 1, #rows_10 do
      local r0_11 = rows_10[i]
      local ok_12 = true
      if ok_12 then
        if rn_4 == lim then return { res_3, last_cur_5 } end
        rn_4 = rn_4 + 1
        res_3[rn_4] = { r0_11.id, r0_11.name }
        last_cur_5 = r0_11.id
      end
    end
    if zn < batch_8 then return { res_3, NULL } end
    lo = '(' .. last_m
    if scanned_6 >= budget_7 then
      return { res_3, ssub(last_m, 9, 16) }
    end
    batch_8 = lim * 2
    if batch_8 < 64 then batch_8 = 64 elseif batch_8 > 512 then batch_8 = 512 end
  end
  return { res_3, NULL }
end)

reg_ro('org_project_member', function(keys, args)
  local key_2 = args[1]
  local key_3 = args[2]
  local u_m_4 = uidx_pk('u:org_member_key', ((key_2 ~= nil and key_3 ~= nil) and (key_2 .. key_3) or nil))
  if u_m_4 then
    return { { ssub(u_m_4, 1, 8), ssub(u_m_4, 9, 9) } }
  end
  return {}
end)

function T_audit_log.org_project_open_apply(keys, args)
  if not ((args[3] ~= nil and (int_cmp(args[3], ZERO8) > 0))) then return {} end
  if not ((args[4] ~= nil and (args[4] ~= ''))) then return {} end
  if not ((args[1] ~= nil and (args[1] ~= ''))) then return {} end
  if not ((args[2] ~= nil and (args[2] ~= ''))) then return {} end
  if not (row_exists(T_iam_uid, args[3])) then return {} end
  local cte_verified_uid = args[3]
  local ins_1 = { owner_uid = required(cte_verified_uid), creator_uid = required(cte_verified_uid), app = required(args[1]), customer = required(args[2]), name = required(args[4]) }
  local hit_id_1, cur_1 = row_hit_get(T_org, 'u:org_customer', T_org.uk_org_customer, ins_1)
  local ins_ok_1 = true
  if hit_id_1 then
    if (cur_1.owner_uid == ins_1.owner_uid) then
      local upd_2 = ins_1.owner_uid
      local oz_1_5 = cur_1.owner_uid .. cur_1.id
      cur_1.owner_uid = upd_2
      local nz_1_6 = cur_1.owner_uid .. cur_1.id
      row_save(T_org, cur_1)
      if oz_1_5 ~= nz_1_6 then
        if oz_1_5 ~= nil then ZREM('i:org_owner', oz_1_5) end
        if nz_1_6 ~= nil then ZADD('i:org_owner', nz_1_6) end
      end
      ins_1 = cur_1
    else
      ins_ok_1 = false
    end
  else
    row_ins(T_org, ins_1)
  end
  if not ins_ok_1 then ins_1 = nil end
  local cte_payer = nil
  if ins_1 then
    cte_payer = { id = ins_1.id }
  end
  local cte_membership = nil
  if cte_payer then
    local ins_7 = row_intern(T_org_member, 'u:org_member_key', T_org_member.uk_org_member_key, { org_id = required(cte_payer.id), uid = required(args[3]), role = '\001' }, true)
    if ins_7 then
      cte_membership = { org_id = ins_7.org_id }
    end
  end
  if not cte_membership then return {} end
  local ins_8 = row_intern(T_org_project, 'u:org_project_name', T_org_project.uk_org_project_name, { org_id = required(cte_membership.org_id), creator_uid = required(args[3]), name = '' })
  return { { ins_8.org_id, ins_8.id } }
end

reg_rw('org_project_open', function(keys, args)
  if #args ~= 4 or #args[3] ~= 8 then error('invalid command arguments') end
  local event = T_audit_log.reserve('org_project_open')
  local result = T_audit_log.org_project_open_apply(keys, args)
  if type(result) == 'table' and result.err then return result end
  if #result == 0 then return result end
  event.uid, event.op_id, event.device_id = args[3], ZERO8, ZERO8
  event.org_id, event.project_id, event.site_id = result[1][1], result[1][2], ZERO8
  row_ins(T_audit_log, event)
  return result
end)

reg_ro('org_project_org', function(keys, args)
  local r_t_2 = row_get(T_org, args[1])
  if r_t_2 then
    return { { r_t_2.owner_uid, r_t_2.name } }
  end
  return {}
end)

reg_ro('org_project_pending', function(keys, args)
  local has_cur = sbyte(args[4], 1) == 1
  local lim = be4_dec(args[5])
  if lim == 0 then return { {}, NULL } end
  if lim > 1000 then error('LIMIT exceeds max_limit') end
  local ex_1 = false
  local r_org_2 = row_get(T_org, args[2])
  if r_org_2 then
    if (r_org_2.owner_uid == args[1]) then
      ex_1 = true
    end
  end
  local ex_3 = false
  local r_org_project_4 = row_get(T_org_project, args[3])
  if r_org_project_4 then
    if (r_org_project_4.org_id == args[2]) then
      ex_3 = true
    end
  end
  if not (ex_1 and ex_3) then return { {}, NULL } end
  local pfx_5 = args[3]
  if pfx_5 == nil then return { {}, NULL } end
  local lo, hi = zbound(pfx_5, nil, nil)
  if lo == '+' or hi == '-' then return { {}, NULL } end
  if has_cur then
    local ck = pfx_5 .. args[6]
    local nxt = lex_next(ck)
    if not nxt then return { {}, NULL } end
    local cb = '[' .. nxt
    if lo == '-' then lo = cb else
      local lp, cp = ssub(lo, 2), ssub(cb, 2)
      if cp > lp or (cp == lp and ssub(cb, 1, 1) == '(') then lo = cb end
    end
  end
  local res_7, rn_8, last_cur_9 = {}, 0, NULL
  local scanned_10 = 0
  local budget_11 = lim * 8
  if budget_11 < 4000 then budget_11 = 4000 end
  local batch_12 = lim + 1
  while true do
    local z_13 = ZRANGE('i:org_db_request_key', lo, hi, 'BYLEX', 'LIMIT', 0, batch_12)
    local zn = #z_13
    if zn == 0 then break end
    scanned_10 = scanned_10 + zn
    local last_m = z_13[zn]
    for i = 1, #z_13 do
      z_13[i] = ssub(z_13[i], -8, -1)
    end
    local rows_14 = hmget_rows(T_org_db_request, z_13)
    for i = 1, #rows_14 do
      local r0_15 = rows_14[i]
      local ok_16 = true
      if ok_16 and not ((not (uidx_exists('u:org_project_db_ticket', r0_15.id)))) then ok_16 = false end
      if ok_16 then
        if rn_8 == lim then return { res_7, last_cur_9 } end
        rn_8 = rn_8 + 1
        res_7[rn_8] = { r0_15.request_id, r0_15.id, r0_15.member_id, r0_15.origin, r0_15.engine, r0_15.name, r0_15.ref_set, r0_15.ref_id }
        last_cur_9 = r0_15.request_id
      end
    end
    if zn < batch_12 then return { res_7, NULL } end
    lo = '(' .. last_m
    if scanned_10 >= budget_11 then
      return { res_7, ssub(last_m, 9, 16) }
    end
    batch_12 = lim * 2
    if batch_12 < 64 then batch_12 = 64 elseif batch_12 > 512 then batch_12 = 512 end
  end
  return { res_7, NULL }
end)

function T_audit_log.org_project_request_apply(keys, args)
  if not ((args[5] ~= nil and (int_cmp(args[5], ZERO8) > 0))) then return nil end
  if not ((args[6] ~= nil and (int_cmp(args[6], ZERO8) > 0))) then return nil end
  if not ((args[8] ~= nil and (args[8] ~= ''))) then return nil end
  if not ((args[7] ~= nil and (args[7] ~= ''))) then return nil end
  if not (((args[9] == '\001') or ((args[9] == '\000') and (args[10] == ZERO8)))) then return nil end
  local ex_1 = false
  local r_org_project_2 = row_get(T_org_project, args[3])
  if r_org_project_2 then
    if (r_org_project_2.org_id == args[2]) then
      ex_1 = true
    end
  end
  if not (ex_1) then return nil end
  local ex_3 = false
  local r_m_4 = row_get(T_org_member, args[4])
  if r_m_4 then
    if (r_m_4.org_id == args[2]) and (r_m_4.uid == args[1]) then
      local ex_5 = false
      local r_org_6 = row_get(T_org, args[2])
      if r_org_6 then
        if (r_org_6.owner_uid == args[1]) then
          ex_5 = true
        end
      end
      local ex_7 = false
      local key_8 = args[3]
      local key_9 = args[4]
      local r_org_project_member_10 = uidx_get(T_org_project_member, 'u:org_project_member_key', ((key_8 ~= nil and key_9 ~= nil) and (key_8 .. key_9) or nil), true)
      if r_org_project_member_10 then
        if (r_org_project_member_10.role == '\003') then
          ex_7 = true
        end
      end
      if (((r_m_4.role == '\003') or ex_5) or ex_7) then
        ex_3 = true
      end
    end
  end
  if not (ex_3) then return nil end
  local key_11 = args[3]
  local key_12 = args[7]
  local key_13 = args[8]
  if not ((not (uidx_exists('u:org_db_request_name', ((key_11 ~= nil and key_12 ~= nil and key_13 ~= nil) and (key_11 .. lex_esc(key_12) .. key_13) or nil))))) then return nil end
  local cte_allowed_project_id = args[3]
  local ins_14 = { project_id = required(cte_allowed_project_id), request_id = required(args[5]), member_id = required(args[4]), origin = required(args[6]), ref_set = required(args[9]), ref_id = required(args[10]), engine = required(args[7]), name = required(args[8]) }
  if row_conflict(T_org_db_request, 'u:org_db_request_key', T_org_db_request.uk_org_db_request_key, ins_14) then
    ins_14 = nil
  else
    if HEXISTS('u:org_db_request_name', T_org_db_request.uk_org_db_request_name(ins_14)) == 1 then return redis.error_reply('ERR unique violation: org_db_request_name') end
    row_ins(T_org_db_request, ins_14)
  end
  if not ins_14 then return nil end
  return ins_14.id
end

reg_rw('org_project_request', function(keys, args)
  if #args ~= 10 or #args[1] ~= 8 or #args[2] ~= 8 or #args[3] ~= 8 or #args[4] ~= 8 or #args[5] ~= 8 or #args[6] ~= 8 or #args[9] ~= 1 or #args[10] ~= 8 then error('invalid command arguments') end
  local event = T_audit_log.reserve('org_project_request')
  local result = T_audit_log.org_project_request_apply(keys, args)
  if type(result) == 'table' and result.err then return result end
  if not result then return result end
  event.uid, event.op_id, event.device_id = args[1], ZERO8, ZERO8
  event.org_id, event.project_id, event.site_id = args[2], args[3], ZERO8
  row_ins(T_audit_log, event)
  return result
end)

reg_ro('org_project_resolve', function(keys, args)
  local key_2 = args[1]
  local key_3 = args[2]
  local key_4 = args[3]
  local u_r_5 = uidx_pk('u:org_project_db_resource', ((key_2 ~= nil and key_3 ~= nil and key_4 ~= nil) and (key_2 .. lex_esc(key_3) .. key_4) or nil))
  if u_r_5 then
    return { { ssub(u_r_5, 9, 16), ssub(u_r_5, 1, 8) } }
  end
  return {}
end)

function T_audit_log.org_project_revoke_apply(keys, args)
  local keys_1, rows_1, nk_1 = {}, {}, 0
  local key_2 = args[4]
  local key_3 = args[5]
  local r_org_project_member_4 = uidx_get(T_org_project_member, 'u:org_project_member_key', ((key_2 ~= nil and key_3 ~= nil) and (key_2 .. key_3) or nil), true)
  if r_org_project_member_4 then
    local ex_5 = false
    local r_org_project_6 = row_get(T_org_project, args[4])
    if r_org_project_6 then
      if (r_org_project_6.org_id == args[3]) then
        ex_5 = true
      end
    end
    if ex_5 then
      local ex_7 = false
      local r_target_8 = row_get(T_org_member, args[5])
      if r_target_8 then
        if (r_target_8.uid == args[2]) and (r_target_8.org_id == args[3]) and ((r_target_8.role == '\001') or (r_target_8.role == '\002')) then
          ex_7 = true
        end
      end
      if ex_7 then
        local ex_9 = false
        local r_org_10 = row_get(T_org, args[3])
        if r_org_10 then
          if (args[2] ~= nil and (r_org_10.owner_uid ~= args[2])) then
            ex_9 = true
          end
        end
        if ex_9 then
          local ex_11 = false
          local r_org_12 = row_get(T_org, args[3])
          if r_org_12 then
            if (r_org_12.owner_uid == args[1]) then
              ex_11 = true
            end
          end
          local ex_13 = false
          local key_14 = args[3]
          local key_15 = args[1]
          local r_m_16 = uidx_get(T_org_member, 'u:org_member_key', ((key_14 ~= nil and key_15 ~= nil) and (key_14 .. key_15) or nil), true)
          if r_m_16 then
            local ex_17 = false
            local key_18 = args[4]
            local r_g_19 = uidx_get(T_org_project_member, 'u:org_project_member_key', ((key_18 ~= nil) and (key_18 .. r_m_16.id) or nil), true)
            if r_g_19 then
              if (r_g_19.role == '\003') then
                ex_17 = true
              end
            end
            local ex_20 = false
            local key_21 = args[4]
            local key_22 = args[5]
            local r_prior_23 = uidx_get(T_org_project_member, 'u:org_project_member_key', ((key_21 ~= nil and key_22 ~= nil) and (key_21 .. key_22) or nil), true)
            if r_prior_23 then
              if (r_prior_23.role == '\003') then
                ex_20 = true
              end
            end
            if ((r_m_16.role == '\003') or (ex_17 and (not (ex_20)))) then
              ex_13 = true
            end
          end
          if (ex_11 or ex_13) then
            nk_1 = nk_1 + 1; keys_1[nk_1] = r_org_project_member_4.id; rows_1[nk_1] = r_org_project_member_4
          end
        end
      end
    end
  end
  local cte_written = zdel_batch(T_org_project_member, keys_1, rows_1)
  return (cte_written > 0)
end

reg_rw('org_project_revoke', function(keys, args)
  if #args ~= 5 or #args[1] ~= 8 or #args[2] ~= 8 or #args[3] ~= 8 or #args[4] ~= 8 or #args[5] ~= 8 then error('invalid command arguments') end
  local event = T_audit_log.reserve('org_project_revoke')
  local result = T_audit_log.org_project_revoke_apply(keys, args)
  if type(result) == 'table' and result.err then return result end
  if not result then return result end
  event.uid, event.op_id, event.device_id = args[2], args[1], ZERO8
  event.org_id, event.project_id, event.site_id = args[3], args[4], ZERO8
  row_ins(T_audit_log, event)
  return result
end)

reg_ro('org_project_role', function(keys, args)
  local key_1 = args[1]
  local key_2 = args[2]
  local u_m_3 = uidx_pk('u:org_project_member_key', ((key_1 ~= nil and key_2 ~= nil) and (key_1 .. key_2) or nil))
  if u_m_3 then
    return ssub(u_m_3, 9, 9)
  end
  return nil
end)

reg_ro('org_project_roster', function(keys, args)
  local has_cur = sbyte(args[3], 1) == 1
  local lim = be4_dec(args[4])
  if lim == 0 then return { {}, NULL } end
  if lim > 1000 then error('LIMIT exceeds max_limit') end
  local ex_1 = false
  local r_o_2 = row_get(T_org, args[2])
  if r_o_2 then
    if (r_o_2.owner_uid == args[1]) then
      ex_1 = true
    end
  end
  local ex_3 = false
  local key_4 = args[2]
  local key_5 = args[1]
  local r_a_6 = uidx_get(T_org_member, 'u:org_member_key', ((key_4 ~= nil and key_5 ~= nil) and (key_4 .. key_5) or nil), true)
  if r_a_6 then
    if (r_a_6.role == '\003') then
      ex_3 = true
    end
  end
  if not ((ex_1 or ex_3)) then return { {}, NULL } end
  local pfx_7 = args[2]
  if pfx_7 == nil then return { {}, NULL } end
  local lo, hi = zbound(pfx_7, nil, nil)
  if lo == '+' or hi == '-' then return { {}, NULL } end
  if has_cur then
    local ck = pfx_7 .. args[5]
    local nxt = lex_next(ck)
    if not nxt then return { {}, NULL } end
    local cb = '[' .. nxt
    if lo == '-' then lo = cb else
      local lp, cp = ssub(lo, 2), ssub(cb, 2)
      if cp > lp or (cp == lp and ssub(cb, 1, 1) == '(') then lo = cb end
    end
  end
  local res_9, rn_10, last_cur_11 = {}, 0, NULL
  local scanned_12 = 0
  local budget_13 = lim * 8
  if budget_13 < 4000 then budget_13 = 4000 end
  local batch_14 = lim + 1
  while true do
    local z_15 = ZRANGE('i:org_member_key', lo, hi, 'BYLEX', 'LIMIT', 0, batch_14)
    local zn = #z_15
    if zn == 0 then break end
    scanned_12 = scanned_12 + zn
    local last_m = z_15[zn]
    for i = 1, #z_15 do
      z_15[i] = ssub(z_15[i], -8, -1)
    end
    local rows_16 = hmget_rows(T_org_member, z_15)
    local lookup_18 = hmget_map(T_iam_uid, rows_16, 'uid')
    for i = 1, #rows_16 do
      local r0_17 = rows_16[i]
      local ok_19 = true
      if ok_19 then
        if rn_10 == lim then return { res_9, last_cur_11 } end
        local sub_20
        local r_u_22 = lookup_18[r0_17.uid]
        if r_u_22 then
          sub_20 = r_u_22.name
        end
        local sub_23
        local pk_27 = args[2]
        local raw_26 = (pk_27 ~= nil) and HGET('t:org', pk_27) or nil
        if raw_26 then
          local v_o_28 = ssub(raw_26, 1, 8)
          sub_23 = v_o_28
        end
        rn_10 = rn_10 + 1
        res_9[rn_10] = { r0_17.uid, r0_17.id, r0_17.role, (sub_20 or ''), (sub_23 or ZERO8) }
        last_cur_11 = r0_17.uid
      end
    end
    if zn < batch_14 then return { res_9, NULL } end
    lo = '(' .. last_m
    if scanned_12 >= budget_13 then
      return { res_9, ssub(last_m, 9, 16) }
    end
    batch_14 = lim * 2
    if batch_14 < 64 then batch_14 = 64 elseif batch_14 > 512 then batch_14 = 512 end
  end
  return { res_9, NULL }
end)

function T_audit_log.org_project_set_cap_apply(keys, args)
  local cte_changed = 0
  local r_org_project_1 = row_get(T_org_project, args[2])
  if r_org_project_1 then
    local ex_2 = false
    local r_o_3 = row_get(T_org, r_org_project_1.org_id)
    if r_o_3 then
      if (r_o_3.owner_uid == args[1]) then
        ex_2 = true
      end
    end
    if ex_2 then
      local upd_4 = args[3]
      r_org_project_1.cap_minor = upd_4
      row_save(T_org_project, r_org_project_1)
      cte_changed = cte_changed + 1
    end
  end
  return (cte_changed > 0)
end

reg_rw('org_project_set_cap', function(keys, args)
  if #args ~= 3 or #args[1] ~= 8 or #args[2] ~= 8 or #args[3] ~= 8 then error('invalid command arguments') end
  local event = T_audit_log.reserve('org_project_set_cap')
  local result = T_audit_log.org_project_set_cap_apply(keys, args)
  if type(result) == 'table' and result.err then return result end
  if not result then return result end
  event.uid, event.op_id, event.device_id = args[1], ZERO8, ZERO8
  event.org_id, event.project_id, event.site_id = ZERO8, args[2], ZERO8
  row_ins(T_audit_log, event)
  return result
end)

function T_audit_log.org_project_set_role_apply(keys, args)
  if not ((args[6] ~= nil and (int_cmp(args[6], '\001') >= 0))) then return false end
  if not ((args[6] ~= nil and (int_cmp(args[6], '\003') <= 0))) then return false end
  local ex_1 = false
  local r_org_project_2 = row_get(T_org_project, args[4])
  if r_org_project_2 then
    if (r_org_project_2.org_id == args[3]) then
      ex_1 = true
    end
  end
  if not (ex_1) then return false end
  local ex_3 = false
  local r_target_4 = row_get(T_org_member, args[5])
  if r_target_4 then
    if (r_target_4.uid == args[2]) and (r_target_4.org_id == args[3]) and ((r_target_4.role == '\001') or (r_target_4.role == '\002')) then
      ex_3 = true
    end
  end
  if not (ex_3) then return false end
  local ex_5 = false
  local r_org_6 = row_get(T_org, args[3])
  if r_org_6 then
    if (args[2] ~= nil and (r_org_6.owner_uid ~= args[2])) then
      ex_5 = true
    end
  end
  if not (ex_5) then return false end
  local ex_7 = false
  local r_org_8 = row_get(T_org, args[3])
  if r_org_8 then
    if (r_org_8.owner_uid == args[1]) then
      ex_7 = true
    end
  end
  local ex_9 = false
  local key_10 = args[3]
  local key_11 = args[1]
  local r_m_12 = uidx_get(T_org_member, 'u:org_member_key', ((key_10 ~= nil and key_11 ~= nil) and (key_10 .. key_11) or nil), true)
  if r_m_12 then
    local ex_13 = false
    local key_14 = args[4]
    local r_g_15 = uidx_get(T_org_project_member, 'u:org_project_member_key', ((key_14 ~= nil) and (key_14 .. r_m_12.id) or nil), true)
    if r_g_15 then
      if (r_g_15.role == '\003') then
        ex_13 = true
      end
    end
    local ex_16 = false
    local key_17 = args[4]
    local key_18 = args[5]
    local r_prior_19 = uidx_get(T_org_project_member, 'u:org_project_member_key', ((key_17 ~= nil and key_18 ~= nil) and (key_17 .. key_18) or nil), true)
    if r_prior_19 then
      if (r_prior_19.role == '\003') then
        ex_16 = true
      end
    end
    if ((r_m_12.role == '\003') or (((args[6] ~= nil and (args[6] ~= '\003')) and ex_13) and (not (ex_16)))) then
      ex_9 = true
    end
  end
  if not ((ex_7 or ex_9)) then return false end
  local cte_allowed_member_id = args[5]
  local ins_20 = { project_id = required(args[4]), member_id = required(cte_allowed_member_id), role = required(args[6]) }
  local hit_id_20, cur_20 = row_hit_get(T_org_project_member, 'u:org_project_member_key', T_org_project_member.uk_org_project_member_key, ins_20, true)
  if hit_id_20 then
    local upd_21 = ins_20.role
    cur_20.role = upd_21
    row_save(T_org_project_member, cur_20)
    HSET('u:org_project_member_key', T_org_project_member.uk_org_project_member_key(cur_20), cur_20.id .. cur_20.role)
    ins_20 = cur_20
  else
    row_ins(T_org_project_member, ins_20)
  end
  local cte_written_id = ins_20.id
  return true
end

reg_rw('org_project_set_role', function(keys, args)
  if #args ~= 6 or #args[1] ~= 8 or #args[2] ~= 8 or #args[3] ~= 8 or #args[4] ~= 8 or #args[5] ~= 8 or #args[6] ~= 1 then error('invalid command arguments') end
  local event = T_audit_log.reserve('org_project_set_role')
  local result = T_audit_log.org_project_set_role_apply(keys, args)
  if type(result) == 'table' and result.err then return result end
  if not result then return result end
  event.uid, event.op_id, event.device_id = args[2], args[1], ZERO8
  event.org_id, event.project_id, event.site_id = args[3], args[4], ZERO8
  row_ins(T_audit_log, event)
  return result
end)

reg_ro('org_project_ticket', function(keys, args)
  local key_1 = args[3]
  local key_2 = args[5]
  local r_t_3 = uidx_get(T_org_db_request, 'u:org_db_request_key', ((key_1 ~= nil and key_2 ~= nil) and (key_1 .. key_2) or nil))
  if r_t_3 then
    local ex_4 = false
    local r_org_5 = row_get(T_org, args[2])
    if r_org_5 then
      if (r_org_5.owner_uid == args[1]) then
        ex_4 = true
      end
    end
    if ((r_t_3.member_id == args[4]) or (ex_4 and uidx_exists('u:org_project_db_ticket', r_t_3.id))) then
      local ex_6 = false
      local r_org_project_7 = row_get(T_org_project, args[3])
      if r_org_project_7 then
        if (r_org_project_7.org_id == args[2]) then
          ex_6 = true
        end
      end
      if ex_6 then
        local ex_8 = false
        local r_m_9 = row_get(T_org_member, args[4])
        if r_m_9 then
          if (r_m_9.org_id == args[2]) and (r_m_9.uid == args[1]) then
            local ex_10 = false
            local r_org_11 = row_get(T_org, args[2])
            if r_org_11 then
              if (r_org_11.owner_uid == args[1]) then
                ex_10 = true
              end
            end
            local ex_12 = false
            local key_13 = args[3]
            local key_14 = args[4]
            local r_org_project_member_15 = uidx_get(T_org_project_member, 'u:org_project_member_key', ((key_13 ~= nil and key_14 ~= nil) and (key_13 .. key_14) or nil), true)
            if r_org_project_member_15 then
              if (r_org_project_member_15.role == '\003') then
                ex_12 = true
              end
            end
            if (((r_m_9.role == '\003') or ex_10) or ex_12) then
              ex_8 = true
            end
          end
        end
        if ex_8 then
          local sub_16
          local u_d_18 = uidx_pk('u:org_project_db_ticket', r_t_3.id)
          if u_d_18 then
            sub_16 = ssub(u_d_18, 9, 16)
          end
          local sub_19
          local pk_d_22 = uidx_pk('u:org_project_db_ticket', r_t_3.id)
          if pk_d_22 then
            local raw_23 = HGET('t:org_project_db', ssub(pk_d_22, 1, 8))
            if raw_23 then
              local v_d_24 = ssub(raw_23, 17, 20)
              sub_19 = v_d_24
            end
          end
          return { { r_t_3.id, r_t_3.origin, r_t_3.engine, r_t_3.name, r_t_3.ref_set, r_t_3.ref_id, (sub_16 or ZERO8), (sub_19 or '\000\000\000\000') } }
        end
      end
    end
  end
  return {}
end)

reg_ro('bill_access', function(keys, args)
  local cmp_1
  if args[3] ~= nil then cmp_1 = (args[3] == ZERO8) end
  local ex_2 = false
  local r_org_project_3 = row_get(T_org_project, args[3])
  if r_org_project_3 then
    if (r_org_project_3.org_id == args[2]) then
      ex_2 = true
    end
  end
  local ex_4 = false
  local r_org_5 = row_get(T_org, args[2])
  if r_org_5 then
    if (r_org_5.owner_uid == args[1]) then
      ex_4 = true
    end
  end
  local ex_6 = false
  local key_7 = args[2]
  local key_8 = args[1]
  local r_m_9 = uidx_get(T_org_member, 'u:org_member_key', ((key_7 ~= nil and key_8 ~= nil) and (key_7 .. key_8) or nil), true)
  if r_m_9 then
    local key_10 = args[3]
    if ((int_cmp(r_m_9.role, '\002') >= 0) or ((args[3] ~= nil and (int_cmp(args[3], ZERO8) > 0)) and uidx_exists('u:org_project_member_key', ((key_10 ~= nil) and (key_10 .. r_m_9.id) or nil)))) then
      ex_6 = true
    end
  end
  return sql_and(sql_or(cmp_1, ex_2), sql_or(ex_4, ex_6))
end)

reg_ro('bill_by_org', function(keys, args)
  local has_cur = sbyte(args[4], 1) == 1
  local lim = be4_dec(args[5])
  if lim == 0 then return { {}, NULL } end
  if lim > 1000 then error('LIMIT exceeds max_limit') end
  local ex_1 = false
  local r_o_2 = row_get(T_org, args[3])
  if r_o_2 then
    if (r_o_2.owner_uid == args[1]) then
      ex_1 = true
    end
  end
  local ex_3 = false
  local key_4 = args[3]
  local key_5 = args[1]
  local r_m_6 = uidx_get(T_org_member, 'u:org_member_key', ((key_4 ~= nil and key_5 ~= nil) and (key_4 .. key_5) or nil), true)
  if r_m_6 then
    if (int_cmp(r_m_6.role, '\002') >= 0) then
      ex_3 = true
    end
  end
  if not ((ex_1 or ex_3)) then return { {}, NULL } end
  local key_7 = args[2]
  local key_8 = args[3]
  local pfx_9 = ((key_7 ~= nil and key_8 ~= nil) and (key_7 .. key_8) or nil)
  if pfx_9 == nil then return { {}, NULL } end
  local lo, hi = zbound(pfx_9, nil, nil)
  if lo == '+' or hi == '-' then return { {}, NULL } end
  if has_cur then
    local ck = pfx_9 .. args[6]
    local cb = '(' .. ck
    if lo == '-' then lo = cb else
      local lp, cp = ssub(lo, 2), ssub(cb, 2)
      if cp > lp or (cp == lp and ssub(cb, 1, 1) == '(') then lo = cb end
    end
  end
  local res_11, rn_12, last_cur_13 = {}, 0, NULL
  local scanned_14 = 0
  local budget_15 = lim * 8
  if budget_15 < 4000 then budget_15 = 4000 end
  local batch_16 = lim + 1
  while true do
    local z_17 = ZRANGE('i:bill_usage_org', lo, hi, 'BYLEX', 'LIMIT', 0, batch_16)
    local zn = #z_17
    if zn == 0 then break end
    scanned_14 = scanned_14 + zn
    local last_m = z_17[zn]
    for i = 1, #z_17 do
      z_17[i] = ssub(z_17[i], 13, 20)
    end
    local rows_18 = hmget_rows(T_bill_usage, z_17)
    for i = 1, #rows_18 do
      local r0_19 = rows_18[i]
      local ok_20 = true
      if ok_20 then
        if rn_12 == lim then return { res_11, last_cur_13 } end
        rn_12 = rn_12 + 1
        res_11[rn_12] = { r0_19.id, r0_19.project_id, r0_19.origin, r0_19.engine, r0_19.db_id, r0_19.label, r0_19.as_of_ms, r0_19.cpu_us, r0_19.live_byte, r0_19.byte_day, r0_19.share_cnt, r0_19.ref_set, r0_19.ref_id }
        last_cur_13 = r0_19.id
      end
    end
    if zn < batch_16 then return { res_11, NULL } end
    lo = '(' .. last_m
    if scanned_14 >= budget_15 then
      return { res_11, ssub(last_m, 13, 20) }
    end
    batch_16 = lim * 2
    if batch_16 < 64 then batch_16 = 64 elseif batch_16 > 512 then batch_16 = 512 end
  end
  return { res_11, NULL }
end)

reg_ro('bill_by_project', function(keys, args)
  local has_cur = sbyte(args[5], 1) == 1
  local lim = be4_dec(args[6])
  if lim == 0 then return { {}, NULL } end
  if lim > 1000 then error('LIMIT exceeds max_limit') end
  local ex_1 = false
  local r_p_2 = row_get(T_org_project, args[3])
  if r_p_2 then
    if (r_p_2.org_id == args[4]) then
      ex_1 = true
    end
  end
  local ex_3 = false
  local r_o_4 = row_get(T_org, args[4])
  if r_o_4 then
    if (r_o_4.owner_uid == args[1]) then
      ex_3 = true
    end
  end
  local ex_5 = false
  local key_6 = args[4]
  local key_7 = args[1]
  local r_m_8 = uidx_get(T_org_member, 'u:org_member_key', ((key_6 ~= nil and key_7 ~= nil) and (key_6 .. key_7) or nil), true)
  if r_m_8 then
    local key_9 = args[3]
    if ((int_cmp(r_m_8.role, '\002') >= 0) or uidx_exists('u:org_project_member_key', ((key_9 ~= nil) and (key_9 .. r_m_8.id) or nil))) then
      ex_5 = true
    end
  end
  if not (ex_1 and (ex_3 or ex_5)) then return { {}, NULL } end
  local key_10 = args[2]
  local key_11 = args[3]
  local key_12 = args[4]
  local pfx_13 = ((key_10 ~= nil and key_11 ~= nil and key_12 ~= nil) and (key_10 .. key_11 .. key_12) or nil)
  if pfx_13 == nil then return { {}, NULL } end
  local lo, hi = zbound(pfx_13, nil, nil)
  if lo == '+' or hi == '-' then return { {}, NULL } end
  if has_cur then
    local ck = pfx_13 .. args[7]
    local cb = '(' .. ck
    if lo == '-' then lo = cb else
      local lp, cp = ssub(lo, 2), ssub(cb, 2)
      if cp > lp or (cp == lp and ssub(cb, 1, 1) == '(') then lo = cb end
    end
  end
  local res_15, rn_16, last_cur_17 = {}, 0, NULL
  local scanned_18 = 0
  local budget_19 = lim * 8
  if budget_19 < 4000 then budget_19 = 4000 end
  local batch_20 = lim + 1
  while true do
    local z_21 = ZRANGE('i:bill_usage_project', lo, hi, 'BYLEX', 'LIMIT', 0, batch_20)
    local zn = #z_21
    if zn == 0 then break end
    scanned_18 = scanned_18 + zn
    local last_m = z_21[zn]
    for i = 1, #z_21 do
      z_21[i] = ssub(z_21[i], 21, 28)
    end
    local rows_22 = hmget_rows(T_bill_usage, z_21)
    for i = 1, #rows_22 do
      local r0_23 = rows_22[i]
      local ok_24 = true
      if ok_24 then
        if rn_16 == lim then return { res_15, last_cur_17 } end
        rn_16 = rn_16 + 1
        res_15[rn_16] = { r0_23.id, r0_23.project_id, r0_23.origin, r0_23.engine, r0_23.db_id, r0_23.label, r0_23.as_of_ms, r0_23.cpu_us, r0_23.live_byte, r0_23.byte_day, r0_23.share_cnt, r0_23.ref_set, r0_23.ref_id }
        last_cur_17 = r0_23.id
      end
    end
    if zn < batch_20 then return { res_15, NULL } end
    lo = '(' .. last_m
    if scanned_18 >= budget_19 then
      return { res_15, ssub(last_m, 21, 28) }
    end
    batch_20 = lim * 2
    if batch_20 < 64 then batch_20 = 64 elseif batch_20 > 512 then batch_20 = 512 end
  end
  return { res_15, NULL }
end)

function T_audit_log.bill_close_apply(keys, args)
  if not ((args[11] ~= nil and (args[11] ~= ''))) then return nil end
  if not ((args[4] ~= nil and (int_cmp(args[4], ZERO8) > 0))) then return nil end
  local ex_1 = false
  local r_bill_policy_2 = row_get(T_bill_policy, args[3])
  if r_bill_policy_2 then
    if (r_bill_policy_2.org_id == args[1]) and (r_bill_policy_2.period == args[2]) and ((r_bill_policy_2.free == '\000') or (args[10] == '\000\000\000\000\000\000\000\000\000\000\000\000\000\000\000\000')) then
      ex_1 = true
    end
  end
  if not (ex_1) then return nil end
  local key_3 = args[2]
  local key_4 = args[1]
  local pfx_5 = ((key_3 ~= nil and key_4 ~= nil) and (key_3 .. key_4) or nil)
  local key_6 = args[5]
  if not ((not (((key_6 ~= nil and pfx_5 and zscan('i:bill_usage_org', pfx_5, '(' .. pfx_5 .. key_6, nil, 1) or {})[1] ~= nil)))) then return nil end
  local ex_7 = false
  local stop_8 = false
  local pfx_9 = args[1]
  local key_10 = args[6]
  if pfx_9 ~= nil and key_10 ~= nil then
    local cur_11 = '(' .. pfx_9 .. key_10
    repeat
      local z_12 = zscan('i:org_project_db_payer', pfx_9, cur_11, nil, CHUNK)
      for i = 1, #z_12 do
        local zm_13 = z_12[i]
        local r_d_14 = row_get(T_org_project_db, ssub(zm_13, 9, 16))
        if r_d_14 then
          if (args[2] ~= nil and (int_cmp(r_d_14.first_period, args[2]) <= 0)) then
            ex_7 = true
            stop_8 = true
          end
        end
        if stop_8 then break end
      end
      if stop_8 or #z_12 < CHUNK then break end
      cur_11 = '(' .. z_12[#z_12]
    until false
  end
  if not ((not (ex_7))) then return nil end
  local cte_valid_org_id = args[1]
  local ins_15 = { org_id = required(cte_valid_org_id), period = required(args[2]), policy_id = required(args[3]), end_ms = required(args[4]), last_id = required(args[5]), cpu_us = required(args[7]), live_byte = required(args[8]), byte_day = required(args[9]), amount_minor = required(args[10]), source_ref = required(args[11]) }
  local hit_id_15, cur_15 = row_hit_get(T_bill_statement, 'u:bill_statement_month', T_bill_statement.uk_bill_statement_month, ins_15)
  local ins_ok_15 = true
  if hit_id_15 then
    if ((((((((cur_15.source_ref == ins_15.source_ref) and (cur_15.policy_id == ins_15.policy_id)) and (cur_15.end_ms == ins_15.end_ms)) and (cur_15.last_id == ins_15.last_id)) and (cur_15.cpu_us == ins_15.cpu_us)) and (cur_15.live_byte == ins_15.live_byte)) and (cur_15.byte_day == ins_15.byte_day)) and (cur_15.amount_minor == ins_15.amount_minor)) then
      local upd_16 = ins_15.last_id
      cur_15.last_id = upd_16
      row_save(T_bill_statement, cur_15)
      ins_15 = cur_15
    else
      ins_ok_15 = false
    end
  else
    row_ins(T_bill_statement, ins_15)
  end
  if not ins_ok_15 then return nil end
  return ins_15.id
end

reg_rw('bill_close', function(keys, args)
  if #args ~= 11 or #args[1] ~= 8 or #args[2] ~= 4 or #args[3] ~= 8 or #args[4] ~= 8 or #args[5] ~= 8 or #args[6] ~= 8 or #args[7] ~= 16 or #args[8] ~= 8 or #args[9] ~= 16 or #args[10] ~= 16 then error('invalid command arguments') end
  local event = T_audit_log.reserve('bill_close')
  local result = T_audit_log.bill_close_apply(keys, args)
  if type(result) == 'table' and result.err then return result end
  if not result then return result end
  event.uid, event.op_id, event.device_id = ZERO8, ZERO8, ZERO8
  event.org_id, event.project_id, event.site_id = args[1], ZERO8, ZERO8
  row_ins(T_audit_log, event)
  return result
end)

reg_ro('bill_current', function(keys, args)
  local key_1 = args[1]
  local key_2 = args[2]
  local r_p_3 = uidx_get(T_bill_policy, 'u:bill_policy_month', ((key_1 ~= nil and key_2 ~= nil) and (key_1 .. key_2) or nil))
  if r_p_3 then
    local key_4 = args[1]
    local key_5 = args[2]
    local ex_6 = false
    local stop_7 = false
    local pfx_8 = args[1]
    if pfx_8 ~= nil then
      local cur_9 = '(' .. pfx_8 .. r_p_3.binding_id
      repeat
        local z_10 = zscan('i:org_project_db_payer', pfx_8, cur_9, nil, CHUNK)
        for i = 1, #z_10 do
          local zm_11 = z_10[i]
          local r_d_12 = row_get(T_org_project_db, ssub(zm_11, 9, 16))
          if r_d_12 then
            if (args[2] ~= nil and (int_cmp(r_d_12.first_period, args[2]) <= 0)) then
              ex_6 = true
              stop_7 = true
            end
          end
          if stop_7 then break end
        end
        if stop_7 or #z_10 < CHUNK then break end
        cur_9 = '(' .. z_10[#z_10]
      until false
    end
    local key_13 = args[2]
    local key_14 = args[1]
    local pfx_15 = ((key_13 ~= nil and key_14 ~= nil) and (key_13 .. key_14) or nil)
    if (uidx_exists('u:bill_statement_month', ((key_4 ~= nil and key_5 ~= nil) and (key_4 .. key_5) or nil)) or ((not (ex_6)) and (not (((pfx_15 and zscan('i:bill_usage_org', pfx_15, '(' .. pfx_15 .. r_p_3.last_id, nil, 1) or {})[1] ~= nil))))) then
      local sub_16
      local key_18 = args[1]
      local key_19 = args[2]
      local pk_s_21 = uidx_pk('u:bill_statement_month', ((key_18 ~= nil and key_19 ~= nil) and (key_18 .. key_19) or nil))
      if pk_s_21 then
        local raw_22 = HGET('t:bill_statement', pk_s_21)
        if raw_22 then
          local v_s_23 = ssub(raw_22, 21, 28)
          sub_16 = v_s_23
        end
      end
      local sub_24
      local key_26 = args[1]
      local key_27 = args[2]
      local pk_s_29 = uidx_pk('u:bill_statement_month', ((key_26 ~= nil and key_27 ~= nil) and (key_26 .. key_27) or nil))
      if pk_s_29 then
        local raw_30 = HGET('t:bill_statement', pk_s_29)
        if raw_30 then
          local v_s_31 = ssub(raw_30, 77, 92)
          sub_24 = v_s_31
        end
      end
      local sub_32
      local key_34 = args[1]
      local key_35 = args[2]
      local pk_s_37 = uidx_pk('u:bill_statement_month', ((key_34 ~= nil and key_35 ~= nil) and (key_34 .. key_35) or nil))
      if pk_s_37 then
        local raw_38 = HGET('t:bill_statement', pk_s_37)
        if raw_38 then
          local v_s_39 = ssub(raw_38, 29, 36)
          sub_32 = v_s_39
        end
      end
      return { { (sub_16 or r_p_3.as_of_ms), (sub_24 or r_p_3.estimated_minor), (sub_32 or r_p_3.last_id) } }
    end
  end
  return {}
end)

function T_audit_log.bill_estimate_apply(keys, args)
  local cte_changed = 0
  local key_1 = args[1]
  local key_2 = args[2]
  local r_bill_policy_3 = uidx_get(T_bill_policy, 'u:bill_policy_month', ((key_1 ~= nil and key_2 ~= nil) and (key_1 .. key_2) or nil))
  if r_bill_policy_3 then
    if (args[3] ~= nil and (int_cmp(r_bill_policy_3.as_of_ms, args[3]) <= 0)) then
      local key_4 = args[2]
      local key_5 = args[1]
      local pfx_6 = ((key_4 ~= nil and key_5 ~= nil) and (key_4 .. key_5) or nil)
      local key_7 = args[5]
      if (not (((key_7 ~= nil and pfx_6 and zscan('i:bill_usage_org', pfx_6, '(' .. pfx_6 .. key_7, nil, 1) or {})[1] ~= nil))) then
        local ex_8 = false
        local stop_9 = false
        local pfx_10 = args[1]
        local key_11 = args[6]
        if pfx_10 ~= nil and key_11 ~= nil then
          local cur_12 = '(' .. pfx_10 .. key_11
          repeat
            local z_13 = zscan('i:org_project_db_payer', pfx_10, cur_12, nil, CHUNK)
            for i = 1, #z_13 do
              local zm_14 = z_13[i]
              local r_d_15 = row_get(T_org_project_db, ssub(zm_14, 9, 16))
              if r_d_15 then
                if (args[2] ~= nil and (int_cmp(r_d_15.first_period, args[2]) <= 0)) then
                  ex_8 = true
                  stop_9 = true
                end
              end
              if stop_9 then break end
            end
            if stop_9 or #z_13 < CHUNK then break end
            cur_12 = '(' .. z_13[#z_13]
          until false
        end
        if (not (ex_8)) then
          local key_16 = args[1]
          local key_17 = args[2]
          if (not (uidx_exists('u:bill_statement_month', ((key_16 ~= nil and key_17 ~= nil) and (key_16 .. key_17) or nil)))) then
            local upd_18 = required(args[3])
            local upd_19 = required(args[4])
            local upd_20 = required(args[5])
            local upd_21 = required(args[6])
            r_bill_policy_3.as_of_ms = upd_18
            r_bill_policy_3.estimated_minor = upd_19
            r_bill_policy_3.last_id = upd_20
            r_bill_policy_3.binding_id = upd_21
            row_save(T_bill_policy, r_bill_policy_3)
            cte_changed = cte_changed + 1
          end
        end
      end
    end
  end
  return (cte_changed > 0)
end

reg_rw('bill_estimate', function(keys, args)
  if #args ~= 6 or #args[1] ~= 8 or #args[2] ~= 4 or #args[3] ~= 8 or #args[4] ~= 16 or #args[5] ~= 8 or #args[6] ~= 8 then error('invalid command arguments') end
  local event = T_audit_log.reserve('bill_estimate')
  local result = T_audit_log.bill_estimate_apply(keys, args)
  if type(result) == 'table' and result.err then return result end
  if not result then return result end
  event.uid, event.op_id, event.device_id = ZERO8, ZERO8, ZERO8
  event.org_id, event.project_id, event.site_id = args[1], ZERO8, ZERO8
  row_ins(T_audit_log, event)
  return result
end)

reg_ro('bill_export', function(keys, args)
  local key_1 = args[5]
  local key_2 = args[6]
  local key_3 = args[7]
  local key_4 = args[8]
  local r_b_5 = uidx_get(T_bill_usage, 'u:bill_usage_resource', ((key_1 ~= nil and key_2 ~= nil and key_3 ~= nil and key_4 ~= nil) and (key_1 .. key_2 .. lex_esc(key_3) .. key_4) or nil))
  if r_b_5 then
    if (r_b_5.org_id == args[2]) and (r_b_5.project_id == args[3]) and (r_b_5.ref_set == '\001') and (r_b_5.ref_id == args[4]) and (int_cmp(r_b_5.as_of_ms, ZERO8) > 0) then
      local ex_6 = false
      local r_org_7 = row_get(T_org, args[2])
      if r_org_7 then
        if (r_org_7.owner_uid == args[1]) then
          ex_6 = true
        end
      end
      local ex_8 = false
      local key_9 = args[2]
      local key_10 = args[1]
      local r_m_11 = uidx_get(T_org_member, 'u:org_member_key', ((key_9 ~= nil and key_10 ~= nil) and (key_9 .. key_10) or nil), true)
      if r_m_11 then
        local key_12 = args[3]
        if ((int_cmp(r_m_11.role, '\002') >= 0) or uidx_exists('u:org_project_member_key', ((key_12 ~= nil) and (key_12 .. r_m_11.id) or nil))) then
          ex_8 = true
        end
      end
      if (ex_6 or ex_8) then
        local sub_13
        local key_15 = args[2]
        local key_16 = args[5]
        local pk_s_18 = uidx_pk('u:bill_statement_month', ((key_15 ~= nil and key_16 ~= nil) and (key_15 .. key_16) or nil))
        if pk_s_18 then
          local raw_19 = HGET('t:bill_statement', pk_s_18)
          if raw_19 then
            local v_s_20 = ssub(raw_19, 29, 36)
            sub_13 = v_s_20
          end
        end
        local coal_21 = sub_13
        if coal_21 == nil then
          local sub_22
          local key_24 = args[2]
          local key_25 = args[5]
          local pk_p_27 = uidx_pk('u:bill_policy_month', ((key_24 ~= nil and key_25 ~= nil) and (key_24 .. key_25) or nil))
          if pk_p_27 then
            local raw_28 = HGET('t:bill_policy', pk_p_27)
            if raw_28 then
              local v_p_29 = ssub(raw_28, 87, 94)
              sub_22 = v_p_29
            end
          end
          coal_21 = sub_22
        end
        if (coal_21 ~= nil and (int_cmp(r_b_5.id, coal_21) <= 0)) then
          local sub_30
          local key_32 = args[2]
          local key_33 = args[5]
          local pk_s_35 = uidx_pk('u:bill_statement_month', ((key_32 ~= nil and key_33 ~= nil) and (key_32 .. key_33) or nil))
          if pk_s_35 then
            local raw_36 = HGET('t:bill_statement', pk_s_35)
            if raw_36 then
              local v_s_37 = ssub(raw_36, 21, 28)
              sub_30 = v_s_37
            end
          end
          local coal_38 = sub_30
          if coal_38 == nil then
            local sub_39
            local key_41 = args[2]
            local key_42 = args[5]
            local r_p_43 = uidx_get(T_bill_policy, 'u:bill_policy_month', ((key_41 ~= nil and key_42 ~= nil) and (key_41 .. key_42) or nil))
            if r_p_43 then
              local ex_44 = false
              local stop_45 = false
              local pfx_46 = args[2]
              if pfx_46 ~= nil then
                local cur_47 = '(' .. pfx_46 .. r_p_43.binding_id
                repeat
                  local z_48 = zscan('i:org_project_db_payer', pfx_46, cur_47, nil, CHUNK)
                  for i = 1, #z_48 do
                    local zm_49 = z_48[i]
                    local r_d_50 = row_get(T_org_project_db, ssub(zm_49, 9, 16))
                    if r_d_50 then
                      if (args[5] ~= nil and (int_cmp(r_d_50.first_period, args[5]) <= 0)) then
                        ex_44 = true
                        stop_45 = true
                      end
                    end
                    if stop_45 then break end
                  end
                  if stop_45 or #z_48 < CHUNK then break end
                  cur_47 = '(' .. z_48[#z_48]
                until false
              end
              if (not (ex_44)) then
                local key_51 = args[5]
                local key_52 = args[2]
                local pfx_53 = ((key_51 ~= nil and key_52 ~= nil) and (key_51 .. key_52) or nil)
                if (not (((pfx_53 and zscan('i:bill_usage_org', pfx_53, '(' .. pfx_53 .. r_p_43.last_id, nil, 1) or {})[1] ~= nil))) then
                  sub_39 = r_p_43.as_of_ms
                end
              end
            end
            coal_38 = sub_39
          end
          if (r_b_5.as_of_ms == coal_38) then
            return { { r_b_5.label, r_b_5.as_of_ms, r_b_5.cpu_us, r_b_5.live_byte, r_b_5.byte_day } }
          end
        end
      end
    end
  end
  return {}
end)

reg_ro('bill_get', function(keys, args)
  local key_2 = args[1]
  local key_3 = args[2]
  local key_4 = args[3]
  local key_5 = args[4]
  local r_b_7 = uidx_get(T_bill_usage, 'u:bill_usage_resource', ((key_2 ~= nil and key_3 ~= nil and key_4 ~= nil and key_5 ~= nil) and (key_2 .. key_3 .. lex_esc(key_4) .. key_5) or nil))
  if r_b_7 then
    return { { r_b_7.project_id, r_b_7.org_id, r_b_7.label, r_b_7.as_of_ms, r_b_7.cpu_us, r_b_7.live_byte, r_b_7.byte_day, r_b_7.share_cnt, r_b_7.id } }
  end
  return {}
end)

reg_ro('bill_history', function(keys, args)
  local has_cur = sbyte(args[3], 1) == 1
  local lim = be4_dec(args[4])
  if lim == 0 then return { {}, NULL } end
  if lim > 1000 then error('LIMIT exceeds max_limit') end
  local ex_1 = false
  local r_o_2 = row_get(T_org, args[2])
  if r_o_2 then
    if (r_o_2.owner_uid == args[1]) then
      ex_1 = true
    end
  end
  local ex_3 = false
  local key_4 = args[2]
  local key_5 = args[1]
  local r_m_6 = uidx_get(T_org_member, 'u:org_member_key', ((key_4 ~= nil and key_5 ~= nil) and (key_4 .. key_5) or nil), true)
  if r_m_6 then
    if (int_cmp(r_m_6.role, '\002') >= 0) then
      ex_3 = true
    end
  end
  if not ((ex_1 or ex_3)) then return { {}, NULL } end
  local pfx_7 = args[2]
  if pfx_7 == nil then return { {}, NULL } end
  local lo, hi = zbound(pfx_7, nil, nil)
  if lo == '+' or hi == '-' then return { {}, NULL } end
  if has_cur then
    local ck = pfx_7 .. args[5]
    local cb = '(' .. ck
    if hi == '+' then hi = cb else
      local hp, cp = ssub(hi, 2), ssub(cb, 2)
      if cp < hp or (cp == hp and ssub(cb, 1, 1) == '(') then hi = cb end
    end
  end
  local res_9, rn_10, last_cur_11 = {}, 0, NULL
  local scanned_12 = 0
  local budget_13 = lim * 8
  if budget_13 < 4000 then budget_13 = 4000 end
  local batch_14 = lim + 1
  while true do
    local z_15 = ZRANGE('i:bill_statement_month', hi, lo, 'BYLEX', 'REV', 'LIMIT', 0, batch_14)
    local zn = #z_15
    if zn == 0 then break end
    scanned_12 = scanned_12 + zn
    local last_m = z_15[zn]
    for i = 1, #z_15 do
      z_15[i] = ssub(z_15[i], -8, -1)
    end
    local rows_16 = hmget_rows(T_bill_statement, z_15)
    for i = 1, #rows_16 do
      local r0_17 = rows_16[i]
      local ok_18 = true
      if ok_18 then
        if rn_10 == lim then return { res_9, last_cur_11 } end
        local sub_19
        local raw_22 = HGET('t:bill_policy', r0_17.policy_id)
        if raw_22 then
          local v_p_23 = ssub(raw_22, 111, 118)
          local raw_25 = HGET('t:fx_currency', v_p_23)
          if raw_25 then
            local v_f_26 = ssub(raw_25, 3)
            sub_19 = v_f_26
          end
        end
        local sub_27
        local raw_30 = HGET('t:bill_policy', r0_17.policy_id)
        if raw_30 then
          local v_p_31 = ssub(raw_30, 111, 118)
          local raw_33 = HGET('t:fx_currency', v_p_31)
          if raw_33 then
            local v_f_34 = ssub(raw_33, 1, 1)
            sub_27 = v_f_34
          end
        end
        rn_10 = rn_10 + 1
        res_9[rn_10] = { r0_17.period, r0_17.id, (sub_19 or ''), (sub_27 or '\000'), r0_17.amount_minor, r0_17.end_ms, r0_17.cpu_us, r0_17.live_byte, r0_17.byte_day }
        last_cur_11 = r0_17.period
      end
    end
    if zn < batch_14 then return { res_9, NULL } end
    hi = '(' .. last_m
    if scanned_12 >= budget_13 then
      return { res_9, ssub(last_m, 9, 12) }
    end
    batch_14 = lim * 2
    if batch_14 < 64 then batch_14 = 64 elseif batch_14 > 512 then batch_14 = 512 end
  end
  return { res_9, NULL }
end)

reg_ro('bill_inventory', function(keys, args)
  local has_cur = sbyte(args[3], 1) == 1
  local lim = be4_dec(args[4])
  if lim == 0 then return { {}, NULL } end
  if lim > 1000 then error('LIMIT exceeds max_limit') end
  local pfx_1 = args[1]
  if pfx_1 == nil then return { {}, NULL } end
  local lo, hi = zbound(pfx_1, nil, nil)
  if lo == '+' or hi == '-' then return { {}, NULL } end
  if has_cur then
    local ck = pfx_1 .. args[5]
    local cb = '(' .. ck
    if lo == '-' then lo = cb else
      local lp, cp = ssub(lo, 2), ssub(cb, 2)
      if cp > lp or (cp == lp and ssub(cb, 1, 1) == '(') then lo = cb end
    end
  end
  local res_3, rn_4, last_cur_5 = {}, 0, NULL
  local scanned_6 = 0
  local budget_7 = lim * 8
  if budget_7 < 4000 then budget_7 = 4000 end
  local batch_8 = lim + 1
  while true do
    local z_9 = ZRANGE('i:org_project_db_payer', lo, hi, 'BYLEX', 'LIMIT', 0, batch_8)
    local zn = #z_9
    if zn == 0 then break end
    scanned_6 = scanned_6 + zn
    local last_m = z_9[zn]
    for i = 1, #z_9 do
      z_9[i] = ssub(z_9[i], 9, 16)
    end
    local rows_10 = hmget_rows(T_org_project_db, z_9)
    local lookup_12 = hmget_map(T_org_db_request, rows_10, 'ticket_id')
    for i = 1, #rows_10 do
      local r0_11 = rows_10[i]
      local ok_13 = true
      if ok_13 and not ((args[2] ~= nil and (int_cmp(r0_11.first_period, args[2]) <= 0))) then ok_13 = false end
      if ok_13 then
        if rn_4 == lim then return { res_3, last_cur_5 } end
        local sub_14
        local r_t_16 = lookup_12[r0_11.ticket_id]
        if r_t_16 then
          sub_14 = r_t_16.name
        end
        rn_4 = rn_4 + 1
        res_3[rn_4] = { r0_11.id, r0_11.origin, r0_11.engine, r0_11.db_id, r0_11.first_period, (sub_14 or '') }
        last_cur_5 = r0_11.id
      end
    end
    if zn < batch_8 then return { res_3, NULL } end
    lo = '(' .. last_m
    if scanned_6 >= budget_7 then
      return { res_3, ssub(last_m, 9, 16) }
    end
    batch_8 = lim * 2
    if batch_8 < 64 then batch_8 = 64 elseif batch_8 > 512 then batch_8 = 512 end
  end
  return { res_3, NULL }
end)

reg_ro('bill_loss_get', function(keys, args)
  if not ((args[3] ~= nil and (int_cmp(args[3], ZERO8) > 0))) then return {} end
  local r_o_1 = row_get(T_org, args[2])
  if r_o_1 then
    local ex_2 = false
    local r_bill_channel_3 = row_get(T_bill_channel, args[3])
    if r_bill_channel_3 then
      if (r_bill_channel_3.enabled == '\001') then
        ex_2 = true
      end
    end
    if ex_2 then
      local ex_4 = false
      local key_5 = args[3]
      local key_6 = args[4]
      local r_bill_channel_currency_7 = uidx_get(T_bill_channel_currency, 'u:bill_channel_currency_pair', ((key_5 ~= nil and key_6 ~= nil) and (key_5 .. key_6) or nil))
      if r_bill_channel_currency_7 then
        if (r_bill_channel_currency_7.enabled == '\001') then
          ex_4 = true
        end
      end
      if ex_4 then
        local ex_8 = false
        local r_fx_currency_9 = uidx_get(T_fx_currency, 'u:fx_currency_code', args[4])
        if r_fx_currency_9 then
          if (r_fx_currency_9.enabled == '\001') then
            ex_8 = true
          end
        end
        if ex_8 then
          local ex_10 = false
          local key_11 = args[2]
          local key_12 = args[1]
          local r_org_member_13 = uidx_get(T_org_member, 'u:org_member_key', ((key_11 ~= nil and key_12 ~= nil) and (key_11 .. key_12) or nil), true)
          if r_org_member_13 then
            if (r_org_member_13.role == '\002') then
              ex_10 = true
            end
          end
          if ((r_o_1.owner_uid == args[1]) or ex_10) then
            local sub_14
            local key_16 = args[2]
            local key_17 = args[3]
            local key_18 = args[4]
            local u_l_19 = uidx_pk('u:bill_loss_pair', ((key_16 ~= nil and key_17 ~= nil and key_18 ~= nil) and (key_16 .. key_17 .. key_18) or nil))
            if u_l_19 then
              sub_14 = ssub(u_l_19, 9, 12)
            end
            return { { (sub_14 or '\000\000\000\000') } }
          end
        end
      end
    end
  end
  return {}
end)

reg_ro('bill_loss_li', function(keys, args)
  local res_1, rn_2 = {}, 0
  local r_o_3 = row_get(T_org, args[2])
  if r_o_3 then
    local ex_4 = false
    local key_5 = args[2]
    local key_6 = args[1]
    local r_org_member_7 = uidx_get(T_org_member, 'u:org_member_key', ((key_5 ~= nil and key_6 ~= nil) and (key_5 .. key_6) or nil), true)
    if r_org_member_7 then
      if (r_org_member_7.role == '\002') then
        ex_4 = true
      end
    end
    if ((r_o_3.owner_uid == args[1]) or ex_4) then
      local r_ch_8 = row_get(T_bill_channel, args[3])
      if r_ch_8 then
        if (r_ch_8.enabled == '\001') then
          local pfx_9 = r_ch_8.id .. '\001'
          if pfx_9 ~= nil then
            local cur_10 = nil
            repeat
              local z_11 = zscan('i:bill_channel_currency_channel', pfx_9, cur_10, nil, CHUNK)
              for i = 1, #z_11 do
                local zm_12 = z_11[i]
                local r_p_13 = row_get(T_bill_channel_currency, ssub(zm_12, 10, 17))
                if r_p_13 then
                  local r_c_14 = uidx_get(T_fx_currency, 'u:fx_currency_code', r_p_13.paid_code)
                  if r_c_14 then
                    if (r_c_14.enabled == '\001') then
                      local sub_15
                      local key_17 = args[2]
                      local key_18 = args[3]
                      local u_l_19 = uidx_pk('u:bill_loss_pair', ((key_17 ~= nil and key_18 ~= nil) and (key_17 .. key_18 .. r_c_14.code) or nil))
                      if u_l_19 then
                        sub_15 = ssub(u_l_19, 9, 12)
                      end
                      rn_2 = rn_2 + 1; res_1[rn_2] = { r_c_14.code, r_c_14.minor_digits, (sub_15 or '\000\000\000\000') }
                      if rn_2 > 1000 then error('result exceeds max_limit') end
                    end
                  end
                end
              end
              if #z_11 < CHUNK then break end
              cur_10 = '(' .. z_11[#z_11]
            until false
          end
        end
      end
    end
  end
  return res_1
end)

function T_audit_log.bill_loss_set_apply(keys, args)
  if not ((args[3] ~= nil and (int_cmp(args[3], ZERO8) > 0))) then return nil end
  if not ((args[5] ~= nil and (int_cmp(args[5], '\000\015B@') < 0))) then return nil end
  local ex_1 = false
  local r_org_2 = row_get(T_org, args[2])
  if r_org_2 then
    if (r_org_2.owner_uid == args[1]) then
      ex_1 = true
    end
  end
  if not (ex_1) then return nil end
  local ex_3 = false
  local r_bill_channel_4 = row_get(T_bill_channel, args[3])
  if r_bill_channel_4 then
    if (r_bill_channel_4.enabled == '\001') then
      ex_3 = true
    end
  end
  if not (ex_3) then return nil end
  local ex_5 = false
  local key_6 = args[3]
  local key_7 = args[4]
  local r_bill_channel_currency_8 = uidx_get(T_bill_channel_currency, 'u:bill_channel_currency_pair', ((key_6 ~= nil and key_7 ~= nil) and (key_6 .. key_7) or nil))
  if r_bill_channel_currency_8 then
    if (r_bill_channel_currency_8.enabled == '\001') then
      ex_5 = true
    end
  end
  if not (ex_5) then return nil end
  local ex_9 = false
  local r_fx_currency_10 = uidx_get(T_fx_currency, 'u:fx_currency_code', args[4])
  if r_fx_currency_10 then
    if (r_fx_currency_10.enabled == '\001') then
      ex_9 = true
    end
  end
  if not (ex_9) then return nil end
  local cte_allowed_org_id = args[2]
  local ins_11 = { org_id = required(cte_allowed_org_id), channel_id = required(args[3]), loss_ppm = required(args[5]), paid_code = required(args[4]) }
  local hit_id_11, cur_11 = row_hit_get(T_bill_loss, 'u:bill_loss_pair', T_bill_loss.uk_bill_loss_pair, ins_11, true)
  if hit_id_11 then
    local upd_12 = ins_11.loss_ppm
    cur_11.loss_ppm = upd_12
    row_save(T_bill_loss, cur_11)
    HSET('u:bill_loss_pair', T_bill_loss.uk_bill_loss_pair(cur_11), cur_11.id .. cur_11.loss_ppm)
    ins_11 = cur_11
  else
    row_ins(T_bill_loss, ins_11)
  end
  return ins_11.id
end

reg_rw('bill_loss_set', function(keys, args)
  if #args ~= 5 or #args[1] ~= 8 or #args[2] ~= 8 or #args[3] ~= 8 or #args[5] ~= 4 then error('invalid command arguments') end
  local event = T_audit_log.reserve('bill_loss_set')
  local result = T_audit_log.bill_loss_set_apply(keys, args)
  if type(result) == 'table' and result.err then return result end
  if not result then return result end
  event.uid, event.op_id, event.device_id = args[1], ZERO8, ZERO8
  event.org_id, event.project_id, event.site_id = args[2], ZERO8, ZERO8
  row_ins(T_audit_log, event)
  return result
end)

reg_ro('bill_meter_page', function(keys, args)
  local has_cur = sbyte(args[3], 1) == 1
  local lim = be4_dec(args[4])
  if lim == 0 then return { {}, NULL } end
  if lim > 1000 then error('LIMIT exceeds max_limit') end
  local key_1 = args[1]
  local key_2 = args[2]
  local pfx_3 = ((key_1 ~= nil and key_2 ~= nil) and (key_1 .. key_2) or nil)
  if pfx_3 == nil then return { {}, NULL } end
  local lo, hi = zbound(pfx_3, nil, nil)
  if lo == '+' or hi == '-' then return { {}, NULL } end
  if has_cur then
    local ck = pfx_3 .. args[5]
    local cb = '(' .. ck
    if lo == '-' then lo = cb else
      local lp, cp = ssub(lo, 2), ssub(cb, 2)
      if cp > lp or (cp == lp and ssub(cb, 1, 1) == '(') then lo = cb end
    end
  end
  local res_5, rn_6, last_cur_7 = {}, 0, NULL
  local scanned_8 = 0
  local budget_9 = lim * 8
  if budget_9 < 4000 then budget_9 = 4000 end
  local batch_10 = lim + 1
  while true do
    local z_11 = ZRANGE('i:bill_usage_org', lo, hi, 'BYLEX', 'LIMIT', 0, batch_10)
    local zn = #z_11
    if zn == 0 then break end
    scanned_8 = scanned_8 + zn
    local last_m = z_11[zn]
    for i = 1, #z_11 do
      z_11[i] = ssub(z_11[i], 13, 20)
    end
    local rows_12 = hmget_rows(T_bill_usage, z_11)
    for i = 1, #rows_12 do
      local r0_13 = rows_12[i]
      local ok_14 = true
      if ok_14 then
        if rn_6 == lim then return { res_5, last_cur_7 } end
        rn_6 = rn_6 + 1
        res_5[rn_6] = { r0_13.id, r0_13.project_id, r0_13.origin, r0_13.engine, r0_13.db_id, r0_13.label, r0_13.as_of_ms, r0_13.cpu_us, r0_13.live_byte, r0_13.byte_day, r0_13.share_cnt, r0_13.ref_set, r0_13.ref_id }
        last_cur_7 = r0_13.id
      end
    end
    if zn < batch_10 then return { res_5, NULL } end
    lo = '(' .. last_m
    if scanned_8 >= budget_9 then
      return { res_5, ssub(last_m, 13, 20) }
    end
    batch_10 = lim * 2
    if batch_10 < 64 then batch_10 = 64 elseif batch_10 > 512 then batch_10 = 512 end
  end
  return { res_5, NULL }
end)

reg_ro('bill_policy_get', function(keys, args)
  local res_2, rn_3 = {}, 0
  local key_4 = args[1]
  local key_5 = args[2]
  local r_p_7 = uidx_get(T_bill_policy, 'u:bill_policy_month', ((key_4 ~= nil and key_5 ~= nil) and (key_4 .. key_5) or nil))
  if r_p_7 then
    local raw_9 = HGET('t:fx_currency', r_p_7.currency_id)
    if raw_9 then
      local v_f_10 = ssub(raw_9, 3)
      rn_3 = rn_3 + 1; res_2[rn_3] = { r_p_7.id, v_f_10, r_p_7.free, r_p_7.free_cpu_us, r_p_7.free_byte, r_p_7.cpu_million_ms_minor, r_p_7.gb_month_minor, r_p_7.limited, r_p_7.cap_minor }
    end
  end
  return res_2
end)

function T_audit_log.bill_policy_limit_apply(keys, args)
  local cte_changed = 0
  local key_1 = args[2]
  local key_2 = args[3]
  local r_bill_policy_3 = uidx_get(T_bill_policy, 'u:bill_policy_month', ((key_1 ~= nil and key_2 ~= nil) and (key_1 .. key_2) or nil))
  if r_bill_policy_3 then
    if (r_bill_policy_3.free == '\000') and ((args[4] == '\001') or ((args[4] == '\000') and (args[5] == ZERO8))) then
      local ex_4 = false
      local r_org_5 = row_get(T_org, args[2])
      if r_org_5 then
        if (r_org_5.owner_uid == args[1]) then
          ex_4 = true
        end
      end
      if ex_4 then
        local key_6 = args[2]
        local key_7 = args[3]
        if (not (uidx_exists('u:bill_statement_month', ((key_6 ~= nil and key_7 ~= nil) and (key_6 .. key_7) or nil)))) then
          local upd_8 = required(args[4])
          local upd_9 = required(args[5])
          r_bill_policy_3.limited = upd_8
          r_bill_policy_3.cap_minor = upd_9
          row_save(T_bill_policy, r_bill_policy_3)
          cte_changed = cte_changed + 1
        end
      end
    end
  end
  return (cte_changed > 0)
end

reg_rw('bill_policy_limit', function(keys, args)
  if #args ~= 5 or #args[1] ~= 8 or #args[2] ~= 8 or #args[3] ~= 4 or #args[4] ~= 1 or #args[5] ~= 8 then error('invalid command arguments') end
  local event = T_audit_log.reserve('bill_policy_limit')
  local result = T_audit_log.bill_policy_limit_apply(keys, args)
  if type(result) == 'table' and result.err then return result end
  if not result then return result end
  event.uid, event.op_id, event.device_id = args[1], ZERO8, ZERO8
  event.org_id, event.project_id, event.site_id = args[2], ZERO8, ZERO8
  row_ins(T_audit_log, event)
  return result
end)

function T_audit_log.bill_policy_open_apply(keys, args)
  if not (row_exists(T_org, args[1])) then return nil end
  local ex_1 = false
  local r_fx_currency_2 = uidx_get(T_fx_currency, 'u:fx_currency_code', args[3])
  if r_fx_currency_2 then
    if (r_fx_currency_2.enabled == '\001') then
      ex_1 = true
    end
  end
  if not (ex_1) then return nil end
  if not (((((args[4] == '\001') and (args[7] == ZERO8)) and (args[8] == ZERO8)) or (((args[4] == '\000') and (args[5] == '\000\000\000\000\000\000\000\000\000\000\000\000\000\000\000\000')) and (args[6] == ZERO8)))) then return nil end
  local cte_valid = {}
  cte_valid.org_id = args[1]
  local sub_3
  local u_c_5 = uidx_pk('u:fx_currency_code', args[3])
  if u_c_5 then
    sub_3 = u_c_5
  end
  cte_valid.currency_id = sub_3
  local ins_6 = { org_id = required(cte_valid.org_id), cpu_million_ms_minor = required(args[7]), gb_month_minor = required(args[8]), auto_max_minor = ZERO8, period = required(args[2]), free = required(args[4]), free_cpu_us = required(args[5]), free_byte = required(args[6]), limited = '\000', cap_minor = ZERO8, as_of_ms = ZERO8, binding_id = ZERO8, last_id = ZERO8, estimated_minor = '\000\000\000\000\000\000\000\000\000\000\000\000\000\000\000\000', currency_id = required(cte_valid.currency_id) }
  local hit_id_6, cur_6 = row_hit_get(T_bill_policy, 'u:bill_policy_month', T_bill_policy.uk_bill_policy_month, ins_6)
  local ins_ok_6 = true
  if hit_id_6 then
    if ((((((cur_6.free == ins_6.free) and (cur_6.currency_id == ins_6.currency_id)) and (cur_6.free_cpu_us == ins_6.free_cpu_us)) and (cur_6.free_byte == ins_6.free_byte)) and (cur_6.cpu_million_ms_minor == ins_6.cpu_million_ms_minor)) and (cur_6.gb_month_minor == ins_6.gb_month_minor)) then
      local upd_7 = ins_6.free
      cur_6.free = upd_7
      row_save(T_bill_policy, cur_6)
      ins_6 = cur_6
    else
      ins_ok_6 = false
    end
  else
    row_ins(T_bill_policy, ins_6)
  end
  if not ins_ok_6 then return nil end
  return ins_6.id
end

reg_rw('bill_policy_open', function(keys, args)
  if #args ~= 8 or #args[1] ~= 8 or #args[2] ~= 4 or #args[4] ~= 1 or #args[5] ~= 16 or #args[6] ~= 8 or #args[7] ~= 8 or #args[8] ~= 8 then error('invalid command arguments') end
  local event = T_audit_log.reserve('bill_policy_open')
  local result = T_audit_log.bill_policy_open_apply(keys, args)
  if type(result) == 'table' and result.err then return result end
  if not result then return result end
  event.uid, event.op_id, event.device_id = ZERO8, ZERO8, ZERO8
  event.org_id, event.project_id, event.site_id = args[1], ZERO8, ZERO8
  row_ins(T_audit_log, event)
  return result
end)

function T_audit_log.bill_price_add_apply(keys, args)
  if not ((args[4] ~= nil and (args[4] ~= ''))) then return nil end
  local ex_1 = false
  local r_bill_policy_2 = row_get(T_bill_policy, args[3])
  if r_bill_policy_2 then
    if (r_bill_policy_2.org_id == args[1]) and (r_bill_policy_2.period == args[2]) and (r_bill_policy_2.free == '\000') then
      ex_1 = true
    end
  end
  if not (ex_1) then return nil end
  local key_3 = args[2]
  local key_4 = args[1]
  if not ((not ((zscan('i:bill_usage_org', ((key_3 ~= nil and key_4 ~= nil) and (key_3 .. key_4) or nil), nil, nil, 1)[1] ~= nil)))) then return nil end
  local key_5 = args[1]
  local key_6 = args[2]
  if not ((not (uidx_exists('u:bill_statement_month', ((key_5 ~= nil and key_6 ~= nil) and (key_5 .. key_6) or nil))))) then return nil end
  local cte_valid_policy_id = args[3]
  local ins_7 = { policy_id = required(cte_valid_policy_id), category = '\001', product = required(args[4]), cpu_million_ms_minor = required(args[5]), gb_month_minor = required(args[6]) }
  local hit_id_7, cur_7 = row_hit_get(T_bill_price, 'u:bill_price_product', T_bill_price.uk_bill_price_product, ins_7)
  local ins_ok_7 = true
  if hit_id_7 then
    if ((cur_7.cpu_million_ms_minor == ins_7.cpu_million_ms_minor) and (cur_7.gb_month_minor == ins_7.gb_month_minor)) then
      local upd_8 = ins_7.product
      local ou_0_11 = T_bill_price.uk_bill_price_product(cur_7)
      cur_7.product = upd_8
      local nu_0_12 = T_bill_price.uk_bill_price_product(cur_7)
      if ou_0_11 ~= nu_0_12 and nu_0_12 ~= nil and HEXISTS('u:bill_price_product', nu_0_12) == 1 then return redis.error_reply('ERR unique violation: bill_price_product') end
      row_save(T_bill_price, cur_7)
      if ou_0_11 ~= nu_0_12 then
        if ou_0_11 ~= nil then HDEL('u:bill_price_product', ou_0_11) end
        if nu_0_12 ~= nil then HSET('u:bill_price_product', nu_0_12, cur_7.id) end
      end
      ins_7 = cur_7
    else
      ins_ok_7 = false
    end
  else
    row_ins(T_bill_price, ins_7)
  end
  if not ins_ok_7 then return nil end
  return ins_7.id
end

reg_rw('bill_price_add', function(keys, args)
  if #args ~= 6 or #args[1] ~= 8 or #args[2] ~= 4 or #args[3] ~= 8 or #args[5] ~= 8 or #args[6] ~= 8 then error('invalid command arguments') end
  local event = T_audit_log.reserve('bill_price_add')
  local result = T_audit_log.bill_price_add_apply(keys, args)
  if type(result) == 'table' and result.err then return result end
  if not result then return result end
  event.uid, event.op_id, event.device_id = ZERO8, ZERO8, ZERO8
  event.org_id, event.project_id, event.site_id = args[1], ZERO8, ZERO8
  row_ins(T_audit_log, event)
  return result
end)

reg_ro('bill_price_get', function(keys, args)
  local key_2 = args[1]
  local key_3 = args[2]
  local key_4 = args[3]
  local r_p_6 = uidx_get(T_bill_price, 'u:bill_price_product', ((key_2 ~= nil and key_3 ~= nil and key_4 ~= nil) and (key_2 .. key_3 .. key_4) or nil))
  if r_p_6 then
    return { { r_p_6.cpu_million_ms_minor, r_p_6.gb_month_minor } }
  end
  return {}
end)

function T_audit_log.bill_receipt_add_apply(keys, args)
  if not ((args[9] ~= nil and (int_cmp(args[9], ZERO8) > 0))) then return nil end
  if not ((args[10] ~= nil and (int_cmp(args[10], '\000\015B@') < 0))) then return nil end
  if not ((args[11] ~= nil and args[8] ~= nil and (int_cmp(args[11], args[8]) < 0))) then return nil end
  if not (((args[10] ~= nil and (int_cmp(args[10], '\000\000\000\000') > 0)) or (args[11] == '\000\000\000\000\000\000\000\000\000\000\000\000\000\000\000\000'))) then return nil end
  if not ((args[2] ~= nil and (int_cmp(args[2], ZERO8) > 0))) then return nil end
  if not ((args[4] ~= nil and (int_cmp(args[4], '\000\000\000\000\000\000\000\000\000\000\000\000\000\000\000\000') > 0))) then return nil end
  if not ((args[6] ~= nil and (int_cmp(args[6], '\000\000\000\000\000\000\000\000\000\000\000\000\000\000\000\000') > 0))) then return nil end
  if not ((args[8] ~= nil and (int_cmp(args[8], '\000\000\000\000\000\000\000\000\000\000\000\000\000\000\000\000') > 0))) then return nil end
  if not ((args[12] ~= nil and (args[12] ~= ''))) then return nil end
  if not ((args[13] ~= nil and (args[13] ~= ''))) then return nil end
  if not (((args[3] ~= nil and args[5] ~= nil and (args[3] ~= args[5])) or (args[4] ~= nil and args[6] ~= nil and (args[4] == args[6])))) then return nil end
  if not (row_exists(T_org, args[1])) then return nil end
  if not (uidx_exists('u:fx_currency_code', args[3])) then return nil end
  if not (uidx_exists('u:fx_currency_code', args[5])) then return nil end
  local key_1 = args[9]
  local key_2 = args[7]
  if not (uidx_exists('u:bill_channel_currency_pair', ((key_1 ~= nil and key_2 ~= nil) and (key_1 .. key_2) or nil))) then return nil end
  local cte_verified_org_id = args[1]
  local ins_3 = { book_atom = required(args[4]), base_atom = required(args[6]), paid_minor = required(args[8]), loss_minor = required(args[11]), channel_id = required(args[9]), org_id = required(cte_verified_org_id), paid_ms = required(args[2]), loss_ppm = required(args[10]), book_code = required(args[3]), base_code = required(args[5]), paid_code = required(args[7]), quote_ref = required(args[12]), payment_ref = required(args[13]) }
  local hit_id_3, cur_3 = row_hit_get(T_bill_receipt, 'u:bill_receipt_payment', T_bill_receipt.uk_bill_receipt_payment, ins_3)
  local ins_ok_3 = true
  if hit_id_3 then
    if ((((((((((((cur_3.org_id == ins_3.org_id) and (cur_3.paid_ms == ins_3.paid_ms)) and (cur_3.book_code == ins_3.book_code)) and (cur_3.book_atom == ins_3.book_atom)) and (cur_3.base_code == ins_3.base_code)) and (cur_3.base_atom == ins_3.base_atom)) and (cur_3.paid_code == ins_3.paid_code)) and (cur_3.paid_minor == ins_3.paid_minor)) and (cur_3.channel_id == ins_3.channel_id)) and (cur_3.loss_ppm == ins_3.loss_ppm)) and (cur_3.loss_minor == ins_3.loss_minor)) and (cur_3.quote_ref == ins_3.quote_ref)) then
      local upd_4 = ins_3.paid_ms
      cur_3.paid_ms = upd_4
      row_save(T_bill_receipt, cur_3)
      ins_3 = cur_3
    else
      ins_ok_3 = false
    end
  else
    row_ins(T_bill_receipt, ins_3)
  end
  if not ins_ok_3 then return nil end
  return ins_3.id
end

reg_rw('bill_receipt_add', function(keys, args)
  if #args ~= 13 or #args[1] ~= 8 or #args[2] ~= 8 or #args[4] ~= 16 or #args[6] ~= 16 or #args[8] ~= 16 or #args[9] ~= 8 or #args[10] ~= 4 or #args[11] ~= 16 then error('invalid command arguments') end
  local event = T_audit_log.reserve('bill_receipt_add')
  local result = T_audit_log.bill_receipt_add_apply(keys, args)
  if type(result) == 'table' and result.err then return result end
  if not result then return result end
  event.uid, event.op_id, event.device_id = ZERO8, ZERO8, ZERO8
  event.org_id, event.project_id, event.site_id = args[1], ZERO8, ZERO8
  row_ins(T_audit_log, event)
  return result
end)

reg_ro('bill_receipt_li', function(keys, args)
  local res_1, rn_2 = {}, 0
  local r_o_3 = row_get(T_org, args[2])
  if r_o_3 then
    local ex_4 = false
    local key_5 = args[2]
    local key_6 = args[1]
    local r_org_member_7 = uidx_get(T_org_member, 'u:org_member_key', ((key_5 ~= nil and key_6 ~= nil) and (key_5 .. key_6) or nil), true)
    if r_org_member_7 then
      if (r_org_member_7.role == '\002') then
        ex_4 = true
      end
    end
    if ((r_o_3.owner_uid == args[1]) or ex_4) then
      local pfx_8 = r_o_3.id
      local key_9 = args[3]
      if pfx_8 ~= nil and key_9 ~= nil then
        local cur_10 = '(' .. pfx_8 .. inv8(key_9)
        repeat
          local z_11 = zscan('i:bill_receipt_org', pfx_8, cur_10, nil, CHUNK)
          for i = 1, #z_11 do
            local zm_12 = z_11[i]
            local r_r_13 = row_get(T_bill_receipt, inv8_at(zm_12, 9, 16))
            if r_r_13 then
              rn_2 = rn_2 + 1; res_1[rn_2] = { r_r_13.id, r_r_13.paid_ms, r_r_13.book_code, r_r_13.book_atom, r_r_13.base_code, r_r_13.base_atom, r_r_13.paid_code, r_r_13.paid_minor, r_r_13.quote_ref, r_r_13.channel_id, r_r_13.loss_ppm, r_r_13.loss_minor }
              if rn_2 >= 50 then return res_1 end
            end
          end
          if #z_11 < CHUNK then break end
          cur_10 = '(' .. z_11[#z_11]
        until false
      end
    end
  end
  return res_1
end)

function T_audit_log.bill_record_apply(keys, args)
  local ex_1 = false
  local r_d_2 = row_get(T_org_project_db, args[13])
  if r_d_2 then
    if (r_d_2.org_id == args[6]) and (args[1] ~= nil and (int_cmp(r_d_2.first_period, args[1]) <= 0)) and (r_d_2.origin == args[3]) and (r_d_2.engine == args[4]) and (r_d_2.db_id == args[5]) and (r_d_2.project_id == args[2]) then
      ex_1 = true
    end
  end
  if not (ex_1) then return nil end
  local ex_3 = false
  local r_org_project_4 = row_get(T_org_project, args[2])
  if r_org_project_4 then
    if (r_org_project_4.org_id == args[6]) then
      ex_3 = true
    end
  end
  if not (ex_3) then return nil end
  local key_5 = args[6]
  local key_6 = args[1]
  if not ((not (uidx_exists('u:bill_statement_month', ((key_5 ~= nil and key_6 ~= nil) and (key_5 .. key_6) or nil))))) then return nil end
  local cte_valid = {}
  cte_valid.project_id = args[2]
  local sub_7
  local pfx_9 = args[13]
  local key_10 = args[1]
  local z_11 = (key_10 ~= nil and pfx_9 and zscan('i:bill_project_ref_month', pfx_9, nil, lex_le(pfx_9 .. key_10), 1, true) or {})
  for i = 1, #z_11 do
    local zm_12 = z_11[i]
    local r_r_13 = row_get(T_bill_project_ref, ssub(zm_12, -8, -1))
    if r_r_13 then
      sub_7 = r_r_13.ref_set
    end
  end
  local coal_14 = sub_7
  if coal_14 == nil then
    local sub_15
    local pk_19 = args[13]
    local raw_18 = (pk_19 ~= nil) and HGET('t:org_project_db', pk_19) or nil
    if raw_18 then
      local v_d_20 = ssub(raw_18, 37, 37)
      sub_15 = v_d_20
    end
    coal_14 = sub_15
  end
  cte_valid.ref_set = coal_14
  local sub_21
  local pfx_23 = args[13]
  local key_24 = args[1]
  local z_25 = (key_24 ~= nil and pfx_23 and zscan('i:bill_project_ref_month', pfx_23, nil, lex_le(pfx_23 .. key_24), 1, true) or {})
  for i = 1, #z_25 do
    local zm_26 = z_25[i]
    local r_r_27 = row_get(T_bill_project_ref, ssub(zm_26, -8, -1))
    if r_r_27 then
      sub_21 = r_r_27.ref_id
    end
  end
  local coal_28 = sub_21
  if coal_28 == nil then
    local sub_29
    local pk_33 = args[13]
    local raw_32 = (pk_33 ~= nil) and HGET('t:org_project_db', pk_33) or nil
    if raw_32 then
      local v_d_34 = ssub(raw_32, 38, 45)
      sub_29 = v_d_34
    end
    coal_28 = sub_29
  end
  cte_valid.ref_id = coal_28
  local ins_35 = { cpu_us = required(args[9]), byte_day = required(args[11]), share_cnt = required(args[12]), project_id = required(cte_valid.project_id), ref_set = required(cte_valid.ref_set), ref_id = required(cte_valid.ref_id), origin = required(args[3]), db_id = required(args[5]), as_of_ms = required(args[8]), live_byte = required(args[10]), period = required(args[1]), engine = required(args[4]), org_id = required(args[6]), label = required(args[7]) }
  local hit_id_35, cur_35 = row_hit_get(T_bill_usage, 'u:bill_usage_resource', T_bill_usage.uk_bill_usage_resource, ins_35)
  local ins_ok_35 = true
  if hit_id_35 then
    if ((((((cur_35.project_id == ins_35.project_id) and (cur_35.org_id == ins_35.org_id)) and ((cur_35.share_cnt == ZERO8) or (int_cmp(ins_35.share_cnt, ZERO8) > 0))) and (int_cmp(cur_35.as_of_ms, ins_35.as_of_ms) < 0)) and (int_cmp(cur_35.cpu_us, ins_35.cpu_us) <= 0)) and (int_cmp(cur_35.byte_day, ins_35.byte_day) <= 0)) then
      local upd_36 = ins_35.label
      local upd_37 = ins_35.as_of_ms
      local upd_38 = ins_35.cpu_us
      local upd_39 = ins_35.live_byte
      local upd_40 = ins_35.byte_day
      local upd_41 = ins_35.share_cnt
      cur_35.label = upd_36
      cur_35.as_of_ms = upd_37
      cur_35.cpu_us = upd_38
      cur_35.live_byte = upd_39
      cur_35.byte_day = upd_40
      cur_35.share_cnt = upd_41
      row_save(T_bill_usage, cur_35)
      ins_35 = cur_35
    else
      ins_ok_35 = false
    end
  else
    row_ins(T_bill_usage, ins_35)
  end
  if not ins_ok_35 then return nil end
  return ins_35.id
end

reg_rw('bill_record', function(keys, args)
  if #args ~= 13 or #args[1] ~= 4 or #args[2] ~= 8 or #args[3] ~= 8 or #args[5] ~= 8 or #args[6] ~= 8 or #args[8] ~= 8 or #args[9] ~= 16 or #args[10] ~= 8 or #args[11] ~= 16 or #args[12] ~= 8 or #args[13] ~= 8 then error('invalid command arguments') end
  local event = T_audit_log.reserve('bill_record')
  local result = T_audit_log.bill_record_apply(keys, args)
  if type(result) == 'table' and result.err then return result end
  if not result then return result end
  event.uid, event.op_id, event.device_id = ZERO8, ZERO8, ZERO8
  event.org_id, event.project_id, event.site_id = args[6], args[2], ZERO8
  row_ins(T_audit_log, event)
  return result
end)

function T_audit_log.bill_schedule_apply(keys, args)
  if not ((args[5] ~= nil and (args[5] ~= ''))) then return nil end
  if not (((args[7] == '\001') or ((args[7] == '\000') and (args[8] == ZERO8)))) then return nil end
  local ex_1 = false
  local r_org_project_2 = row_get(T_org_project, args[3])
  if r_org_project_2 then
    if (r_org_project_2.org_id == args[2]) then
      ex_1 = true
    end
  end
  if not (ex_1) then return nil end
  local ex_3 = false
  local r_org_4 = row_get(T_org, args[2])
  if r_org_4 then
    if (r_org_4.owner_uid == args[1]) then
      ex_3 = true
    end
  end
  local ex_5 = false
  local key_6 = args[2]
  local key_7 = args[1]
  local r_m_8 = uidx_get(T_org_member, 'u:org_member_key', ((key_6 ~= nil and key_7 ~= nil) and (key_6 .. key_7) or nil), true)
  if r_m_8 then
    local ex_9 = false
    local key_10 = args[3]
    local r_org_project_member_11 = uidx_get(T_org_project_member, 'u:org_project_member_key', ((key_10 ~= nil) and (key_10 .. r_m_8.id) or nil), true)
    if r_org_project_member_11 then
      if (r_org_project_member_11.role == '\003') then
        ex_9 = true
      end
    end
    if ((r_m_8.role == '\003') or ex_9) then
      ex_5 = true
    end
  end
  if not ((ex_3 or ex_5)) then return nil end
  local ex_12 = false
  local r_d_13 = row_get(T_org_project_db, args[10])
  if r_d_13 then
    if (r_d_13.origin == args[4]) and (r_d_13.engine == args[5]) and (r_d_13.db_id == args[6]) and (r_d_13.project_id == args[3]) then
      ex_12 = true
    end
  end
  if not (ex_12) then return nil end
  local key_14 = args[9]
  local key_15 = args[4]
  local key_16 = args[5]
  local key_17 = args[6]
  if not ((not (uidx_exists('u:bill_usage_resource', ((key_14 ~= nil and key_15 ~= nil and key_16 ~= nil and key_17 ~= nil) and (key_14 .. key_15 .. lex_esc(key_16) .. key_17) or nil))))) then return nil end
  local key_18 = args[2]
  local key_19 = args[9]
  if not ((not (uidx_exists('u:bill_statement_month', ((key_18 ~= nil and key_19 ~= nil) and (key_18 .. key_19) or nil))))) then return nil end
  local cte_allowed_binding_id = args[10]
  local ins_20 = { binding_id = required(cte_allowed_binding_id), period = required(args[9]), ref_set = required(args[7]), ref_id = required(args[8]) }
  local hit_id_20, cur_20 = row_hit_get(T_bill_project_ref, 'u:bill_project_ref_month', T_bill_project_ref.uk_bill_project_ref_month, ins_20)
  if hit_id_20 then
    local upd_21 = ins_20.ref_set
    local upd_22 = ins_20.ref_id
    cur_20.ref_set = upd_21
    cur_20.ref_id = upd_22
    row_save(T_bill_project_ref, cur_20)
    ins_20 = cur_20
  else
    row_ins(T_bill_project_ref, ins_20)
  end
  return ins_20.id
end

reg_rw('bill_schedule', function(keys, args)
  if #args ~= 10 or #args[1] ~= 8 or #args[2] ~= 8 or #args[3] ~= 8 or #args[4] ~= 8 or #args[6] ~= 8 or #args[7] ~= 1 or #args[8] ~= 8 or #args[9] ~= 4 or #args[10] ~= 8 then error('invalid command arguments') end
  local event = T_audit_log.reserve('bill_schedule')
  local result = T_audit_log.bill_schedule_apply(keys, args)
  if type(result) == 'table' and result.err then return result end
  if not result then return result end
  event.uid, event.op_id, event.device_id = args[1], ZERO8, ZERO8
  event.org_id, event.project_id, event.site_id = args[2], args[3], ZERO8
  row_ins(T_audit_log, event)
  return result
end)

function T_audit_log.bill_share_add_apply(keys, args)
  local ex_1 = false
  local r_bill_usage_2 = row_get(T_bill_usage, args[3])
  if r_bill_usage_2 then
    if (r_bill_usage_2.org_id == args[1]) and (r_bill_usage_2.period == args[2]) and (r_bill_usage_2.as_of_ms == args[4]) and (args[5] ~= nil and (int_cmp(r_bill_usage_2.share_cnt, args[5]) > 0)) then
      ex_1 = true
    end
  end
  if not (ex_1) then return nil end
  local key_3 = args[1]
  local key_4 = args[2]
  if not ((not (uidx_exists('u:bill_statement_month', ((key_3 ~= nil and key_4 ~= nil) and (key_3 .. key_4) or nil))))) then return nil end
  local cte_valid_usage_id = args[3]
  local ins_5 = { usage_id = required(cte_valid_usage_id), as_of_ms = required(args[4]), pos = required(args[5]), user_id = required(args[6]), cpu_us = required(args[7]), live_byte = required(args[8]), byte_day = required(args[9]) }
  local hit_id_5, cur_5 = row_hit_get(T_bill_share, 'u:bill_share_pos', T_bill_share.uk_bill_share_pos, ins_5)
  local ins_ok_5 = true
  if hit_id_5 then
    if ((int_cmp(cur_5.as_of_ms, ins_5.as_of_ms) < 0) or (((((cur_5.as_of_ms == ins_5.as_of_ms) and (cur_5.user_id == ins_5.user_id)) and (cur_5.cpu_us == ins_5.cpu_us)) and (cur_5.live_byte == ins_5.live_byte)) and (cur_5.byte_day == ins_5.byte_day))) then
      local upd_6 = ins_5.as_of_ms
      local upd_7 = ins_5.user_id
      local upd_8 = ins_5.cpu_us
      local upd_9 = ins_5.live_byte
      local upd_10 = ins_5.byte_day
      local oz_1_13 = cur_5.usage_id .. cur_5.as_of_ms .. cur_5.pos .. cur_5.id
      cur_5.as_of_ms = upd_6
      cur_5.user_id = upd_7
      cur_5.cpu_us = upd_8
      cur_5.live_byte = upd_9
      cur_5.byte_day = upd_10
      local nz_1_14 = cur_5.usage_id .. cur_5.as_of_ms .. cur_5.pos .. cur_5.id
      row_save(T_bill_share, cur_5)
      if oz_1_13 ~= nz_1_14 then
        if oz_1_13 ~= nil then ZREM('i:bill_share_page', oz_1_13) end
        if nz_1_14 ~= nil then ZADD('i:bill_share_page', nz_1_14) end
      end
      ins_5 = cur_5
    else
      ins_ok_5 = false
    end
  else
    row_ins(T_bill_share, ins_5)
  end
  if not ins_ok_5 then return nil end
  return ins_5.id
end

reg_rw('bill_share_add', function(keys, args)
  if #args ~= 9 or #args[1] ~= 8 or #args[2] ~= 4 or #args[3] ~= 8 or #args[4] ~= 8 or #args[5] ~= 8 or #args[6] ~= 8 or #args[7] ~= 16 or #args[8] ~= 8 or #args[9] ~= 16 then error('invalid command arguments') end
  local event = T_audit_log.reserve('bill_share_add')
  local result = T_audit_log.bill_share_add_apply(keys, args)
  if type(result) == 'table' and result.err then return result end
  if not result then return result end
  event.uid, event.op_id, event.device_id = ZERO8, ZERO8, ZERO8
  event.org_id, event.project_id, event.site_id = args[1], ZERO8, ZERO8
  row_ins(T_audit_log, event)
  return result
end)

reg_ro('bill_share_page', function(keys, args)
  local has_cur = sbyte(args[3], 1) == 1
  local lim = be4_dec(args[4])
  if lim == 0 then return { {}, NULL } end
  if lim > 1000 then error('LIMIT exceeds max_limit') end
  local key_1 = args[1]
  local key_2 = args[2]
  local pfx_3 = ((key_1 ~= nil and key_2 ~= nil) and (key_1 .. key_2) or nil)
  if pfx_3 == nil then return { {}, NULL } end
  local lo, hi = zbound(pfx_3, nil, nil)
  if lo == '+' or hi == '-' then return { {}, NULL } end
  if has_cur then
    local ck = pfx_3 .. args[5]
    local nxt = lex_next(ck)
    if not nxt then return { {}, NULL } end
    local cb = '[' .. nxt
    if lo == '-' then lo = cb else
      local lp, cp = ssub(lo, 2), ssub(cb, 2)
      if cp > lp or (cp == lp and ssub(cb, 1, 1) == '(') then lo = cb end
    end
  end
  local res_5, rn_6, last_cur_7 = {}, 0, NULL
  local scanned_8 = 0
  local budget_9 = lim * 8
  if budget_9 < 4000 then budget_9 = 4000 end
  local batch_10 = lim + 1
  while true do
    local z_11 = ZRANGE('i:bill_share_page', lo, hi, 'BYLEX', 'LIMIT', 0, batch_10)
    local zn = #z_11
    if zn == 0 then break end
    scanned_8 = scanned_8 + zn
    local last_m = z_11[zn]
    for i = 1, #z_11 do
      z_11[i] = ssub(z_11[i], -8, -1)
    end
    local rows_12 = hmget_rows(T_bill_share, z_11)
    for i = 1, #rows_12 do
      local r0_13 = rows_12[i]
      local ok_14 = true
      if ok_14 then
        if rn_6 == lim then return { res_5, last_cur_7 } end
        rn_6 = rn_6 + 1
        res_5[rn_6] = { r0_13.pos, r0_13.user_id, r0_13.cpu_us, r0_13.live_byte, r0_13.byte_day }
        last_cur_7 = r0_13.pos
      end
    end
    if zn < batch_10 then return { res_5, NULL } end
    lo = '(' .. last_m
    if scanned_8 >= budget_9 then
      return { res_5, ssub(last_m, 17, 24) }
    end
    batch_10 = lim * 2
    if batch_10 < 64 then batch_10 = 64 elseif batch_10 > 512 then batch_10 = 512 end
  end
  return { res_5, NULL }
end)

reg_ro('bill_spend', function(keys, args)
  local has_cur = sbyte(args[3], 1) == 1
  local lim = be4_dec(args[4])
  if lim == 0 then return { {}, NULL } end
  if lim > 1000 then error('LIMIT exceeds max_limit') end
  local pfx_1 = args[1]
  if pfx_1 == nil then return { {}, NULL } end
  local lo, hi = zbound(pfx_1, nil, nil)
  if lo == '+' or hi == '-' then return { {}, NULL } end
  if has_cur then
    local ck = pfx_1 .. args[5]
    local nxt = lex_next(ck)
    if not nxt then return { {}, NULL } end
    local cb = '[' .. nxt
    if lo == '-' then lo = cb else
      local lp, cp = ssub(lo, 2), ssub(cb, 2)
      if cp > lp or (cp == lp and ssub(cb, 1, 1) == '(') then lo = cb end
    end
  end
  local res_3, rn_4, last_cur_5 = {}, 0, NULL
  local scanned_6 = 0
  local budget_7 = lim * 8
  if budget_7 < 4000 then budget_7 = 4000 end
  local batch_8 = lim + 1
  while true do
    local z_9 = ZRANGE('i:org_member_uid', lo, hi, 'BYLEX', 'LIMIT', 0, batch_8)
    local zn = #z_9
    if zn == 0 then break end
    scanned_6 = scanned_6 + zn
    local last_m = z_9[zn]
    for i = 1, #z_9 do
      local zm_2 = z_9[i]
      local ok_10 = true
      if ok_10 then
        if rn_4 == lim then return { res_3, last_cur_5 } end
        local sub_11
        local r_o_13 = row_get(T_org, ssub(zm_2, 9, 16))
        if r_o_13 then
          sub_11 = r_o_13.name
        end
        local sub_14
        local key_16 = args[2]
        local pk_p_18 = uidx_pk('u:bill_policy_month', ((key_16 ~= nil) and (ssub(zm_2, 9, 16) .. key_16) or nil))
        if pk_p_18 then
          local raw_19 = HGET('t:bill_policy', pk_p_18)
          if raw_19 then
            local v_p_20 = ssub(raw_19, 111, 118)
            local raw_22 = HGET('t:fx_currency', v_p_20)
            if raw_22 then
              local v_f_23 = ssub(raw_22, 3)
              sub_14 = v_f_23
            end
          end
        end
        local sub_24
        local key_26 = args[2]
        local pk_p_28 = uidx_pk('u:bill_policy_month', ((key_26 ~= nil) and (ssub(zm_2, 9, 16) .. key_26) or nil))
        if pk_p_28 then
          local raw_29 = HGET('t:bill_policy', pk_p_28)
          if raw_29 then
            local v_p_30 = ssub(raw_29, 111, 118)
            local raw_32 = HGET('t:fx_currency', v_p_30)
            if raw_32 then
              local v_f_33 = ssub(raw_32, 1, 1)
              sub_24 = v_f_33
            end
          end
        end
        local sub_34
        local key_36 = args[2]
        local pk_s_38 = uidx_pk('u:bill_statement_month', ((key_36 ~= nil) and (ssub(zm_2, 9, 16) .. key_36) or nil))
        if pk_s_38 then
          local raw_39 = HGET('t:bill_statement', pk_s_38)
          if raw_39 then
            local v_s_40 = ssub(raw_39, 21, 28)
            sub_34 = v_s_40
          end
        end
        local sub_41
        local key_43 = args[2]
        local pk_s_45 = uidx_pk('u:bill_statement_month', ((key_43 ~= nil) and (ssub(zm_2, 9, 16) .. key_43) or nil))
        if pk_s_45 then
          local raw_46 = HGET('t:bill_statement', pk_s_45)
          if raw_46 then
            local v_s_47 = ssub(raw_46, 77, 92)
            sub_41 = v_s_47
          end
        end
        local sub_48
        local key_50 = args[2]
        local r_p_51 = uidx_get(T_bill_policy, 'u:bill_policy_month', ((key_50 ~= nil) and (ssub(zm_2, 9, 16) .. key_50) or nil))
        if r_p_51 then
          local ex_52 = false
          local stop_53 = false
          local pfx_54 = ssub(zm_2, 9, 16)
          if pfx_54 ~= nil then
            local cur_55 = '(' .. pfx_54 .. r_p_51.binding_id
            repeat
              local z_56 = zscan('i:org_project_db_payer', pfx_54, cur_55, nil, CHUNK)
              for i = 1, #z_56 do
                local zm_57 = z_56[i]
                local r_d_58 = row_get(T_org_project_db, ssub(zm_57, 9, 16))
                if r_d_58 then
                  if (args[2] ~= nil and (int_cmp(r_d_58.first_period, args[2]) <= 0)) then
                    ex_52 = true
                    stop_53 = true
                  end
                end
                if stop_53 then break end
              end
              if stop_53 or #z_56 < CHUNK then break end
              cur_55 = '(' .. z_56[#z_56]
            until false
          end
          if (not (ex_52)) then
            local key_59 = args[2]
            local pfx_60 = ((key_59 ~= nil) and (key_59 .. ssub(zm_2, 9, 16)) or nil)
            if (not (((pfx_60 and zscan('i:bill_usage_org', pfx_60, '(' .. pfx_60 .. r_p_51.last_id, nil, 1) or {})[1] ~= nil))) then
              sub_48 = r_p_51.as_of_ms
            end
          end
        end
        local sub_61
        local key_63 = args[2]
        local pk_p_65 = uidx_pk('u:bill_policy_month', ((key_63 ~= nil) and (ssub(zm_2, 9, 16) .. key_63) or nil))
        if pk_p_65 then
          local raw_66 = HGET('t:bill_policy', pk_p_65)
          if raw_66 then
            local v_p_67 = ssub(raw_66, 95, 110)
            sub_61 = v_p_67
          end
        end
        rn_4 = rn_4 + 1
        res_3[rn_4] = { ssub(zm_2, 9, 16), (sub_11 or ''), (sub_14 or ''), (sub_24 or '\000'), (sub_34 or ZERO8), (sub_41 or '\000\000\000\000\000\000\000\000\000\000\000\000\000\000\000\000'), (sub_48 or ZERO8), (sub_61 or '\000\000\000\000\000\000\000\000\000\000\000\000\000\000\000\000') }
        last_cur_5 = ssub(zm_2, 9, 16)
      end
    end
    if zn < batch_8 then return { res_3, NULL } end
    lo = '(' .. last_m
    if scanned_6 >= budget_7 then
      return { res_3, ssub(last_m, 9, 16) }
    end
    batch_8 = lim * 2
    if batch_8 < 64 then batch_8 = 64 elseif batch_8 > 512 then batch_8 = 512 end
  end
  return { res_3, NULL }
end)

reg_ro('bill_statement', function(keys, args)
  local key_1 = args[2]
  local key_2 = args[3]
  local r_s_3 = uidx_get(T_bill_statement, 'u:bill_statement_month', ((key_1 ~= nil and key_2 ~= nil) and (key_1 .. key_2) or nil))
  if r_s_3 then
    local ex_4 = false
    local r_org_5 = row_get(T_org, args[2])
    if r_org_5 then
      if (r_org_5.owner_uid == args[1]) then
        ex_4 = true
      end
    end
    local ex_6 = false
    local key_7 = args[2]
    local key_8 = args[1]
    local r_org_member_9 = uidx_get(T_org_member, 'u:org_member_key', ((key_7 ~= nil and key_8 ~= nil) and (key_7 .. key_8) or nil), true)
    if r_org_member_9 then
      if (int_cmp(r_org_member_9.role, '\002') >= 0) then
        ex_6 = true
      end
    end
    if (ex_4 or ex_6) then
      return { { r_s_3.id, r_s_3.policy_id, r_s_3.end_ms, r_s_3.cpu_us, r_s_3.live_byte, r_s_3.byte_day, r_s_3.amount_minor, r_s_3.source_ref } }
    end
  end
  return {}
end)

reg_ro('bill_tail', function(keys, args)
  local key_1 = args[2]
  local key_2 = args[1]
  local zm_3 = zscan('i:bill_usage_org', ((key_1 ~= nil and key_2 ~= nil) and (key_1 .. key_2) or nil), nil, nil, 1, true)[1]
  return (zm_3 and ssub(zm_3, 13, 20))
end)

function T_audit_log.bill_channel_add_apply(keys, args)
  if not ((args[2] ~= nil and (args[2] ~= ''))) then return nil end
  if not ((args[1] ~= nil and (args[1] ~= ''))) then return nil end
  local cte_valid_label = args[2]
  local ins_1 = row_intern_pk(T_bill_channel, 'u:bill_channel_ref', T_bill_channel.uk_bill_channel_ref, { enabled = '\000', merchant_ref = required(args[1]), label = required(cte_valid_label) })
  return ins_1
end

reg_rw('bill_channel_add', function(keys, args)
  if #args ~= 2 then error('invalid command arguments') end
  local event = T_audit_log.reserve('bill_channel_add')
  local result = T_audit_log.bill_channel_add_apply(keys, args)
  if type(result) == 'table' and result.err then return result end
  if not result then return result end
  event.uid, event.op_id, event.device_id = ZERO8, ZERO8, ZERO8
  event.org_id, event.project_id, event.site_id = ZERO8, ZERO8, ZERO8
  row_ins(T_audit_log, event)
  return result
end)

function T_audit_log.bill_channel_currency_set_apply(keys, args)
  local key_1 = args[1]
  local key_2 = args[2]
  if not (((args[3] == '\001') or ((args[3] == '\000') and uidx_exists('u:bill_channel_currency_pair', ((key_1 ~= nil and key_2 ~= nil) and (key_1 .. key_2) or nil))))) then return nil end
  if not (row_exists(T_bill_channel, args[1])) then return nil end
  if not (uidx_exists('u:fx_currency_code', args[2])) then return nil end
  local cte_valid_channel_id = args[1]
  local ins_3 = { channel_id = required(cte_valid_channel_id), enabled = required(args[3]), paid_code = required(args[2]) }
  local hit_id_3, cur_3 = row_hit_get(T_bill_channel_currency, 'u:bill_channel_currency_pair', T_bill_channel_currency.uk_bill_channel_currency_pair, ins_3)
  if hit_id_3 then
    local upd_4 = ins_3.enabled
    local oz_1_7 = cur_3.channel_id .. cur_3.enabled .. cur_3.id
    cur_3.enabled = upd_4
    local nz_1_8 = cur_3.channel_id .. cur_3.enabled .. cur_3.id
    row_save(T_bill_channel_currency, cur_3)
    if oz_1_7 ~= nz_1_8 then
      if oz_1_7 ~= nil then ZREM('i:bill_channel_currency_channel', oz_1_7) end
      if nz_1_8 ~= nil then ZADD('i:bill_channel_currency_channel', nz_1_8) end
    end
    ins_3 = cur_3
  else
    row_ins(T_bill_channel_currency, ins_3)
  end
  return ins_3.id
end

reg_rw('bill_channel_currency_set', function(keys, args)
  if #args ~= 3 or #args[1] ~= 8 or #args[3] ~= 1 then error('invalid command arguments') end
  local event = T_audit_log.reserve('bill_channel_currency_set')
  local result = T_audit_log.bill_channel_currency_set_apply(keys, args)
  if type(result) == 'table' and result.err then return result end
  if not result then return result end
  event.uid, event.op_id, event.device_id = ZERO8, ZERO8, ZERO8
  event.org_id, event.project_id, event.site_id = ZERO8, ZERO8, ZERO8
  row_ins(T_audit_log, event)
  return result
end)

reg_ro('bill_channel_get', function(keys, args)
  local r_c_2 = row_get(T_bill_channel, args[1])
  if r_c_2 then
    return { { r_c_2.label, r_c_2.enabled } }
  end
  return {}
end)

reg_ro('bill_channel_li', function(keys, args)
  local has_cur = sbyte(args[1], 1) == 1
  local lim = be4_dec(args[2])
  if lim == 0 then return { {}, NULL } end
  if lim > 1000 then error('LIMIT exceeds max_limit') end
  local lo, hi = '-', '+'
  if has_cur then lo = '(' .. args[3] end
  local res_2, rn_3, last_cur_4 = {}, 0, NULL
  local scanned_5 = 0
  local budget_6 = lim * 8
  if budget_6 < 4000 then budget_6 = 4000 end
  local batch_7 = lim + 1
  while true do
    local z_8 = ZRANGE('pk:bill_channel', lo, hi, 'BYLEX', 'LIMIT', 0, batch_7)
    local zn = #z_8
    if zn == 0 then break end
    scanned_5 = scanned_5 + zn
    local last_m = z_8[zn]
    local rows_9 = hmget_rows(T_bill_channel, z_8)
    for i = 1, #rows_9 do
      local r0_10 = rows_9[i]
      local ok_11 = true
      if ok_11 then
        if rn_3 == lim then return { res_2, last_cur_4 } end
        rn_3 = rn_3 + 1
        res_2[rn_3] = { r0_10.id, r0_10.label, r0_10.enabled }
        last_cur_4 = r0_10.id
      end
    end
    if zn < batch_7 then return { res_2, NULL } end
    lo = '(' .. last_m
    if scanned_5 >= budget_6 then
      return { res_2, last_m }
    end
    batch_7 = lim * 2
    if batch_7 < 64 then batch_7 = 64 elseif batch_7 > 512 then batch_7 = 512 end
  end
  return { res_2, NULL }
end)

function T_audit_log.bill_channel_set_apply(keys, args)
  local cte_changed = 0
  local r_bill_channel_1 = row_get(T_bill_channel, args[1])
  if r_bill_channel_1 then
    if (args[2] ~= nil and (args[2] ~= '')) and (args[3] ~= nil and (int_cmp(args[3], '\001') <= 0)) then
      local upd_2 = required(args[2])
      local upd_3 = required(args[3])
      r_bill_channel_1.label = upd_2
      r_bill_channel_1.enabled = upd_3
      row_save(T_bill_channel, r_bill_channel_1)
      cte_changed = cte_changed + 1
    end
  end
  return (cte_changed > 0)
end

reg_rw('bill_channel_set', function(keys, args)
  if #args ~= 3 or #args[1] ~= 8 or #args[3] ~= 1 then error('invalid command arguments') end
  local event = T_audit_log.reserve('bill_channel_set')
  local result = T_audit_log.bill_channel_set_apply(keys, args)
  if type(result) == 'table' and result.err then return result end
  if not result then return result end
  event.uid, event.op_id, event.device_id = ZERO8, ZERO8, ZERO8
  event.org_id, event.project_id, event.site_id = ZERO8, ZERO8, ZERO8
  row_ins(T_audit_log, event)
  return result
end)

function T_audit_log.bill_method_add_apply(keys, args)
  if not ((args[3] ~= nil and (args[3] ~= ''))) then return nil end
  if not ((args[4] ~= nil and (args[4] ~= ''))) then return nil end
  if not (row_exists(T_iam_uid, args[1])) then return nil end
  local ex_1 = false
  local r_bill_channel_2 = row_get(T_bill_channel, args[2])
  if r_bill_channel_2 then
    if (r_bill_channel_2.enabled == '\001') then
      ex_1 = true
    end
  end
  if not (ex_1) then return nil end
  local cte_valid_uid = args[1]
  local ins_3 = { uid = required(cte_valid_uid), channel_id = required(args[2]), active = '\001', vault_ref = required(args[3]), label = required(args[4]) }
  local hit_id_3, cur_3 = row_hit_get(T_bill_method, 'u:bill_method_ref', T_bill_method.uk_bill_method_ref, ins_3)
  local ins_ok_3 = true
  if hit_id_3 then
    if ((cur_3.uid == ins_3.uid) and (cur_3.active == '\001')) then
      local upd_4 = ins_3.uid
      local oz_1_7 = cur_3.uid .. cur_3.id
      cur_3.uid = upd_4
      local nz_1_8 = cur_3.uid .. cur_3.id
      row_save(T_bill_method, cur_3)
      if oz_1_7 ~= nz_1_8 then
        if oz_1_7 ~= nil then ZREM('i:bill_method_user', oz_1_7) end
        if nz_1_8 ~= nil then ZADD('i:bill_method_user', nz_1_8) end
      end
      ins_3 = cur_3
    else
      ins_ok_3 = false
    end
  else
    row_ins(T_bill_method, ins_3)
  end
  if not ins_ok_3 then return nil end
  return ins_3.id
end

reg_rw('bill_method_add', function(keys, args)
  if #args ~= 4 or #args[1] ~= 8 or #args[2] ~= 8 then error('invalid command arguments') end
  local event = T_audit_log.reserve('bill_method_add')
  local result = T_audit_log.bill_method_add_apply(keys, args)
  if type(result) == 'table' and result.err then return result end
  if not result then return result end
  event.uid, event.op_id, event.device_id = args[1], ZERO8, ZERO8
  event.org_id, event.project_id, event.site_id = ZERO8, ZERO8, ZERO8
  row_ins(T_audit_log, event)
  return result
end)

function T_audit_log.bill_method_approve_apply(keys, args)
  local cte_changed = 0
  local r_bill_link_1 = row_get(T_bill_link, args[3])
  if r_bill_link_1 then
    if (r_bill_link_1.org_id == args[2]) and (args[4] ~= nil and (int_cmp(args[4], '\000\000\000\000') > 0)) then
      local ex_2 = false
      local r_org_3 = row_get(T_org, args[2])
      if r_org_3 then
        if (r_org_3.owner_uid == args[1]) then
          ex_2 = true
        end
      end
      if ex_2 then
        local ex_4 = false
        local r_m_5 = row_get(T_org_member, r_bill_link_1.member_id)
        if r_m_5 then
          if (r_m_5.org_id == args[2]) and (r_m_5.uid == r_bill_link_1.uid) then
            ex_4 = true
          end
        end
        if ex_4 then
          local ex_6 = false
          local r_fx_currency_7 = uidx_get(T_fx_currency, 'u:fx_currency_code', r_bill_link_1.currency)
          if r_fx_currency_7 then
            if (r_fx_currency_7.enabled == '\001') then
              ex_6 = true
            end
          end
          if ex_6 then
            local ex_8 = false
            local r_pm_9 = row_get(T_bill_method, r_bill_link_1.method_id)
            if r_pm_9 then
              if (r_pm_9.uid == r_bill_link_1.uid) and (r_pm_9.active == '\001') then
                local ex_10 = false
                local r_bill_channel_11 = row_get(T_bill_channel, r_pm_9.channel_id)
                if r_bill_channel_11 then
                  if (r_bill_channel_11.enabled == '\001') then
                    ex_10 = true
                  end
                end
                if ex_10 then
                  local ex_12 = false
                  local r_bill_channel_currency_13 = uidx_get(T_bill_channel_currency, 'u:bill_channel_currency_pair', r_pm_9.channel_id .. r_bill_link_1.currency)
                  if r_bill_channel_currency_13 then
                    if (r_bill_channel_currency_13.enabled == '\001') then
                      ex_12 = true
                    end
                  end
                  if ex_12 then
                    ex_8 = true
                  end
                end
              end
            end
            if ex_8 then
              local upd_14 = required(args[1])
              local upd_15 = required(args[4])
              local oz_2_18 = r_bill_link_1.org_id .. r_bill_link_1.priority .. r_bill_link_1.id
              r_bill_link_1.owner_uid = upd_14
              r_bill_link_1.priority = upd_15
              local nz_2_19 = r_bill_link_1.org_id .. r_bill_link_1.priority .. r_bill_link_1.id
              row_save(T_bill_link, r_bill_link_1)
              if oz_2_18 ~= nz_2_19 then
                if oz_2_18 ~= nil then ZREM('i:bill_link_order', oz_2_18) end
                if nz_2_19 ~= nil then ZADD('i:bill_link_order', nz_2_19) end
              end
              cte_changed = cte_changed + 1
            end
          end
        end
      end
    end
  end
  return (cte_changed > 0)
end

reg_rw('bill_method_approve', function(keys, args)
  if #args ~= 4 or #args[1] ~= 8 or #args[2] ~= 8 or #args[3] ~= 8 or #args[4] ~= 4 then error('invalid command arguments') end
  local event = T_audit_log.reserve('bill_method_approve')
  local result = T_audit_log.bill_method_approve_apply(keys, args)
  if type(result) == 'table' and result.err then return result end
  if not result then return result end
  event.uid, event.op_id, event.device_id = args[1], ZERO8, ZERO8
  event.org_id, event.project_id, event.site_id = args[2], ZERO8, ZERO8
  row_ins(T_audit_log, event)
  return result
end)

reg_ro('bill_method_check', function(keys, args)
  if not ((args[4] ~= nil and (int_cmp(args[4], ZERO8) > 0))) then return {} end
  local res_1, rn_2 = {}, 0
  local r_l_3 = row_get(T_bill_link, args[2])
  if r_l_3 then
    if (r_l_3.org_id == args[1]) and (int_cmp(r_l_3.owner_uid, ZERO8) > 0) and (r_l_3.currency == args[3]) and (args[4] ~= nil and (int_cmp(r_l_3.cap_minor, args[4]) >= 0)) then
      local ex_4 = false
      local r_org_5 = row_get(T_org, args[1])
      if r_org_5 then
        if (r_org_5.owner_uid == r_l_3.owner_uid) then
          ex_4 = true
        end
      end
      if ex_4 then
        local ex_6 = false
        local r_org_member_7 = row_get(T_org_member, r_l_3.member_id)
        if r_org_member_7 then
          if (r_org_member_7.org_id == args[1]) and (r_org_member_7.uid == r_l_3.uid) then
            ex_6 = true
          end
        end
        if ex_6 then
          local ex_8 = false
          local r_fx_currency_9 = uidx_get(T_fx_currency, 'u:fx_currency_code', args[3])
          if r_fx_currency_9 then
            if (r_fx_currency_9.enabled == '\001') then
              ex_8 = true
            end
          end
          if ex_8 then
            local r_m_10 = row_get(T_bill_method, r_l_3.method_id)
            if r_m_10 then
              if (r_m_10.uid == r_l_3.uid) and (r_m_10.active == '\001') then
                local ex_11 = false
                local r_bill_channel_12 = row_get(T_bill_channel, r_m_10.channel_id)
                if r_bill_channel_12 then
                  if (r_bill_channel_12.enabled == '\001') then
                    ex_11 = true
                  end
                end
                if ex_11 then
                  local ex_13 = false
                  local key_14 = args[3]
                  local r_bill_channel_currency_15 = uidx_get(T_bill_channel_currency, 'u:bill_channel_currency_pair', ((key_14 ~= nil) and (r_m_10.channel_id .. key_14) or nil))
                  if r_bill_channel_currency_15 then
                    if (r_bill_channel_currency_15.enabled == '\001') then
                      ex_13 = true
                    end
                  end
                  if ex_13 then
                    rn_2 = rn_2 + 1; res_1[rn_2] = { r_m_10.id, r_m_10.channel_id, r_m_10.vault_ref }
                  end
                end
              end
            end
          end
        end
      end
    end
  end
  return res_1
end)

function T_audit_log.bill_method_detach_apply(keys, args)
  local cte_changed = 0
  local r_bill_method_1 = row_get(T_bill_method, args[2])
  if r_bill_method_1 then
    if (r_bill_method_1.uid == args[1]) and (r_bill_method_1.active == '\001') then
      if (not ((zscan('i:bill_link_method', args[2], nil, nil, 1)[1] ~= nil))) then
        local upd_2 = '\000'
        r_bill_method_1.active = upd_2
        row_save(T_bill_method, r_bill_method_1)
        cte_changed = cte_changed + 1
      end
    end
  end
  return (cte_changed > 0)
end

reg_rw('bill_method_detach', function(keys, args)
  if #args ~= 2 or #args[1] ~= 8 or #args[2] ~= 8 then error('invalid command arguments') end
  local event = T_audit_log.reserve('bill_method_detach')
  local result = T_audit_log.bill_method_detach_apply(keys, args)
  if type(result) == 'table' and result.err then return result end
  if not result then return result end
  event.uid, event.op_id, event.device_id = args[1], ZERO8, ZERO8
  event.org_id, event.project_id, event.site_id = ZERO8, ZERO8, ZERO8
  row_ins(T_audit_log, event)
  return result
end)

reg_ro('bill_method_li', function(keys, args)
  local has_cur = sbyte(args[2], 1) == 1
  local lim = be4_dec(args[3])
  if lim == 0 then return { {}, NULL } end
  if lim > 1000 then error('LIMIT exceeds max_limit') end
  local pfx_1 = args[1]
  if pfx_1 == nil then return { {}, NULL } end
  local lo, hi = zbound(pfx_1, nil, nil)
  if lo == '+' or hi == '-' then return { {}, NULL } end
  if has_cur then
    local ck = pfx_1 .. args[4]
    local cb = '(' .. ck
    if lo == '-' then lo = cb else
      local lp, cp = ssub(lo, 2), ssub(cb, 2)
      if cp > lp or (cp == lp and ssub(cb, 1, 1) == '(') then lo = cb end
    end
  end
  local res_3, rn_4, last_cur_5 = {}, 0, NULL
  local scanned_6 = 0
  local budget_7 = lim * 8
  if budget_7 < 4000 then budget_7 = 4000 end
  local batch_8 = lim + 1
  while true do
    local z_9 = ZRANGE('i:bill_method_user', lo, hi, 'BYLEX', 'LIMIT', 0, batch_8)
    local zn = #z_9
    if zn == 0 then break end
    scanned_6 = scanned_6 + zn
    local last_m = z_9[zn]
    for i = 1, #z_9 do
      z_9[i] = ssub(z_9[i], 9, 16)
    end
    local rows_10 = hmget_rows(T_bill_method, z_9)
    for i = 1, #rows_10 do
      local r0_11 = rows_10[i]
      local ok_12 = true
      if ok_12 then
        if rn_4 == lim then return { res_3, last_cur_5 } end
        rn_4 = rn_4 + 1
        res_3[rn_4] = { r0_11.id, r0_11.channel_id, r0_11.label, r0_11.active }
        last_cur_5 = r0_11.id
      end
    end
    if zn < batch_8 then return { res_3, NULL } end
    lo = '(' .. last_m
    if scanned_6 >= budget_7 then
      return { res_3, ssub(last_m, 9, 16) }
    end
    batch_8 = lim * 2
    if batch_8 < 64 then batch_8 = 64 elseif batch_8 > 512 then batch_8 = 512 end
  end
  return { res_3, NULL }
end)

reg_ro('bill_method_linked', function(keys, args)
  local has_cur = sbyte(args[3], 1) == 1
  local lim = be4_dec(args[4])
  if lim == 0 then return { {}, NULL } end
  if lim > 1000 then error('LIMIT exceeds max_limit') end
  local pfx_1 = args[2]
  if pfx_1 == nil then return { {}, NULL } end
  local lo, hi = zbound(pfx_1, nil, nil)
  if lo == '+' or hi == '-' then return { {}, NULL } end
  if has_cur then
    local ck = pfx_1 .. args[5]
    local cb = '(' .. ck
    if lo == '-' then lo = cb else
      local lp, cp = ssub(lo, 2), ssub(cb, 2)
      if cp > lp or (cp == lp and ssub(cb, 1, 1) == '(') then lo = cb end
    end
  end
  local res_3, rn_4, last_cur_5 = {}, 0, NULL
  local scanned_6 = 0
  local budget_7 = lim * 8
  if budget_7 < 4000 then budget_7 = 4000 end
  local batch_8 = lim + 1
  while true do
    local z_9 = ZRANGE('i:bill_link_method', lo, hi, 'BYLEX', 'LIMIT', 0, batch_8)
    local zn = #z_9
    if zn == 0 then break end
    scanned_6 = scanned_6 + zn
    local last_m = z_9[zn]
    for i = 1, #z_9 do
      z_9[i] = ssub(z_9[i], 9, 16)
    end
    local rows_10 = hmget_rows(T_bill_link, z_9)
    for i = 1, #rows_10 do
      local r0_11 = rows_10[i]
      local ok_12 = true
      if ok_12 and not ((r0_11.uid == args[1])) then ok_12 = false end
      if ok_12 then
        if rn_4 == lim then return { res_3, last_cur_5 } end
        rn_4 = rn_4 + 1
        res_3[rn_4] = { r0_11.id, r0_11.org_id, r0_11.owner_uid, r0_11.priority, r0_11.currency, r0_11.cap_minor }
        last_cur_5 = r0_11.id
      end
    end
    if zn < batch_8 then return { res_3, NULL } end
    lo = '(' .. last_m
    if scanned_6 >= budget_7 then
      return { res_3, ssub(last_m, 9, 16) }
    end
    batch_8 = lim * 2
    if batch_8 < 64 then batch_8 = 64 elseif batch_8 > 512 then batch_8 = 512 end
  end
  return { res_3, NULL }
end)

function T_audit_log.bill_method_offer_apply(keys, args)
  if not ((args[6] ~= nil and (int_cmp(args[6], ZERO8) > 0))) then return nil end
  local ex_1 = false
  local r_org_member_2 = row_get(T_org_member, args[4])
  if r_org_member_2 then
    if (r_org_member_2.uid == args[1]) and (r_org_member_2.org_id == args[2]) then
      ex_1 = true
    end
  end
  if not (ex_1) then return nil end
  local ex_3 = false
  local r_m_4 = row_get(T_bill_method, args[3])
  if r_m_4 then
    if (r_m_4.uid == args[1]) and (r_m_4.active == '\001') then
      local ex_5 = false
      local r_bill_channel_6 = row_get(T_bill_channel, r_m_4.channel_id)
      if r_bill_channel_6 then
        if (r_bill_channel_6.enabled == '\001') then
          ex_5 = true
        end
      end
      if ex_5 then
        local ex_7 = false
        local key_8 = args[5]
        local r_bill_channel_currency_9 = uidx_get(T_bill_channel_currency, 'u:bill_channel_currency_pair', ((key_8 ~= nil) and (r_m_4.channel_id .. key_8) or nil))
        if r_bill_channel_currency_9 then
          if (r_bill_channel_currency_9.enabled == '\001') then
            ex_7 = true
          end
        end
        if ex_7 then
          ex_3 = true
        end
      end
    end
  end
  if not (ex_3) then return nil end
  local ex_10 = false
  local r_fx_currency_11 = uidx_get(T_fx_currency, 'u:fx_currency_code', args[5])
  if r_fx_currency_11 then
    if (r_fx_currency_11.enabled == '\001') then
      ex_10 = true
    end
  end
  if not (ex_10) then return nil end
  local cte_valid_member_id = args[4]
  local ins_12 = { org_id = required(args[2]), method_id = required(args[3]), uid = required(args[1]), member_id = required(cte_valid_member_id), owner_uid = ZERO8, priority = '\000\000\000\000', currency = required(args[5]), cap_minor = required(args[6]) }
  local hit_id_12, cur_12 = row_hit_get(T_bill_link, 'u:bill_link_pair', T_bill_link.uk_bill_link_pair, ins_12)
  local ins_ok_12 = true
  if hit_id_12 then
    if ((((cur_12.uid == ins_12.uid) and (cur_12.member_id == ins_12.member_id)) and (cur_12.currency == ins_12.currency)) and (cur_12.cap_minor == ins_12.cap_minor)) then
      local upd_13 = ins_12.uid
      cur_12.uid = upd_13
      row_save(T_bill_link, cur_12)
      ins_12 = cur_12
    else
      ins_ok_12 = false
    end
  else
    row_ins(T_bill_link, ins_12)
  end
  if not ins_ok_12 then return nil end
  return ins_12.id
end

reg_rw('bill_method_offer', function(keys, args)
  if #args ~= 6 or #args[1] ~= 8 or #args[2] ~= 8 or #args[3] ~= 8 or #args[4] ~= 8 or #args[6] ~= 8 then error('invalid command arguments') end
  local event = T_audit_log.reserve('bill_method_offer')
  local result = T_audit_log.bill_method_offer_apply(keys, args)
  if type(result) == 'table' and result.err then return result end
  if not result then return result end
  event.uid, event.op_id, event.device_id = args[1], ZERO8, ZERO8
  event.org_id, event.project_id, event.site_id = args[2], ZERO8, ZERO8
  row_ins(T_audit_log, event)
  return result
end)

reg_ro('bill_method_queue', function(keys, args)
  local has_cur = sbyte(args[3], 1) == 1
  local lim = be4_dec(args[4])
  if lim == 0 then return { {}, NULL } end
  if lim > 1000 then error('LIMIT exceeds max_limit') end
  local ex_1 = false
  local r_org_2 = row_get(T_org, args[2])
  if r_org_2 then
    if (r_org_2.owner_uid == args[1]) then
      ex_1 = true
    end
  end
  if not (ex_1) then return { {}, NULL } end
  local pfx_3 = args[2]
  if pfx_3 == nil then return { {}, NULL } end
  local lo, hi = zbound(pfx_3, nil, nil)
  if lo == '+' or hi == '-' then return { {}, NULL } end
  if has_cur then
    local ck = pfx_3 .. args[5] .. args[6]
    local cb = '(' .. ck
    if lo == '-' then lo = cb else
      local lp, cp = ssub(lo, 2), ssub(cb, 2)
      if cp > lp or (cp == lp and ssub(cb, 1, 1) == '(') then lo = cb end
    end
  end
  local res_5, rn_6, last_cur_7 = {}, 0, NULL
  local scanned_8 = 0
  local budget_9 = lim * 8
  if budget_9 < 4000 then budget_9 = 4000 end
  local batch_10 = lim + 1
  while true do
    local z_11 = ZRANGE('i:bill_link_order', lo, hi, 'BYLEX', 'LIMIT', 0, batch_10)
    local zn = #z_11
    if zn == 0 then break end
    scanned_8 = scanned_8 + zn
    local last_m = z_11[zn]
    for i = 1, #z_11 do
      z_11[i] = ssub(z_11[i], 13, 20)
    end
    local rows_12 = hmget_rows(T_bill_link, z_11)
    local lookup_14 = hmget_map(T_bill_method, rows_12, 'method_id')
    for i = 1, #rows_12 do
      local r0_13 = rows_12[i]
      local ok_15 = true
      if ok_15 then
        if rn_6 == lim then return { res_5, last_cur_7 } end
        local sub_16
        local r_m_18 = lookup_14[r0_13.method_id]
        if r_m_18 then
          sub_16 = r_m_18.label
        end
        rn_6 = rn_6 + 1
        res_5[rn_6] = { r0_13.priority, r0_13.id, r0_13.uid, r0_13.method_id, r0_13.owner_uid, r0_13.currency, r0_13.cap_minor, (sub_16 or '') }
        last_cur_7 = { r0_13.priority, r0_13.id }
      end
    end
    if zn < batch_10 then return { res_5, NULL } end
    lo = '(' .. last_m
    if scanned_8 >= budget_9 then
      return { res_5, { ssub(last_m, 9, 12), ssub(last_m, 13, 20) } }
    end
    batch_10 = lim * 2
    if batch_10 < 64 then batch_10 = 64 elseif batch_10 > 512 then batch_10 = 512 end
  end
  return { res_5, NULL }
end)

function T_audit_log.bill_method_revoke_apply(keys, args)
  local keys_1, rows_1, nk_1 = {}, {}, 0
  local r_bill_link_2 = row_get(T_bill_link, args[3])
  if r_bill_link_2 then
    if (r_bill_link_2.org_id == args[2]) then
      local ex_3 = false
      local r_org_4 = row_get(T_org, args[2])
      if r_org_4 then
        if (r_org_4.owner_uid == args[1]) then
          ex_3 = true
        end
      end
      if ((r_bill_link_2.uid == args[1]) or ex_3) then
        nk_1 = nk_1 + 1; keys_1[nk_1] = r_bill_link_2.id; rows_1[nk_1] = r_bill_link_2
      end
    end
  end
  local cte_changed = zdel_batch(T_bill_link, keys_1, rows_1)
  return (cte_changed > 0)
end

reg_rw('bill_method_revoke', function(keys, args)
  if #args ~= 3 or #args[1] ~= 8 or #args[2] ~= 8 or #args[3] ~= 8 then error('invalid command arguments') end
  local event = T_audit_log.reserve('bill_method_revoke')
  local result = T_audit_log.bill_method_revoke_apply(keys, args)
  if type(result) == 'table' and result.err then return result end
  if not result then return result end
  event.uid, event.op_id, event.device_id = args[1], ZERO8, ZERO8
  event.org_id, event.project_id, event.site_id = args[2], ZERO8, ZERO8
  row_ins(T_audit_log, event)
  return result
end)

function T_audit_log.report_bind_apply(keys, args)
  if not ((args[2] ~= nil and (int_cmp(args[2], ZERO8) > 0))) then return nil end
  local cte_valid_org_id = args[2]
  local ins_1 = { slot = '\001', site_id = required(args[1]), org_id = required(cte_valid_org_id) }
  local hit_id_1, cur_1 = row_hit_get(T_report_owner, 'u:report_owner_slot', T_report_owner.uk_report_owner_slot, ins_1)
  local ins_ok_1 = true
  if hit_id_1 then
    if ((cur_1.site_id == ins_1.site_id) and (cur_1.org_id == ins_1.org_id)) then
      local upd_2 = ins_1.slot
      local ou_0_5 = T_report_owner.uk_report_owner_slot(cur_1)
      cur_1.slot = upd_2
      local nu_0_6 = T_report_owner.uk_report_owner_slot(cur_1)
      if ou_0_5 ~= nu_0_6 and nu_0_6 ~= nil and HEXISTS('u:report_owner_slot', nu_0_6) == 1 then return redis.error_reply('ERR unique violation: report_owner_slot') end
      row_save(T_report_owner, cur_1)
      if ou_0_5 ~= nu_0_6 then
        if ou_0_5 ~= nil then HDEL('u:report_owner_slot', ou_0_5) end
        if nu_0_6 ~= nil then HSET('u:report_owner_slot', nu_0_6, cur_1.id) end
      end
      ins_1 = cur_1
    else
      ins_ok_1 = false
    end
  else
    row_ins(T_report_owner, ins_1)
  end
  if not ins_ok_1 then return nil end
  return ins_1.id
end

reg_rw('report_bind', function(keys, args)
  if #args ~= 2 or #args[1] ~= 8 or #args[2] ~= 8 then error('invalid command arguments') end
  local event = T_audit_log.reserve('report_bind')
  local result = T_audit_log.report_bind_apply(keys, args)
  if type(result) == 'table' and result.err then return result end
  if not result then return result end
  event.uid, event.op_id, event.device_id = ZERO8, ZERO8, ZERO8
  event.org_id, event.project_id, event.site_id = args[2], ZERO8, args[1]
  row_ins(T_audit_log, event)
  return result
end)

reg_ro('report_get', function(keys, args)
  local r_m_3 = uidx_get(T_report_month, 'u:report_month_period', args[1])
  if r_m_3 then
    return { { r_m_3.statement_id, r_m_3.end_ms, r_m_3.cpu_us, r_m_3.live_byte, r_m_3.byte_day, r_m_3.amount_minor, r_m_3.currency } }
  end
  return {}
end)

reg_ro('report_owner', function(keys, args)
  local r_o_3 = uidx_get(T_report_owner, 'u:report_owner_slot', '\001')
  if r_o_3 then
    return { { r_o_3.site_id, r_o_3.org_id } }
  end
  return {}
end)

function T_audit_log.report_publish_apply(keys, args)
  local ex_1 = false
  local r_report_owner_2 = uidx_get(T_report_owner, 'u:report_owner_slot', '\001')
  if r_report_owner_2 then
    if (r_report_owner_2.site_id == args[1]) and (r_report_owner_2.org_id == args[2]) then
      ex_1 = true
    end
  end
  if not (ex_1) then return nil end
  local cte_valid_period = args[3]
  local ins_3 = { period = required(cte_valid_period), statement_id = required(args[4]), end_ms = required(args[5]), cpu_us = required(args[6]), live_byte = required(args[7]), byte_day = required(args[8]), amount_minor = required(args[9]), currency = required(args[10]) }
  local hit_id_3, cur_3 = row_hit_get(T_report_month, 'u:report_month_period', T_report_month.uk_report_month_period, ins_3)
  local ins_ok_3 = true
  if hit_id_3 then
    if (((((((cur_3.statement_id == ins_3.statement_id) and (cur_3.end_ms == ins_3.end_ms)) and (cur_3.cpu_us == ins_3.cpu_us)) and (cur_3.live_byte == ins_3.live_byte)) and (cur_3.byte_day == ins_3.byte_day)) and (cur_3.amount_minor == ins_3.amount_minor)) and (cur_3.currency == ins_3.currency)) then
      local upd_4 = ins_3.period
      local ou_0_7 = T_report_month.uk_report_month_period(cur_3)
      cur_3.period = upd_4
      local nu_0_8 = T_report_month.uk_report_month_period(cur_3)
      if ou_0_7 ~= nu_0_8 and nu_0_8 ~= nil and HEXISTS('u:report_month_period', nu_0_8) == 1 then return redis.error_reply('ERR unique violation: report_month_period') end
      row_save(T_report_month, cur_3)
      if ou_0_7 ~= nu_0_8 then
        if ou_0_7 ~= nil then HDEL('u:report_month_period', ou_0_7) end
        if nu_0_8 ~= nil then HSET('u:report_month_period', nu_0_8, cur_3.id) end
      end
      ins_3 = cur_3
    else
      ins_ok_3 = false
    end
  else
    row_ins(T_report_month, ins_3)
  end
  if not ins_ok_3 then return nil end
  return ins_3.id
end

reg_rw('report_publish', function(keys, args)
  if #args ~= 10 or #args[1] ~= 8 or #args[2] ~= 8 or #args[3] ~= 4 or #args[4] ~= 8 or #args[5] ~= 8 or #args[6] ~= 16 or #args[7] ~= 8 or #args[8] ~= 16 or #args[9] ~= 16 then error('invalid command arguments') end
  local event = T_audit_log.reserve('report_publish')
  local result = T_audit_log.report_publish_apply(keys, args)
  if type(result) == 'table' and result.err then return result end
  if not result then return result end
  event.uid, event.op_id, event.device_id = ZERO8, ZERO8, ZERO8
  event.org_id, event.project_id, event.site_id = args[2], ZERO8, args[1]
  row_ins(T_audit_log, event)
  return result
end)

