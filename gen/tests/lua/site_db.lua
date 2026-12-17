-- 1. Permanent user identity
local u1 = call('iam_uid_add', 'alice')
local u2 = call('iam_uid_add', 'bob')
assert(dec64(u1) == 1 and dec64(u2) == 2)
local rows = call('iam_uid_get', u1)
assert(#rows == 1 and dec64(rows[1][1]) == 1 and rows[1][2] == 'alice')
assert(call('iam_uid_rename', u1, 'alice_v2') == true)
assert(call('iam_uid_rename', u64b(999), 'unused') == false)
local before = db.strings['s:audit_log']
db.strings['s:audit_log'] = '0'
assert(not pcall(call, 'iam_uid_rename', u1, 'failed'))
db.strings['s:audit_log'] = before
assert(call('iam_uid_get', u1)[1][2] == 'alice_v2')

local event = call('audit_log_by_uid', u1, '\0', u32b(10))[1]
assert(#event == 2 and event[1][5] == 'iam_uid_rename' and event[2][5] == 'iam_uid_add')
assert(dec64(call('audit_log_purge_before', string.rep('\255', 8), u64b(10))) == 3)

-- Malformed metadata must fail before the handler or event reservation.
local audit_seq = db.strings['s:audit_log']
assert(not pcall(call, 'iam_admin_set', u1, 'bad', u8b(1)))
assert(call('iam_admin_role', u1) == nil and db.strings['s:audit_log'] == audit_seq)

-- 2. admin CRUD & ordering (Super=2 first, then ascending uid)
call('iam_admin_set', u2, u64b(0), u8b(1))
call('iam_admin_set', u1, u2, u8b(2))
assert(string.byte(call('iam_admin_role', u1), 1) == 2)
local admins = call('iam_admin_li')
assert(#admins == 2 and dec64(admins[1][1]) == 1 and dec64(admins[2][1]) == 2)
assert(call('iam_admin_rm', u2) == true)

-- 3. agent u128 ON CONFLICT DO SELECT dedup (full 128-bit binary with high bits)
local h128 = '\255\254\1\2\3\4\5\6\7\8\9\10\11\12\13\14'
local a1 = call('iam_agent_intern', h128, 'Mozilla/5.0')
local a1_dup = call('iam_agent_intern', h128, 'Mozilla/5.0')
assert(a1 == a1_dup)
assert(call('iam_agent_get', a1) == 'Mozilla/5.0')
assert(call('iam_agent_id_by_hash', h128) == a1)

-- 4. device add & 32-byte token lookup
local tok1 = string.rep('\17', 32)
local d1 = call('iam_device_add', a1, tok1)
local d2 = call('iam_device_add', a1, string.rep('\18', 32))
local d_row = call('iam_device_by_token', tok1)
assert(#d_row == 1 and d_row[1][1] == d1 and d_row[1][2] == a1)
assert(call('iam_device_set_agent', d1, a1) == true)

-- 5. signed same-second switch via partial index + sign-out
local t1 = call('iam_signed_sign_in', d1, u1)
local t2 = call('iam_signed_sign_in', d1, u2)
assert(t2 > t1)
local original = redis.call
local scan_n = 0
redis.call = function(cmd, ...)
  assert(cmd == 'ZRANGE', 'INCLUDE must avoid primary lookups')
  scan_n = scan_n + 1
  return original(cmd, ...)
end
assert(call('iam_signed_cur_uid', d1) == u2)
assert(#call('iam_signed_uid_li', d1) == 2)
assert(#call('iam_signed_device_li', u1) == 1)
redis.call = original
assert(scan_n == 3)
local t3 = call('iam_signed_sign_in', d1, u1)
assert(t3 > t2 and call('iam_signed_cur_uid', d1) == u1)
call('iam_signed_sign_in', d2, u1)
assert(#call('iam_signed_device_li', u1) == 2)
assert(call('iam_signed_sign_out', d1, u1) == true)
assert(call('iam_signed_cur_uid', d1) == u2)
local hist = call('iam_signed_history_uid_li', d1)
assert(#hist == 1 and hist[1] == u1)
assert(dec64(call('iam_signed_sign_out_uid', u1)) == 1)
assert(dec64(call('iam_signed_sign_out_device', d1)) == 1)
assert(call('iam_signed_cur_uid', d1) == nil)

assert(dec64(call('iam_signed_sign_out_device', d1)) == 0)
assert(#call('audit_log_by_action', 'iam_signed_sign_out_device', '\0', u32b(10))[1] == 1)

-- 6. mail 3-CTE bind + conflict ownership guard + primary switch
local m1 = call('iam_mail_bind', u1, 'example.com', 'alice')
local m2 = call('iam_mail_bind', u1, 'example.com', 'backup')
assert(m1 ~= nil and m2 ~= nil and m1 ~= m2)
assert(call('iam_mail_uid_by_addr', 'example.com', 'alice') == u1)
assert(call('iam_mail_primary', u1)[1][1] == m2)
assert(call('iam_mail_set_primary', u1, m1) == true)
assert(call('iam_mail_primary', u1)[1][1] == m1)
assert(call('iam_mail_bind', u2, 'example.com', 'alice') == nil) -- MailTaken!
assert(call('iam_mail_unbind', u1, 'example.com', 'backup') == true)
assert(#call('iam_mail_li', u1) == 1)

-- 7. user_log CTE + 6 indexes + keyset cursor pagination + LIMIT <= 0 + batched purge_before
local max8 = string.rep('\255', 8)
local binds = call('audit_log_by_action', 'iam_mail_bind', '\0', u32b(10))[1]
assert(#binds == 2 and binds[1][10] == '\1' and binds[1][5] == 'iam_mail_bind')
assert(#call('audit_log_by_action', 'iam_device_add', '\0', u32b(10))[1] == 2)
assert(dec64(call('audit_log_purge_before', max8, u64b(100))) > 0)
local neg1 = max8
local ip4 = '\4\198\51\100\7'
local ip6 = '\16' .. string.rep('\1', 16)
local l1 = call('audit_log_add', u1, d1, 'sign_in', u64b(0), ip4, 'v1')
db.now_sec = db.now_sec + 1
local l2 = call('audit_log_add', u1, d2, 'grant_admin', u2, ip6, 'v2')
db.now_sec = db.now_sec + 1
local l3 = call('audit_log_add', u1, d1, 'sign_in', u64b(0), '', 'v3')

assert(#call('audit_log_by_uid', u1, '\0', u32b(0))[1] == 0)
assert(not pcall(call, 'audit_log_by_uid', u1, '\0', u32b(1001)))
local p1_res = call('audit_log_by_uid', u1, '\0', u32b(2))
local p1 = p1_res[1]
assert(#p1 == 2 and p1[1][1] == l3 and p1[2][1] == l2 and p1_res[2] ~= cjson.null)
local p2_res = call('audit_log_by_uid', u1, '\1', u32b(2), p1_res[2][1], p1_res[2][2])
local p2 = p2_res[1]
assert(#p2 == 1 and p2[1][1] == l1 and p2[1][8] == ip4 and p2[1][9] == 'v1' and p2_res[2] == cjson.null)
assert(p1[1][8] == cjson.null) -- NULL ip encoded cleanly as cjson.null in RESP3 row

local by_act = call('audit_log_by_action', 'sign_in', '\0', u32b(10))[1]
assert(#by_act == 2 and by_act[1][1] == l3 and by_act[2][1] == l1)
assert(#call('audit_log_by_action', 'no_such_action', '\0', u32b(10))[1] == 0)
assert(#call('audit_log_by_op', u2, '\0', u32b(10))[1] == 1)
assert(#call('audit_log_by_device', d1, '\0', u32b(10))[1] == 2)
assert(#call('audit_log_by_ip', ip6, '\0', u32b(10))[1] == 1)
assert(not pcall(call, 'audit_log_purge_before', max8, neg1))
assert(dec64(call('audit_log_purge_before', max8, u64b(2))) == 2)
assert(dec64(call('audit_log_purge_before', max8, u64b(10))) == 1)
assert(#call('audit_log_by_uid', u1, '\0', u32b(10))[1] == 0)

-- Same-timestamp tie-breaking in user_log_purge_before must purge earliest id first (ts ASC, id ASC).
local t1 = call('audit_log_add', u1, d1, 'sign_in', u64b(0), '', 'tie1')
local t2 = call('audit_log_add', u1, d1, 'sign_in', u64b(0), '', 'tie2')
assert(dec64(call('audit_log_purge_before', max8, u64b(1))) == 1)
local rem = call('audit_log_by_uid', u1, '\0', u32b(10))[1]
assert(#rem == 1 and rem[1][1] == t2, 'purge_before must evict earlier id first on timestamp tie')
assert(dec64(call('audit_log_purge_before', max8, u64b(10))) == 1)

-- 8. Device removal clears sessions but preserves user identities.
call('iam_signed_sign_in', d1, u1)
assert(call('iam_device_rm', d1) == true)
assert(call('iam_signed_cur_uid', d1) == nil)
call('iam_signed_sign_in', d2, u2)
assert(call('iam_signed_sign_out', d2, u2) == true) -- u2 now has historical ts = 0 signed row
assert(call('iam_device_rm', d2) == true)
local retained = call('audit_log_add', u1, d1, 'retained', u64b(0), '', 'event')
local history = call('audit_log_by_uid', u1, '\0', u32b(10))[1]
assert(#history == 2 and history[1][1] == retained and history[2][10] == '\1' and history[2][5] == 'iam_signed_sign_in')
assert(call('iam_uid_get', u1))
assert(call('iam_uid_get', u2))
local signed_rem = 0
for _ in pairs(db.hashes['t:iam_signed'] or {}) do signed_rem = signed_rem + 1 end
assert(signed_rem == 0, 'iam_device_rm must delete historical ts = 0 signed rows')

-- The independent monotonic timestamp must be checked before either insert CTE.
local uid, mail_id = u64b(99), u64b(123)
local high = string.rep('\255', 8)
db.hashes['t:iam_user_mail'][mail_id] = uid .. high
db.zsets['i:iam_user_mail_uid_ts_idx'][uid .. inv8(high) .. inv8(mail_id)] = 0
local host_seq, mail_seq = db.strings['s:iam_host'], db.strings['s:iam_mail']
local ok, err = pcall(call, 'iam_mail_bind', uid, 'overflow.test', 'user')
assert(not ok and err:find('out of range'))
assert(db.strings['s:iam_host'] == host_seq and db.strings['s:iam_mail'] == mail_seq)
assert(not db.hashes['u:iam_host_val_uidx']['overflow.test'])

-- Compare binary timestamps across the high bit without locale collation or float conversion.
do
  local period, origin, id = u32b(202612), u64b(8), u64b(1)
  local owner = call('iam_uid_add', 'owner')
  local pair = call('org_project_open', 'app', 'shop', owner, 'Shop')[1]
  local org, project = pair[1], pair[2]
  local binding = u64b(0)
  local function record(stamp, payer)
    return call('bill_record', period, project, origin, 'pg', id, payer, 'orders',
      u64b(stamp), h128, u64b(1), h128, u64b(0), binding)
  end
  assert(not record(1797000000000, org))
  binding = assert(call('org_project_bind', owner, org, project, origin, 'pg', id, u8b(1), u64b(0)))
  local pk = record(1797000000000, org)
  assert(pk and record(1798761600000, org) == pk)
  assert(not record(1797000000000, org))
  assert(not record(1798761600001, u64b(2)))
  local row = call('bill_get', period, origin, 'pg', id)[1]
  assert(row[1] == project and row[2] == org and row[4] == u64b(1798761600000) and row[5] == h128 and row[7] == h128)
  assert(row[8] == u64b(0) and row[9] == pk)
end
