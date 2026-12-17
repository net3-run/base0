local NULL_VAL = {}
cjson = { null = NULL_VAL }

local db = {
  strings = {},
  hashes = {},
  zsets = {},
  now_sec = 1796700000,
}

local funcs = {}
local resp_ver = 2

redis = {
  setresp = function(v)
    assert(v == 3, 'Valkey harness enforces pure RESP3 (redis.setresp(3))')
    resp_ver = 3
  end,
  error_reply = function(msg)
    return { err = msg }
  end,
  register_function = function(arg1, arg2)
    if type(arg1) == 'table' then
      funcs[arg1.function_name] = arg1
    else
      funcs[arg1] = { function_name = arg1, callback = arg2, flags = {} }
    end
  end,
  call = function(cmd, ...)
    local a = { ... }
    if cmd == 'TIME' then
      return { tostring(db.now_sec), '0' }
    elseif cmd == 'INCR' then
      local k = a[1]
      local v = (db.strings[k] or 0) + 1
      db.strings[k] = v
      return v
    elseif cmd == 'HGET' then
      local h = db.hashes[a[1]]
      if not h then return nil end
      return h[a[2]]
    elseif cmd == 'HEXISTS' then
      local h = db.hashes[a[1]]
      if h and h[a[2]] ~= nil then return 1 end
      return 0
    elseif cmd == 'HMGET' then
      local h = db.hashes[a[1]]
      local out = {}
      for i = 2, #a do
        -- RESP3 maps missing HMGET fields to nil in Lua
        out[i - 1] = h and h[a[i]] or nil
      end
      return out
    elseif cmd == 'HSET' or cmd == 'HSETNX' then
      local h = db.hashes[a[1]]
      if not h then h = {}; db.hashes[a[1]] = h end
      if cmd == 'HSETNX' and h[a[2]] ~= nil then return 0 end
      local added = 0
      for i = 2, #a, 2 do
        if h[a[i]] == nil then added = added + 1 end
        h[a[i]] = a[i + 1]
      end
      return added
    elseif cmd == 'HDEL' then
      local h = db.hashes[a[1]]
      if not h then return 0 end
      local deleted = 0
      for i = 2, #a do
        if h[a[i]] ~= nil then
          h[a[i]] = nil
          deleted = deleted + 1
        end
      end
      return deleted
    elseif cmd == 'ZADD' then
      local z = db.zsets[a[1]]
      if not z then z = {}; db.zsets[a[1]] = z end
      local added = 0
      for i = 2, #a, 2 do
        if z[a[i + 1]] == nil then added = added + 1 end
        z[a[i + 1]] = a[i]
      end
      return added
    elseif cmd == 'ZREM' then
      local z = db.zsets[a[1]]
      if not z then return 0 end
      local deleted = 0
      for i = 2, #a do
        if z[a[i]] ~= nil then
          z[a[i]] = nil
          deleted = deleted + 1
        end
      end
      return deleted
    elseif cmd == 'HLEN' then
      local h = db.hashes[a[1]]
      if not h then return 0 end
      local n = 0
      for _ in pairs(h) do n = n + 1 end
      return n
    elseif cmd == 'HINCRBY' then
      local h = db.hashes[a[1]]
      if not h then h = {}; db.hashes[a[1]] = h end
      local nv = (tonumber(h[a[2]]) or 0) + tonumber(a[3])
      h[a[2]] = tostring(nv)
      return nv
    elseif cmd == 'HGETALL' then
      local h = db.hashes[a[1]]
      local copy = {}
      if h then
        for k, v in pairs(h) do copy[k] = v end
      end
      return { map = copy }
    elseif cmd == 'ZLEXCOUNT' then
      return #redis.call('ZRANGE', a[1], a[2], a[3], 'BYLEX')
    elseif cmd == 'ZRANK' or cmd == 'ZREVRANK' then
      local z = db.zsets[a[1]]
      if not z or z[a[2]] == nil then return nil end
      local list = {}
      for m, _ in pairs(z) do list[#list + 1] = m end
      table.sort(list)
      if cmd == 'ZREVRANK' then
        local n = #list
        for i = 1, math.floor(n / 2) do
          list[i], list[n - i + 1] = list[n - i + 1], list[i]
        end
      end
      for i = 1, #list do
        if list[i] == a[2] then return i - 1 end
      end
      return nil
    elseif cmd == 'ZRANGE' then
      local z = db.zsets[a[1]]
      if not z then return {} end
      if a[4] == 'BYLEX' then
        local min_s, max_s = a[2], a[3]
        local is_rev = (a[5] == 'REV')
        if is_rev then
          min_s, max_s = a[3], a[2]
        end
        local list = {}
        for m, _ in pairs(z) do
          local ok_min = (min_s == '-')
            or (min_s:sub(1, 1) == '[' and m >= min_s:sub(2))
            or (min_s:sub(1, 1) == '(' and m > min_s:sub(2))
          local ok_max = (max_s == '+')
            or (max_s:sub(1, 1) == '[' and m <= max_s:sub(2))
            or (max_s:sub(1, 1) == '(' and m < max_s:sub(2))
          if ok_min and ok_max then
            list[#list + 1] = m
          end
        end
        table.sort(list)
        local lim_idx = 5
        if is_rev then
          lim_idx = 6
          local n = #list
          for i = 1, math.floor(n / 2) do
            list[i], list[n - i + 1] = list[n - i + 1], list[i]
          end
        end
        if a[lim_idx] == 'LIMIT' then
          local off = tonumber(a[lim_idx + 1])
          local cnt = tonumber(a[lim_idx + 2])
          local last = (cnt < 0) and #list or math.min(#list, off + cnt)
          local out = {}
          for i = off + 1, last do
            out[#out + 1] = list[i]
          end
          return out
        end
        return list
      end
      local list = {}
      for m, _ in pairs(z) do list[#list + 1] = m end
      table.sort(list)
      local n = #list
      if a[4] == 'REV' then
        for i = 1, math.floor(n / 2) do
          list[i], list[n - i + 1] = list[n - i + 1], list[i]
        end
      end
      local s = tonumber(a[2])
      local e = tonumber(a[3])
      if s < 0 then s = n + s end
      if e < 0 then e = n + e end
      if s < 0 then s = 0 end
      if e >= n then e = n - 1 end
      if s > e or s >= n then return {} end
      local out = {}
      for i = s + 1, e + 1 do
        out[#out + 1] = list[i]
      end
      return out
    else
      error('unsupported redis command: ' .. tostring(cmd))
    end
  end
}

local function call(name, ...)
  local spec = funcs[name]
  assert(spec, 'missing function ' .. name)
  resp_ver = 2
  local res = spec.callback({}, { ... })
  assert(resp_ver == 3, name .. ' did not switch to RESP3')
  return res
end

local function u8b(v) return string.char(v) end
local function u32b(n)
  local b = {}
  for i = 4, 1, -1 do
    b[i] = n % 256
    n = (n - b[i]) / 256
  end
  return string.char((table.unpack or unpack)(b))
end
local function u64b(n)
  local b = {}
  for i = 8, 1, -1 do
    b[i] = n % 256
    n = (n - b[i]) / 256
  end
  return string.char((table.unpack or unpack)(b))
end
local function dec64(s)
  local b = { string.byte(s, 1, 8) }
  local n = 0
  for i = 1, 8 do n = n * 256 + b[i] end
  return n
end

-- Load compiled library code inside a Valkey-9-like registration sandbox
local _vk_loading = true
local _vk_reg_redis = {
  register_function = redis.register_function,
}
local _ENV = setmetatable({}, {
  __index = function(_, k)
    if _vk_loading then
      if k == 'redis' then return _vk_reg_redis end
      error("Valkey load sandbox forbids global '" .. tostring(k) .. "'")
    end
    return _G[k]
  end,
  __newindex = function(_, k)
    error("Valkey load sandbox forbids setting global '" .. tostring(k) .. "'")
  end,
})
__COMPILED_LUA__
_vk_loading = false
