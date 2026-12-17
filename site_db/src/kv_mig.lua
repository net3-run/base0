#!lua name=site_db_mig
local ZERO1 = '\0'
local ZERO8 = '\0\0\0\0\0\0\0\0'
local CHUNK = 1000
local sbyte = ('').byte
local schar = ('').char
local ssub = ('').sub
local sfind = ('').find
local sgsub = ('').gsub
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
local function HGET(k, f) return redis.call('HGET', k, f) end
local function HSET(k, f, v) return redis.call('HSET', k, f, v) end
local function ZADD(k, m) return redis.call('ZADD', k, 0, m) end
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
local function inv1(s) return schar(255 - sbyte(s, 1)) end
local function inv4(s)
  local x1, x2, x3, x4 = sbyte(s, 1, 4)
  return schar(255 - x1, 255 - x2, 255 - x3, 255 - x4)
end
local function inv8(s)
  local x1, x2, x3, x4, x5, x6, x7, x8 = sbyte(s, 1, 8)
  return schar(255 - x1, 255 - x2, 255 - x3, 255 - x4, 255 - x5, 255 - x6, 255 - x7, 255 - x8)
end
local function lex_esc(s)
  if not sfind(s, '\0', 1, true) then return s .. '\0\0' end
  return sgsub(s, '%z', '\0\1') .. '\0\0'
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

reg_rw('s_mig_rewrite_step', function(keys, args)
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

reg_rw('s_mig_swap_commit', function(keys, args)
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

reg_rw('s_mig_clean_prefix', function(keys, args)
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

reg_ro('s_mig_diff_key', function(keys, args)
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
do
local T_audit_action = { t = 't:audit_action', pk = 'id' }

function T_audit_action.unpack(id_be8, raw)
  return { id = id_be8, val = raw }
end

function T_audit_action.apply(r, shadow_pfx, filt)
  if not filt or filt['audit_action_val_uidx'] then
    local uk_key = shadow_pfx .. 'u:audit_action_val_uidx'
    local uk = r.val
    local uval = r.id
    local prev = HGET(uk_key, uk)
    if prev and prev ~= uval then error('unique violation on ' .. uk_key) end
    HSET(uk_key, uk, uval)
  end
end
mig_table['audit_action'] = T_audit_action
end

do
local T_audit_log = { t = 't:audit_log', pk = 'id' }

function T_audit_log.unpack(id_be8, raw)
  local r = { id = id_be8, uid = ssub(raw, 1, 8), device_id = ssub(raw, 9, 16), action_id = ssub(raw, 17, 24), op_id = ssub(raw, 25, 32), site_id = ssub(raw, 33, 40), org_id = ssub(raw, 41, 48), project_id = ssub(raw, 49, 56), ts = ssub(raw, 57, 64), dispatch = ssub(raw, 65, 65) }
  local pos = 66
  r.ip, pos = inet_dec(raw, pos)
  r.val = ssub(raw, pos)
  return r
end

function T_audit_log.apply(r, shadow_pfx, filt)
  if not filt or filt['audit_log_ts_idx'] then
    ZADD(shadow_pfx .. 'i:audit_log_ts_idx', r.ts .. r.id)
  end
  if not filt or filt['audit_log_uid_ts_idx'] then
    ZADD(shadow_pfx .. 'i:audit_log_uid_ts_idx', r.uid .. inv8(r.ts) .. inv8(r.id))
  end
  if not filt or filt['audit_log_action_ts_idx'] then
    ZADD(shadow_pfx .. 'i:audit_log_action_ts_idx', r.action_id .. inv8(r.ts) .. inv8(r.id))
  end
  if not filt or filt['audit_log_op_ts_idx'] then
    if r.op_id > ZERO8 then
      ZADD(shadow_pfx .. 'i:audit_log_op_ts_idx', r.op_id .. inv8(r.ts) .. inv8(r.id))
    end
  end
  if not filt or filt['audit_log_device_ts_idx'] then
    if r.device_id > ZERO8 then
      ZADD(shadow_pfx .. 'i:audit_log_device_ts_idx', r.device_id .. inv8(r.ts) .. inv8(r.id))
    end
  end
  if not filt or filt['audit_log_ip_ts_idx'] then
    if r.ip ~= nil and r.ip ~= '' then
      ZADD(shadow_pfx .. 'i:audit_log_ip_ts_idx', '\000' .. lex_esc(r.ip) .. inv8(r.ts) .. inv8(r.id))
    end
  end
end
mig_table['audit_log'] = T_audit_log
end

do
local T_bill_channel = { t = 't:bill_channel', pk = 'id' }

function T_bill_channel.unpack(id_be8, raw)
  local r = { id = id_be8, enabled = ssub(raw, 1, 1) }
  local pos = 2
  r.merchant_ref, pos = var_dec(raw, pos)
  r.label = ssub(raw, pos)
  return r
end

function T_bill_channel.apply(r, shadow_pfx, filt)
  if not filt or filt['__pk__'] then ZADD(shadow_pfx .. 'pk:bill_channel', r.id) end
  if not filt or filt['bill_channel_ref'] then
    local uk_key = shadow_pfx .. 'u:bill_channel_ref'
    local uk = r.merchant_ref
    local uval = r.id
    local prev = HGET(uk_key, uk)
    if prev and prev ~= uval then error('unique violation on ' .. uk_key) end
    HSET(uk_key, uk, uval)
  end
end
mig_table['bill_channel'] = T_bill_channel
end

do
local T_bill_channel_currency = { t = 't:bill_channel_currency', pk = 'id' }

function T_bill_channel_currency.unpack(id_be8, raw)
  return { id = id_be8, channel_id = ssub(raw, 1, 8), enabled = ssub(raw, 9, 9), paid_code = ssub(raw, 10) }
end

function T_bill_channel_currency.apply(r, shadow_pfx, filt)
  if not filt or filt['bill_channel_currency_pair'] then
    local uk_key = shadow_pfx .. 'u:bill_channel_currency_pair'
    local uk = r.channel_id .. r.paid_code
    local uval = r.id
    local prev = HGET(uk_key, uk)
    if prev and prev ~= uval then error('unique violation on ' .. uk_key) end
    HSET(uk_key, uk, uval)
  end
  if not filt or filt['bill_channel_currency_channel'] then
    ZADD(shadow_pfx .. 'i:bill_channel_currency_channel', r.channel_id .. r.enabled .. r.id)
  end
end
mig_table['bill_channel_currency'] = T_bill_channel_currency
end

do
local T_bill_link = { t = 't:bill_link', pk = 'id' }

function T_bill_link.unpack(id_be8, raw)
  return { id = id_be8, org_id = ssub(raw, 1, 8), method_id = ssub(raw, 9, 16), uid = ssub(raw, 17, 24), member_id = ssub(raw, 25, 32), owner_uid = ssub(raw, 33, 40), priority = ssub(raw, 41, 44), cap_minor = ssub(raw, 45, 52), currency = ssub(raw, 53) }
end

function T_bill_link.apply(r, shadow_pfx, filt)
  if not filt or filt['bill_link_pair'] then
    local uk_key = shadow_pfx .. 'u:bill_link_pair'
    local uk = r.org_id .. r.method_id
    local uval = r.id
    local prev = HGET(uk_key, uk)
    if prev and prev ~= uval then error('unique violation on ' .. uk_key) end
    HSET(uk_key, uk, uval)
  end
  if not filt or filt['bill_link_method'] then
    ZADD(shadow_pfx .. 'i:bill_link_method', r.method_id .. r.id)
  end
  if not filt or filt['bill_link_order'] then
    ZADD(shadow_pfx .. 'i:bill_link_order', r.org_id .. r.priority .. r.id)
  end
end
mig_table['bill_link'] = T_bill_link
end

do
local T_bill_loss = { t = 't:bill_loss', pk = 'id' }

function T_bill_loss.unpack(id_be8, raw)
  return { id = id_be8, org_id = ssub(raw, 1, 8), channel_id = ssub(raw, 9, 16), loss_ppm = ssub(raw, 17, 20), paid_code = ssub(raw, 21) }
end

function T_bill_loss.apply(r, shadow_pfx, filt)
  if not filt or filt['bill_loss_pair'] then
    local uk_key = shadow_pfx .. 'u:bill_loss_pair'
    local uk = r.org_id .. r.channel_id .. r.paid_code
    local uval = r.id .. r.loss_ppm
    local prev = HGET(uk_key, uk)
    if prev and prev ~= uval then error('unique violation on ' .. uk_key) end
    HSET(uk_key, uk, uval)
  end
end
mig_table['bill_loss'] = T_bill_loss
end

do
local T_bill_method = { t = 't:bill_method', pk = 'id' }

function T_bill_method.unpack(id_be8, raw)
  local r = { id = id_be8, uid = ssub(raw, 1, 8), channel_id = ssub(raw, 9, 16), active = ssub(raw, 17, 17) }
  local pos = 18
  r.vault_ref, pos = var_dec(raw, pos)
  r.label = ssub(raw, pos)
  return r
end

function T_bill_method.apply(r, shadow_pfx, filt)
  if not filt or filt['bill_method_ref'] then
    local uk_key = shadow_pfx .. 'u:bill_method_ref'
    local uk = r.channel_id .. r.vault_ref
    local uval = r.id
    local prev = HGET(uk_key, uk)
    if prev and prev ~= uval then error('unique violation on ' .. uk_key) end
    HSET(uk_key, uk, uval)
  end
  if not filt or filt['bill_method_user'] then
    ZADD(shadow_pfx .. 'i:bill_method_user', r.uid .. r.id)
  end
end
mig_table['bill_method'] = T_bill_method
end

do
local T_bill_policy = { t = 't:bill_policy', pk = 'id' }

function T_bill_policy.unpack(id_be8, raw)
  return { id = id_be8, org_id = ssub(raw, 1, 8), cpu_million_ms_minor = ssub(raw, 9, 16), gb_month_minor = ssub(raw, 17, 24), auto_max_minor = ssub(raw, 25, 32), period = ssub(raw, 33, 36), free = ssub(raw, 37, 37), free_cpu_us = ssub(raw, 38, 53), free_byte = ssub(raw, 54, 61), limited = ssub(raw, 62, 62), cap_minor = ssub(raw, 63, 70), as_of_ms = ssub(raw, 71, 78), binding_id = ssub(raw, 79, 86), last_id = ssub(raw, 87, 94), estimated_minor = ssub(raw, 95, 110), currency_id = ssub(raw, 111, 118) }
end

function T_bill_policy.apply(r, shadow_pfx, filt)
  if not filt or filt['bill_policy_month'] then
    local uk_key = shadow_pfx .. 'u:bill_policy_month'
    local uk = r.org_id .. r.period
    local uval = r.id
    local prev = HGET(uk_key, uk)
    if prev and prev ~= uval then error('unique violation on ' .. uk_key) end
    HSET(uk_key, uk, uval)
  end
end
mig_table['bill_policy'] = T_bill_policy
end

do
local T_bill_price = { t = 't:bill_price', pk = 'id' }

function T_bill_price.unpack(id_be8, raw)
  return { id = id_be8, policy_id = ssub(raw, 1, 8), category = ssub(raw, 9, 9), cpu_million_ms_minor = ssub(raw, 10, 17), gb_month_minor = ssub(raw, 18, 25), product = ssub(raw, 26) }
end

function T_bill_price.apply(r, shadow_pfx, filt)
  if not filt or filt['bill_price_product'] then
    local uk_key = shadow_pfx .. 'u:bill_price_product'
    local uk = r.policy_id .. r.category .. r.product
    local uval = r.id
    local prev = HGET(uk_key, uk)
    if prev and prev ~= uval then error('unique violation on ' .. uk_key) end
    HSET(uk_key, uk, uval)
  end
end
mig_table['bill_price'] = T_bill_price
end

do
local T_bill_project_ref = { t = 't:bill_project_ref', pk = 'id' }

function T_bill_project_ref.unpack(id_be8, raw)
  return { id = id_be8, binding_id = ssub(raw, 1, 8), period = ssub(raw, 9, 12), ref_set = ssub(raw, 13, 13), ref_id = ssub(raw, 14, 21) }
end

function T_bill_project_ref.apply(r, shadow_pfx, filt)
  if not filt or filt['bill_project_ref_month'] then
    local uk_key = shadow_pfx .. 'u:bill_project_ref_month'
    local uk = r.binding_id .. r.period
    local uval = r.id
    local prev = HGET(uk_key, uk)
    if prev and prev ~= uval then error('unique violation on ' .. uk_key) end
    HSET(uk_key, uk, uval)
    ZADD(shadow_pfx .. 'i:bill_project_ref_month', r.binding_id .. r.period .. r.id)
  end
end
mig_table['bill_project_ref'] = T_bill_project_ref
end

do
local T_bill_receipt = { t = 't:bill_receipt', pk = 'id' }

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

function T_bill_receipt.apply(r, shadow_pfx, filt)
  if not filt or filt['bill_receipt_payment'] then
    local uk_key = shadow_pfx .. 'u:bill_receipt_payment'
    local uk = r.payment_ref
    local uval = r.id
    local prev = HGET(uk_key, uk)
    if prev and prev ~= uval then error('unique violation on ' .. uk_key) end
    HSET(uk_key, uk, uval)
  end
  if not filt or filt['bill_receipt_org'] then
    ZADD(shadow_pfx .. 'i:bill_receipt_org', r.org_id .. inv8(r.id))
  end
end
mig_table['bill_receipt'] = T_bill_receipt
end

do
local T_bill_share = { t = 't:bill_share', pk = 'id' }

function T_bill_share.unpack(id_be8, raw)
  return { id = id_be8, usage_id = ssub(raw, 1, 8), as_of_ms = ssub(raw, 9, 16), pos = ssub(raw, 17, 24), user_id = ssub(raw, 25, 32), cpu_us = ssub(raw, 33, 48), live_byte = ssub(raw, 49, 56), byte_day = ssub(raw, 57, 72) }
end

function T_bill_share.apply(r, shadow_pfx, filt)
  if not filt or filt['bill_share_pos'] then
    local uk_key = shadow_pfx .. 'u:bill_share_pos'
    local uk = r.usage_id .. r.pos
    local uval = r.id
    local prev = HGET(uk_key, uk)
    if prev and prev ~= uval then error('unique violation on ' .. uk_key) end
    HSET(uk_key, uk, uval)
  end
  if not filt or filt['bill_share_page'] then
    ZADD(shadow_pfx .. 'i:bill_share_page', r.usage_id .. r.as_of_ms .. r.pos .. r.id)
  end
end
mig_table['bill_share'] = T_bill_share
end

do
local T_bill_statement = { t = 't:bill_statement', pk = 'id' }

function T_bill_statement.unpack(id_be8, raw)
  return { id = id_be8, org_id = ssub(raw, 1, 8), period = ssub(raw, 9, 12), policy_id = ssub(raw, 13, 20), end_ms = ssub(raw, 21, 28), last_id = ssub(raw, 29, 36), cpu_us = ssub(raw, 37, 52), live_byte = ssub(raw, 53, 60), byte_day = ssub(raw, 61, 76), amount_minor = ssub(raw, 77, 92), source_ref = ssub(raw, 93) }
end

function T_bill_statement.apply(r, shadow_pfx, filt)
  if not filt or filt['bill_statement_month'] then
    local uk_key = shadow_pfx .. 'u:bill_statement_month'
    local uk = r.org_id .. r.period
    local uval = r.id
    local prev = HGET(uk_key, uk)
    if prev and prev ~= uval then error('unique violation on ' .. uk_key) end
    HSET(uk_key, uk, uval)
    ZADD(shadow_pfx .. 'i:bill_statement_month', r.org_id .. r.period .. r.id)
  end
end
mig_table['bill_statement'] = T_bill_statement
end

do
local T_bill_usage = { t = 't:bill_usage', pk = 'id' }

function T_bill_usage.unpack(id_be8, raw)
  local r = { id = id_be8, cpu_us = ssub(raw, 1, 16), byte_day = ssub(raw, 17, 32), share_cnt = ssub(raw, 33, 40), project_id = ssub(raw, 41, 48), ref_set = ssub(raw, 49, 49), ref_id = ssub(raw, 50, 57), origin = ssub(raw, 58, 65), db_id = ssub(raw, 66, 73), as_of_ms = ssub(raw, 74, 81), live_byte = ssub(raw, 82, 89), period = ssub(raw, 90, 93), org_id = ssub(raw, 94, 101) }
  local pos = 102
  r.engine, pos = var_dec(raw, pos)
  r.label = ssub(raw, pos)
  return r
end

function T_bill_usage.apply(r, shadow_pfx, filt)
  if not filt or filt['bill_usage_resource'] then
    local uk_key = shadow_pfx .. 'u:bill_usage_resource'
    local uk = r.period .. r.origin .. lex_esc(r.engine) .. r.db_id
    local uval = r.id
    local prev = HGET(uk_key, uk)
    if prev and prev ~= uval then error('unique violation on ' .. uk_key) end
    HSET(uk_key, uk, uval)
  end
  if not filt or filt['bill_usage_org'] then
    ZADD(shadow_pfx .. 'i:bill_usage_org', r.period .. r.org_id .. r.id)
  end
  if not filt or filt['bill_usage_project'] then
    ZADD(shadow_pfx .. 'i:bill_usage_project', r.period .. r.project_id .. r.org_id .. r.id)
  end
end
mig_table['bill_usage'] = T_bill_usage
end

do
local T_fx_currency = { t = 't:fx_currency', pk = 'id' }

function T_fx_currency.unpack(id_be8, raw)
  return { id = id_be8, minor_digits = ssub(raw, 1, 1), enabled = ssub(raw, 2, 2), code = ssub(raw, 3) }
end

function T_fx_currency.apply(r, shadow_pfx, filt)
  if not filt or filt['__pk__'] then ZADD(shadow_pfx .. 'pk:fx_currency', r.id) end
  if not filt or filt['fx_currency_code'] then
    local uk_key = shadow_pfx .. 'u:fx_currency_code'
    local uk = r.code
    local uval = r.id
    local prev = HGET(uk_key, uk)
    if prev and prev ~= uval then error('unique violation on ' .. uk_key) end
    HSET(uk_key, uk, uval)
  end
end
mig_table['fx_currency'] = T_fx_currency
end

do
local T_fx_rate = { t = 't:fx_rate', pk = 'id' }

function T_fx_rate.unpack(id_be8, raw)
  return { id = id_be8, rate_e12 = ssub(raw, 1, 16), base_id = ssub(raw, 17, 24), quote_id = ssub(raw, 25, 32), valid_ms = ssub(raw, 33, 40), expires_ms = ssub(raw, 41, 48), source_ref = ssub(raw, 49) }
end

function T_fx_rate.apply(r, shadow_pfx, filt)
  if not filt or filt['fx_pair_time'] then
    local uk_key = shadow_pfx .. 'u:fx_pair_time'
    local uk = r.base_id .. r.quote_id .. r.valid_ms
    local uval = r.id
    local prev = HGET(uk_key, uk)
    if prev and prev ~= uval then error('unique violation on ' .. uk_key) end
    HSET(uk_key, uk, uval)
    ZADD(shadow_pfx .. 'i:fx_pair_time', r.base_id .. r.quote_id .. inv8(r.valid_ms) .. r.id)
  end
end
mig_table['fx_rate'] = T_fx_rate
end

do
local T_iam_admin = { t = 't:iam_admin', pk = 'uid' }

function T_iam_admin.unpack(id_be8, raw)
  return { uid = id_be8, op_id = ssub(raw, 1, 8), ts = ssub(raw, 9, 16), role = ssub(raw, 17, 17) }
end

function T_iam_admin.apply(r, shadow_pfx, filt)
  if not filt or filt['iam_admin_role_uid_idx'] then
    ZADD(shadow_pfx .. 'i:iam_admin_role_uid_idx', inv1(r.role) .. r.uid .. r.op_id .. r.ts)
  end
end
mig_table['iam_admin'] = T_iam_admin
end

do
local T_iam_agent = { t = 't:iam_agent', pk = 'id' }

function T_iam_agent.unpack(id_be8, raw)
  return { id = id_be8, hash = ssub(raw, 1, 16), val = ssub(raw, 17) }
end

function T_iam_agent.apply(r, shadow_pfx, filt)
  if not filt or filt['iam_agent_hash_uidx'] then
    local uk_key = shadow_pfx .. 'u:iam_agent_hash_uidx'
    local uk = r.hash
    local uval = r.id
    local prev = HGET(uk_key, uk)
    if prev and prev ~= uval then error('unique violation on ' .. uk_key) end
    HSET(uk_key, uk, uval)
  end
end
mig_table['iam_agent'] = T_iam_agent
end

do
local T_iam_device = { t = 't:iam_device', pk = 'id' }

function T_iam_device.unpack(id_be8, raw)
  return { id = id_be8, agent_id = ssub(raw, 1, 8), token = ssub(raw, 9) }
end

function T_iam_device.apply(r, shadow_pfx, filt)
  if not filt or filt['iam_device_token_uidx'] then
    local uk_key = shadow_pfx .. 'u:iam_device_token_uidx'
    local uk = r.token
    local uval = r.id .. r.agent_id
    local prev = HGET(uk_key, uk)
    if prev and prev ~= uval then error('unique violation on ' .. uk_key) end
    HSET(uk_key, uk, uval)
  end
end
mig_table['iam_device'] = T_iam_device
end

do
local T_iam_host = { t = 't:iam_host', pk = 'id' }

function T_iam_host.unpack(id_be8, raw)
  return { id = id_be8, val = raw }
end

function T_iam_host.apply(r, shadow_pfx, filt)
  if not filt or filt['iam_host_val_uidx'] then
    local uk_key = shadow_pfx .. 'u:iam_host_val_uidx'
    local uk = r.val
    local uval = r.id
    local prev = HGET(uk_key, uk)
    if prev and prev ~= uval then error('unique violation on ' .. uk_key) end
    HSET(uk_key, uk, uval)
  end
end
mig_table['iam_host'] = T_iam_host
end

do
local T_iam_mail = { t = 't:iam_mail', pk = 'id' }

function T_iam_mail.unpack(id_be8, raw)
  return { id = id_be8, host_id = ssub(raw, 1, 8), prefix = ssub(raw, 9) }
end

function T_iam_mail.apply(r, shadow_pfx, filt)
  if not filt or filt['iam_mail_host_prefix_uidx'] then
    local uk_key = shadow_pfx .. 'u:iam_mail_host_prefix_uidx'
    local uk = r.host_id .. r.prefix
    local uval = r.id
    local prev = HGET(uk_key, uk)
    if prev and prev ~= uval then error('unique violation on ' .. uk_key) end
    HSET(uk_key, uk, uval)
  end
end
mig_table['iam_mail'] = T_iam_mail
end

do
local T_iam_signed = { t = 't:iam_signed', pk = 'id' }

function T_iam_signed.unpack(id_be8, raw)
  return { id = id_be8, device_id = ssub(raw, 1, 8), uid = ssub(raw, 9, 16), ts = ssub(raw, 17, 24) }
end

function T_iam_signed.apply(r, shadow_pfx, filt)
  if not filt or filt['iam_signed_device_uid_uidx'] then
    local uk_key = shadow_pfx .. 'u:iam_signed_device_uid_uidx'
    local uk = r.device_id .. r.uid
    local uval = r.id
    local prev = HGET(uk_key, uk)
    if prev and prev ~= uval then error('unique violation on ' .. uk_key) end
    HSET(uk_key, uk, uval)
  end
  if not filt or filt['iam_signed_active_device_idx'] then
    if r.ts > ZERO8 then
      ZADD(shadow_pfx .. 'i:iam_signed_active_device_idx', r.device_id .. inv8(r.ts) .. inv8(r.id) .. r.uid)
    end
  end
  if not filt or filt['iam_signed_active_uid_idx'] then
    if r.ts > ZERO8 then
      ZADD(shadow_pfx .. 'i:iam_signed_active_uid_idx', r.uid .. inv8(r.ts) .. inv8(r.id) .. r.device_id)
    end
  end
  if not filt or filt['iam_signed_history_device_idx'] then
    if r.ts == ZERO8 then
      ZADD(shadow_pfx .. 'i:iam_signed_history_device_idx', r.device_id .. inv8(r.id) .. r.uid)
    end
  end
end
mig_table['iam_signed'] = T_iam_signed
end

do
local T_iam_user_mail = { t = 't:iam_user_mail', pk = 'mail_id' }

function T_iam_user_mail.unpack(id_be8, raw)
  return { mail_id = id_be8, uid = ssub(raw, 1, 8), ts = ssub(raw, 9, 16) }
end

function T_iam_user_mail.apply(r, shadow_pfx, filt)
  if not filt or filt['iam_user_mail_uid_ts_idx'] then
    ZADD(shadow_pfx .. 'i:iam_user_mail_uid_ts_idx', r.uid .. inv8(r.ts) .. inv8(r.mail_id))
  end
end
mig_table['iam_user_mail'] = T_iam_user_mail
end

do
local T_mig = { t = 't:mig', pk = 'id' }

function T_mig.unpack(id_be8, raw)
  return { id = id_be8, ts = ssub(raw, 1, 8), ver = ssub(raw, 9, 12), scope = ssub(raw, 13, 13) }
end

function T_mig.apply(r, shadow_pfx, filt)
  if not filt or filt['mig_scope_ver_uidx'] then
    local uk_key = shadow_pfx .. 'u:mig_scope_ver_uidx'
    local uk = r.scope .. r.ver
    local uval = r.id
    local prev = HGET(uk_key, uk)
    if prev and prev ~= uval then error('unique violation on ' .. uk_key) end
    HSET(uk_key, uk, uval)
    ZADD(shadow_pfx .. 'i:mig_scope_ver_uidx', r.scope .. inv4(r.ver) .. r.id)
  end
end
mig_table['mig'] = T_mig
end

do
local T_org = { t = 't:org', pk = 'id' }

function T_org.unpack(id_be8, raw)
  local r = { id = id_be8, owner_uid = ssub(raw, 1, 8), creator_uid = ssub(raw, 9, 16) }
  local pos = 17
  r.app, pos = var_dec(raw, pos)
  r.customer, pos = var_dec(raw, pos)
  r.name = ssub(raw, pos)
  return r
end

function T_org.apply(r, shadow_pfx, filt)
  if not filt or filt['org_customer'] then
    local uk_key = shadow_pfx .. 'u:org_customer'
    local uk = lex_esc(r.app) .. r.customer
    local uval = r.id
    local prev = HGET(uk_key, uk)
    if prev and prev ~= uval then error('unique violation on ' .. uk_key) end
    HSET(uk_key, uk, uval)
  end
  if not filt or filt['org_owner'] then
    ZADD(shadow_pfx .. 'i:org_owner', r.owner_uid .. r.id)
  end
end
mig_table['org'] = T_org
end

do
local T_org_db_request = { t = 't:org_db_request', pk = 'id' }

function T_org_db_request.unpack(id_be8, raw)
  local r = { id = id_be8, project_id = ssub(raw, 1, 8), request_id = ssub(raw, 9, 16), member_id = ssub(raw, 17, 24), origin = ssub(raw, 25, 32), ref_set = ssub(raw, 33, 33), ref_id = ssub(raw, 34, 41) }
  local pos = 42
  r.engine, pos = var_dec(raw, pos)
  r.name = ssub(raw, pos)
  return r
end

function T_org_db_request.apply(r, shadow_pfx, filt)
  if not filt or filt['org_db_request_key'] then
    local uk_key = shadow_pfx .. 'u:org_db_request_key'
    local uk = r.project_id .. r.request_id
    local uval = r.id
    local prev = HGET(uk_key, uk)
    if prev and prev ~= uval then error('unique violation on ' .. uk_key) end
    HSET(uk_key, uk, uval)
    ZADD(shadow_pfx .. 'i:org_db_request_key', r.project_id .. r.request_id .. r.id)
  end
  if not filt or filt['org_db_request_name'] then
    local uk_key = shadow_pfx .. 'u:org_db_request_name'
    local uk = r.project_id .. lex_esc(r.engine) .. r.name
    local uval = r.id
    local prev = HGET(uk_key, uk)
    if prev and prev ~= uval then error('unique violation on ' .. uk_key) end
    HSET(uk_key, uk, uval)
  end
end
mig_table['org_db_request'] = T_org_db_request
end

do
local T_org_member = { t = 't:org_member', pk = 'id' }

function T_org_member.unpack(id_be8, raw)
  return { id = id_be8, org_id = ssub(raw, 1, 8), uid = ssub(raw, 9, 16), role = ssub(raw, 17, 17) }
end

function T_org_member.apply(r, shadow_pfx, filt)
  if not filt or filt['org_member_key'] then
    local uk_key = shadow_pfx .. 'u:org_member_key'
    local uk = r.org_id .. r.uid
    local uval = r.id .. r.role
    local prev = HGET(uk_key, uk)
    if prev and prev ~= uval then error('unique violation on ' .. uk_key) end
    HSET(uk_key, uk, uval)
    ZADD(shadow_pfx .. 'i:org_member_key', r.org_id .. r.uid .. r.id)
  end
  if not filt or filt['org_member_uid'] then
    ZADD(shadow_pfx .. 'i:org_member_uid', r.uid .. r.org_id .. r.id)
  end
end
mig_table['org_member'] = T_org_member
end

do
local T_org_project = { t = 't:org_project', pk = 'id' }

function T_org_project.unpack(id_be8, raw)
  local r = { id = id_be8, org_id = ssub(raw, 1, 8), creator_uid = ssub(raw, 9, 16) }
  local pos = 17
  r.cap_minor, pos = opt_fix_dec(raw, pos, 8)
  r.name = ssub(raw, pos)
  return r
end

function T_org_project.apply(r, shadow_pfx, filt)
  if not filt or filt['org_project_name'] then
    local uk_key = shadow_pfx .. 'u:org_project_name'
    local uk = r.org_id .. r.name
    local uval = r.id
    local prev = HGET(uk_key, uk)
    if prev and prev ~= uval then error('unique violation on ' .. uk_key) end
    HSET(uk_key, uk, uval)
  end
  if not filt or filt['org_project_org'] then
    ZADD(shadow_pfx .. 'i:org_project_org', r.org_id .. r.id)
  end
end
mig_table['org_project'] = T_org_project
end

do
local T_org_project_db = { t = 't:org_project_db', pk = 'id' }

function T_org_project_db.unpack(id_be8, raw)
  local r = { id = id_be8, project_id = ssub(raw, 1, 8), org_id = ssub(raw, 9, 16), first_period = ssub(raw, 17, 20), origin = ssub(raw, 21, 28), db_id = ssub(raw, 29, 36), ref_set = ssub(raw, 37, 37), ref_id = ssub(raw, 38, 45) }
  local pos = 46
  r.ticket_id, pos = opt_fix_dec(raw, pos, 8)
  r.engine = ssub(raw, pos)
  return r
end

function T_org_project_db.uk_org_project_db_ticket(r)
  if r.ticket_id == nil then return nil end
  return r.ticket_id
end

function T_org_project_db.apply(r, shadow_pfx, filt)
  if not filt or filt['org_project_db_resource'] then
    local uk_key = shadow_pfx .. 'u:org_project_db_resource'
    local uk = r.origin .. lex_esc(r.engine) .. r.db_id
    local uval = r.id .. r.project_id
    local prev = HGET(uk_key, uk)
    if prev and prev ~= uval then error('unique violation on ' .. uk_key) end
    HSET(uk_key, uk, uval)
  end
  if not filt or filt['org_project_db_project'] then
    ZADD(shadow_pfx .. 'i:org_project_db_project', r.project_id .. r.id)
  end
  if not filt or filt['org_project_db_ticket'] then
    local uk = T_org_project_db.uk_org_project_db_ticket(r)
    if uk ~= nil then
      local uk_key = shadow_pfx .. 'u:org_project_db_ticket'
      local uval = r.id .. r.db_id
      local prev = HGET(uk_key, uk)
      if prev and prev ~= uval then error('unique violation on ' .. uk_key) end
      HSET(uk_key, uk, uval)
    end
  end
  if not filt or filt['org_project_db_payer'] then
    ZADD(shadow_pfx .. 'i:org_project_db_payer', r.org_id .. r.id)
  end
end
mig_table['org_project_db'] = T_org_project_db
end

do
local T_org_project_member = { t = 't:org_project_member', pk = 'id' }

function T_org_project_member.unpack(id_be8, raw)
  return { id = id_be8, project_id = ssub(raw, 1, 8), member_id = ssub(raw, 9, 16), role = ssub(raw, 17, 17) }
end

function T_org_project_member.apply(r, shadow_pfx, filt)
  if not filt or filt['org_project_member_key'] then
    local uk_key = shadow_pfx .. 'u:org_project_member_key'
    local uk = r.project_id .. r.member_id
    local uval = r.id .. r.role
    local prev = HGET(uk_key, uk)
    if prev and prev ~= uval then error('unique violation on ' .. uk_key) end
    HSET(uk_key, uk, uval)
  end
  if not filt or filt['org_project_member_by_member'] then
    ZADD(shadow_pfx .. 'i:org_project_member_by_member', r.member_id .. r.project_id .. r.id)
  end
end
mig_table['org_project_member'] = T_org_project_member
end

do
local T_report_month = { t = 't:report_month', pk = 'id' }

function T_report_month.unpack(id_be8, raw)
  return { id = id_be8, period = ssub(raw, 1, 4), statement_id = ssub(raw, 5, 12), end_ms = ssub(raw, 13, 20), cpu_us = ssub(raw, 21, 36), live_byte = ssub(raw, 37, 44), byte_day = ssub(raw, 45, 60), amount_minor = ssub(raw, 61, 76), currency = ssub(raw, 77) }
end

function T_report_month.apply(r, shadow_pfx, filt)
  if not filt or filt['report_month_period'] then
    local uk_key = shadow_pfx .. 'u:report_month_period'
    local uk = r.period
    local uval = r.id
    local prev = HGET(uk_key, uk)
    if prev and prev ~= uval then error('unique violation on ' .. uk_key) end
    HSET(uk_key, uk, uval)
  end
end
mig_table['report_month'] = T_report_month
end

do
local T_report_owner = { t = 't:report_owner', pk = 'id' }

function T_report_owner.unpack(id_be8, raw)
  return { id = id_be8, slot = ssub(raw, 1, 1), site_id = ssub(raw, 2, 9), org_id = ssub(raw, 10, 17) }
end

function T_report_owner.apply(r, shadow_pfx, filt)
  if not filt or filt['report_owner_slot'] then
    local uk_key = shadow_pfx .. 'u:report_owner_slot'
    local uk = r.slot
    local uval = r.id
    local prev = HGET(uk_key, uk)
    if prev and prev ~= uval then error('unique violation on ' .. uk_key) end
    HSET(uk_key, uk, uval)
  end
end
mig_table['report_owner'] = T_report_owner
end

reg_ro('s_mig_schema_keys', function(keys, args)
  return {
    { 'audit_action', 'audit_action_val_uidx', 'h', 'u:audit_action_val_uidx' },
    { 'audit_log', 'audit_log_ts_idx', 'z', 'i:audit_log_ts_idx' },
    { 'audit_log', 'audit_log_uid_ts_idx', 'z', 'i:audit_log_uid_ts_idx' },
    { 'audit_log', 'audit_log_action_ts_idx', 'z', 'i:audit_log_action_ts_idx' },
    { 'audit_log', 'audit_log_op_ts_idx', 'z', 'i:audit_log_op_ts_idx' },
    { 'audit_log', 'audit_log_device_ts_idx', 'z', 'i:audit_log_device_ts_idx' },
    { 'audit_log', 'audit_log_ip_ts_idx', 'z', 'i:audit_log_ip_ts_idx' },
    { 'bill_channel', '__pk__', 'z', 'pk:bill_channel' },
    { 'bill_channel', 'bill_channel_ref', 'h', 'u:bill_channel_ref' },
    { 'bill_channel_currency', 'bill_channel_currency_pair', 'h', 'u:bill_channel_currency_pair' },
    { 'bill_channel_currency', 'bill_channel_currency_channel', 'z', 'i:bill_channel_currency_channel' },
    { 'bill_link', 'bill_link_pair', 'h', 'u:bill_link_pair' },
    { 'bill_link', 'bill_link_method', 'z', 'i:bill_link_method' },
    { 'bill_link', 'bill_link_order', 'z', 'i:bill_link_order' },
    { 'bill_loss', 'bill_loss_pair', 'h', 'u:bill_loss_pair' },
    { 'bill_method', 'bill_method_ref', 'h', 'u:bill_method_ref' },
    { 'bill_method', 'bill_method_user', 'z', 'i:bill_method_user' },
    { 'bill_policy', 'bill_policy_month', 'h', 'u:bill_policy_month' },
    { 'bill_price', 'bill_price_product', 'h', 'u:bill_price_product' },
    { 'bill_project_ref', 'bill_project_ref_month', 'h', 'u:bill_project_ref_month' },
    { 'bill_project_ref', 'bill_project_ref_month', 'z', 'i:bill_project_ref_month' },
    { 'bill_receipt', 'bill_receipt_payment', 'h', 'u:bill_receipt_payment' },
    { 'bill_receipt', 'bill_receipt_org', 'z', 'i:bill_receipt_org' },
    { 'bill_share', 'bill_share_pos', 'h', 'u:bill_share_pos' },
    { 'bill_share', 'bill_share_page', 'z', 'i:bill_share_page' },
    { 'bill_statement', 'bill_statement_month', 'h', 'u:bill_statement_month' },
    { 'bill_statement', 'bill_statement_month', 'z', 'i:bill_statement_month' },
    { 'bill_usage', 'bill_usage_resource', 'h', 'u:bill_usage_resource' },
    { 'bill_usage', 'bill_usage_org', 'z', 'i:bill_usage_org' },
    { 'bill_usage', 'bill_usage_project', 'z', 'i:bill_usage_project' },
    { 'fx_currency', '__pk__', 'z', 'pk:fx_currency' },
    { 'fx_currency', 'fx_currency_code', 'h', 'u:fx_currency_code' },
    { 'fx_rate', 'fx_pair_time', 'h', 'u:fx_pair_time' },
    { 'fx_rate', 'fx_pair_time', 'z', 'i:fx_pair_time' },
    { 'iam_admin', 'iam_admin_role_uid_idx', 'z', 'i:iam_admin_role_uid_idx' },
    { 'iam_agent', 'iam_agent_hash_uidx', 'h', 'u:iam_agent_hash_uidx' },
    { 'iam_device', 'iam_device_token_uidx', 'h', 'u:iam_device_token_uidx' },
    { 'iam_host', 'iam_host_val_uidx', 'h', 'u:iam_host_val_uidx' },
    { 'iam_mail', 'iam_mail_host_prefix_uidx', 'h', 'u:iam_mail_host_prefix_uidx' },
    { 'iam_signed', 'iam_signed_device_uid_uidx', 'h', 'u:iam_signed_device_uid_uidx' },
    { 'iam_signed', 'iam_signed_active_device_idx', 'z', 'i:iam_signed_active_device_idx' },
    { 'iam_signed', 'iam_signed_active_uid_idx', 'z', 'i:iam_signed_active_uid_idx' },
    { 'iam_signed', 'iam_signed_history_device_idx', 'z', 'i:iam_signed_history_device_idx' },
    { 'iam_user_mail', 'iam_user_mail_uid_ts_idx', 'z', 'i:iam_user_mail_uid_ts_idx' },
    { 'mig', 'mig_scope_ver_uidx', 'h', 'u:mig_scope_ver_uidx' },
    { 'mig', 'mig_scope_ver_uidx', 'z', 'i:mig_scope_ver_uidx' },
    { 'org', 'org_customer', 'h', 'u:org_customer' },
    { 'org', 'org_owner', 'z', 'i:org_owner' },
    { 'org_db_request', 'org_db_request_key', 'h', 'u:org_db_request_key' },
    { 'org_db_request', 'org_db_request_key', 'z', 'i:org_db_request_key' },
    { 'org_db_request', 'org_db_request_name', 'h', 'u:org_db_request_name' },
    { 'org_member', 'org_member_key', 'h', 'u:org_member_key' },
    { 'org_member', 'org_member_key', 'z', 'i:org_member_key' },
    { 'org_member', 'org_member_uid', 'z', 'i:org_member_uid' },
    { 'org_project', 'org_project_name', 'h', 'u:org_project_name' },
    { 'org_project', 'org_project_org', 'z', 'i:org_project_org' },
    { 'org_project_db', 'org_project_db_resource', 'h', 'u:org_project_db_resource' },
    { 'org_project_db', 'org_project_db_project', 'z', 'i:org_project_db_project' },
    { 'org_project_db', 'org_project_db_ticket', 'h', 'u:org_project_db_ticket' },
    { 'org_project_db', 'org_project_db_payer', 'z', 'i:org_project_db_payer' },
    { 'org_project_member', 'org_project_member_key', 'h', 'u:org_project_member_key' },
    { 'org_project_member', 'org_project_member_by_member', 'z', 'i:org_project_member_by_member' },
    { 'report_month', 'report_month_period', 'h', 'u:report_month_period' },
    { 'report_owner', 'report_owner_slot', 'h', 'u:report_owner_slot' },
  }
end)

reg_rw('s_mig_rebuild_step', function(keys, args)
  local tbl_name, src_key, cursor, batch, shadow_pfx, filter_csv =
    args[1], args[2], args[3] or '0', tonumber(args[4]) or 256, args[5] or '', args[6] or ''
  local filt = mig_split_set(filter_csv)
  local res = redis.call('HSCAN', src_key, cursor, 'COUNT', batch)
  local flat = res[2]
  local scanned = #flat / 2
  local tbl = mig_table[tbl_name]
  if not tbl then error('unknown migration table: ' .. tostring(tbl_name)) end
  local unpack_fn, apply = tbl.unpack, tbl.apply
  for i = 1, #flat, 2 do
    apply(unpack_fn(flat[i], flat[i + 1]), shadow_pfx, filt)
  end
  return { res[1], scanned }
end)
