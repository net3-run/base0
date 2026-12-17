-- HSCAN can repeat a row within a page and across cursors.
local first = {u64b(1), u8b(1), u64b(1), u8b(1), u64b(2), u8b(0)}
local last = {}
for i = 1, CHUNK do
  last[2 * i - 1] = u64b(i)
  last[2 * i] = u8b(i == 2 and 0 or 1)
end
-- Repeat a fresh row at the chunk boundary on the final page.
for _, id in ipairs({3, CHUNK + 1}) do
  last[#last + 1] = u64b(id)
  last[#last + 1] = u8b(1)
end

local db_call = redis.call
redis.call = function(cmd, key, ...)
  if cmd == 'HSCAN' then
    local cursor = ...
    if cursor == '0' then return {'7', first} end
    assert(cursor == '7')
    return {'0', last}
  elseif cmd == 'SMISMEMBER' then
    local member = {}
    for i, pk in ipairs({...}) do member[i] = db_call('HEXISTS', key, pk) end
    return member
  elseif cmd == 'SADD' then
    for _, pk in ipairs({...}) do db_call('HSET', key, pk, '1') end
  elseif cmd == 'DEL' then
    db.hashes[key] = nil
  else
    return db_call(cmd, key, ...)
  end
end

local field = call('item_mig_schema_keys')[1][2]
local function step(cursor, expected)
  local result = call('item_mig_rebuild_step', 'item', 't:item', cursor, '256', 'shadow:')
  assert(tonumber(db_call('HGET', 'shadow:c:g', field)) == expected)
  return result
end
local page = step('0', 1)
assert(page[1] == '7' and page[2] == #first / 2)
assert(db_call('HLEN', 'shadow:seen:item') == 2)
page = step(page[1], CHUNK)
assert(page[1] == '0' and page[2] == #last / 2)
assert(not db.hashes['shadow:seen:item'])
