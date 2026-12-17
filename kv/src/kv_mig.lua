#!lua name=base0_mig
local ZERO1 = '\0'
local CHUNK = 1000
local sbyte = ('').byte
local schar = ('').char
local ssub = ('').sub
local sfind = ('').find
local srep = ('').rep
local floor
local spack, sunpack
local tconcat
local tunpack
local _rt = false
local function _rt_init()
  _rt = true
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
local function be4(n) return spack('>I4', floor(n)) end
local function be4_dec(s, off)
  local v = sunpack('>I4', s, off)
  return v
end
local function be8(n) return spack('>I8', floor(n)) end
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
local function now_be8() return be8(tonumber(redis.call('TIME')[1])) end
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
local function opt_tail_dec(raw, pos)
  if not opt_present(raw, pos) then return nil end
  return ssub(raw, pos + 1)
end
local function opt_enc(v)
  if v == nil then return ZERO1 end
  return '\1' .. var_enc(v)
end
local function opt_dec(raw, pos)
  if not opt_present(raw, pos) then return nil, pos + 1 end
  return var_dec(raw, pos + 1)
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

local function mig_split_list(csv)
  local li, n = {}, 0
  if not csv or csv == '' then return li end
  local pos, len = 1, #csv
  while pos <= len do
    local p = sfind(csv, ',', pos, true)
    local part = p and ssub(csv, pos, p - 1) or ssub(csv, pos)
    if part ~= '' then
      n = n + 1
      li[n] = part
    end
    if not p then break end
    pos = p + 1
  end
  return li
end

local function mig_split_set(csv)
  if not csv or csv == '' then return nil end
  local li = mig_split_list(csv)
  if #li == 0 then return nil end
  local set = {}
  for i = 1, #li do set[li[i]] = true end
  return set
end

local function mig_split_rec(rec, sep)
  local out, n, pos, len = {}, 0, 1, #rec
  while true do
    local p = sfind(rec, sep, pos, true)
    n = n + 1
    if not p then
      out[n] = ssub(rec, pos)
      break
    end
    out[n] = ssub(rec, pos, p - 1)
    pos = p + 1
  end
  return out
end

local function mig_hex2bin(h)
  if h == '-' then return nil end
  if h == '' then return '' end
  if h == '@now' then return now_be8() end
  local t, n = {}, 0
  for i = 1, #h, 2 do
    n = n + 1
    t[n] = schar(tonumber(ssub(h, i, i + 1), 16))
  end
  return tconcat(t)
end

reg_rw('b_mig_rewrite_step', function(keys, args)
  local src_key, dst_key, cursor, batch, old_fixed_len, old_spec, new_spec =
    args[1], args[2], args[3] or '0', tonumber(args[4]) or 256, tonumber(args[5]) or 0, args[6] or '', args[7] or ''
  local old_fixed, old_var = {}, {}
  for _, entry in ipairs(mig_split_rec(old_spec, ';')) do
    if entry ~= '' then
      local p = mig_split_rec(entry, '|')
      if p[2] == 'f' then
        old_fixed[#old_fixed + 1] = { name = p[1], off = tonumber(p[3]), len = tonumber(p[4]) }
      else
        old_var[#old_var + 1] = { name = p[1], kind = p[2], aux = tonumber(p[3]) or 0 }
      end
    end
  end
  local new_li = {}
  for _, entry in ipairs(mig_split_rec(new_spec, ';')) do
    if entry ~= '' then
      local p = mig_split_rec(entry, '|')
      local cast = nil
      if p[4] ~= '' then
        local cp = mig_split_rec(p[4], ':')
        cast = { tonumber(cp[1]), cp[2] == '1', cp[3] == '1' }
      end
      new_li[#new_li + 1] = {
        name = p[1],
        src = p[2],
        kind = p[3],
        cast = cast,
        def = mig_hex2bin(p[5]),
      }
    end
  end

  local res = redis.call('HSCAN', src_key, cursor, 'COUNT', batch)
  local flat = res[2]
  local kv_li, kn = {}, 0
  local n_new = #new_li
  local parts = {}

  for i = 1, #flat, 2 do
    local pk, raw = flat[i], flat[i + 1]
    local row = {}
    for j = 1, #old_fixed do
      local f = old_fixed[j]
      row[f.name] = ssub(raw, f.off, f.off + f.len - 1)
    end
    local pos = old_fixed_len + 1
    for j = 1, #old_var do
      local vc = old_var[j]
      local k = vc.kind
      if k == 'i' then
        row[vc.name], pos = inet_dec(raw, pos)
      elseif k == 'of' then
        row[vc.name], pos = opt_fix_dec(raw, pos, vc.aux)
      elseif k == 'ot' then
        row[vc.name] = opt_tail_dec(raw, pos)
      elseif k == 'ov' then
        row[vc.name], pos = opt_dec(raw, pos)
      elseif k == 'vt' then
        row[vc.name] = ssub(raw, pos)
      else
        row[vc.name], pos = var_dec(raw, pos)
      end
    end

    for j = 1, n_new do
      local nc = new_li[j]
      local k = nc.kind
      local v
      if nc.src ~= '' then
        v = row[nc.src]
        if v ~= nil and nc.cast then
          v = int_cast(v, nc.cast[1], nc.cast[2], nc.cast[3])
        end
        if v == nil and (k == 'f' or k == 'in' or k == 'vt' or k == 'vv') then v = nc.def end
      else
        v = nc.def
      end
      if k == 'f' then
        if v == nil then error('missing value for NOT NULL column ' .. nc.name) end
        parts[j] = v
      elseif k == 'in' then
        if v == nil or v == '' then error('missing value for NOT NULL column ' .. nc.name) end
        parts[j] = v
      elseif k == 'i' then
        parts[j] = inet_enc(v)
      elseif k == 'or' then
        parts[j] = opt_raw_enc(v)
      elseif k == 'ov' then
        parts[j] = opt_enc(v)
      elseif k == 'vt' then
        if v == nil then error('missing value for NOT NULL column ' .. nc.name) end
        parts[j] = v
      else
        if v == nil then error('missing value for NOT NULL column ' .. nc.name) end
        parts[j] = var_enc(v)
      end
    end

    kn = kn + 1
    kv_li[kn] = pk
    kn = kn + 1
    kv_li[kn] = n_new == 0 and '' or tconcat(parts, '', 1, n_new)
  end

  if kn > 0 then
    HSET_M(dst_key, kv_li)
  end
  return { res[1], #flat / 2 }
end)

reg_rw('b_mig_swap_commit', function(keys, args)
  local shadow_pfx = args[1] or '__mig_'
  local swap_li = mig_split_list(args[2])
  local gf_li = mig_split_list(args[3])
  local drop_li = mig_split_list(args[4])
  local drop_gf_li = mig_split_list(args[5])
  local meta_kv_csv = args[6] or ''

  for i = 1, #swap_li do
    local k = swap_li[i]
    local sk = shadow_pfx .. k
    if redis.call('EXISTS', sk) == 1 then
      redis.call('RENAME', sk, k)
    else
      redis.call('DEL', k)
    end
  end

  for i = 1, #gf_li do
    local f = gf_li[i]
    local sv = redis.call('HGET', shadow_pfx .. 'c:g', f)
    if sv then
      redis.call('HSET', 'c:g', f, sv)
    else
      redis.call('HDEL', 'c:g', f)
    end
  end
  if #gf_li > 0 then
    HDEL_M(shadow_pfx .. 'c:g', gf_li)
  end

  for i = 1, #drop_li do
    redis.call('DEL', drop_li[i])
  end
  if #drop_gf_li > 0 then
    HDEL_M('c:g', drop_gf_li)
  end

  if meta_kv_csv ~= '' then
    local meta_pairs = mig_split_list(meta_kv_csv)
    local meta_kv, mn = {}, 0
    for i = 1, #meta_pairs do
      local entry = meta_pairs[i]
      local eq = sfind(entry, '=', 1, true)
      if eq and eq > 1 then
        mn = mn + 1
        meta_kv[mn] = ssub(entry, 1, eq - 1)
        mn = mn + 1
        meta_kv[mn] = ssub(entry, eq + 1)
      end
    end
    if mn > 0 then
      HSET_M('m:meta', meta_kv)
    end
  end
  redis.call('HDEL', 'm:meta', 'mig_ver', 'mig_stage', 'mig_cursor')
  return 1
end)

reg_rw('b_mig_clean_prefix', function(keys, args)
  local pfx = args[1] or '__mig_'
  if pfx == '' then error('clean_prefix requires non-empty prefix') end
  local cur, deleted = '0', 0
  repeat
    local res = redis.call('SCAN', cur, 'MATCH', pfx .. '*', 'COUNT', 500)
    cur = res[1]
    local batch = res[2]
    local n = #batch
    if n > 0 then
      for i = 1, n, CHUNK do
        local j = i + CHUNK - 1
        if j > n then j = n end
        deleted = deleted + redis.call('UNLINK', tunpack(batch, i, j))
      end
    end
  until cur == '0'
  return deleted
end)

reg_ro('b_mig_diff_key', function(keys, args)
  local live_k, vfy_k, kind = args[1], args[2], args[3]
  if ssub(kind, 1, 2) == 'g:' then
    local f = ssub(kind, 3)
    local a = redis.call('HGET', live_k, f) or '0'
    local b = redis.call('HGET', vfy_k, f) or '0'
    if tostring(a) ~= tostring(b) then
      return 'c:g.' .. f .. ' live=' .. tostring(a) .. ' expected=' .. tostring(b)
    end
    return ''
  end

  if kind == 'z' then
    local la = redis.call('ZCARD', live_k)
    local lb = redis.call('ZCARD', vfy_k)
    if la ~= lb then
      return live_k .. ' card mismatch live=' .. la .. ' expected=' .. lb
    end
    local pos = 0
    while pos < la do
      local stop = pos + 499
      local ma = redis.call('ZRANGE', live_k, pos, stop)
      local mb = redis.call('ZRANGE', vfy_k, pos, stop)
      if #ma ~= #mb then
        return live_k .. ' chunk len mismatch at ' .. pos
      end
      for i = 1, #ma do
        if ma[i] ~= mb[i] then
          return live_k .. ' member mismatch at ' .. (pos + i - 1)
        end
      end
      pos = pos + 500
    end
    return ''
  end

  local ha = redis.call('HLEN', live_k)
  local hb = redis.call('HLEN', vfy_k)
  if ha ~= hb then
    return live_k .. ' hlen mismatch live=' .. ha .. ' expected=' .. hb
  end
  if ha == 0 then return '' end
  local cur = '0'
  repeat
    local res = redis.call('HSCAN', live_k, cur, 'COUNT', 512)
    cur = res[1]
    local flat = res[2]
    local nf = #flat
    if nf > 0 then
      local f_li, fn = {}, 0
      for i = 1, nf, 2 do
        fn = fn + 1
        f_li[fn] = flat[i]
      end
      for i = 1, fn, CHUNK do
        local j = i + CHUNK - 1
        if j > fn then j = fn end
        local vals = redis.call('HMGET', vfy_k, tunpack(f_li, i, j))
        for k = 1, j - i + 1 do
          if vals[k] ~= flat[2 * (i + k - 1)] then
            return live_k .. ' field value mismatch'
          end
        end
      end
    end
  until cur == '0'
  return ''
end)

local mig_table = {}
reg_ro('b_mig_schema_keys', function(keys, args)
  return {
  }
end)

reg_rw('b_mig_rebuild_step', function(keys, args)
  local tbl_name, src_key, cursor, batch, shadow_pfx, filter_csv =
    args[1], args[2], args[3] or '0', tonumber(args[4]) or 256, args[5] or '', args[6] or ''
  local filt = mig_split_set(filter_csv)
  local res = redis.call('HSCAN', src_key, cursor, 'COUNT', batch)
  local flat = res[2]
  local scanned = #flat / 2
  return { res[1], 0 }
end)

