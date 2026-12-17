use std::fmt::Write;

use ihash::HashSet;

use super::{
  count::emit_cnt_view_mut,
  table::{
    CseScope, collect_idx_op_li, emit_idx_key_fn, emit_tbl_unpack, idx_has_nullable_col,
    ukey_expr_inline, unique_val_expr, zkey_expr_with_cse,
  },
};
use crate::kv::{
  lua::usage::{BundleUsage, TableUsage},
  lua_rt::emit_preamble,
  plan::{CountViewDef, CountViewKind},
  schema::{Catalog, StorageSlot, TableDef},
};

struct OwnedTable<'a> {
  tbl: &'a TableDef,
  u_mask: u64,
  z_mask: u64,
  pk_scan: bool,
  usage: &'a TableUsage,
  cnt_views: Vec<&'a CountViewDef>,
}

/// Emit a temporary maintenance and migration Lua library (`site_db_mig` or `base0_mig`).
pub(crate) fn emit_mig_lua_lib(
  lib_name: &str,
  fn_pfx: &str,
  catalog: &Catalog,
  usage: &BundleUsage,
  exclude_tbl_set: &HashSet<&str>,
  exclude_view_set: &HashSet<&str>,
  exclude_usage: Option<&BundleUsage>,
) -> String {
  let owned = collect_owned_tables(
    catalog,
    usage,
    exclude_tbl_set,
    exclude_view_set,
    exclude_usage,
  );
  let mut body = String::with_capacity(8192);

  emit_lua_helpers(&mut body);
  emit_rewrite_lua_fn(&mut body, fn_pfx);
  emit_swap_clean_diff_lua_fns(&mut body, fn_pfx);

  // Capture one registry in the rebuild callback, independent of the Lua upvalue limit.
  body.push_str("local mig_table = {}\n");
  for ot in &owned {
    emit_owned_table_helpers(&mut body, ot);
  }

  emit_schema_keys_fn(&mut body, fn_pfx, &owned);
  emit_rebuild_step_fn(&mut body, fn_pfx, &owned);

  let mut out = String::with_capacity(body.len() + 2048);
  let _ = writeln!(out, "#!lua name={lib_name}");
  emit_preamble(&mut out, &body, false);
  out.push_str(&body);
  out
}

fn collect_owned_tables<'a>(
  catalog: &'a Catalog,
  usage: &'a BundleUsage,
  exclude_tbl_set: &HashSet<&str>,
  exclude_view_set: &HashSet<&str>,
  exclude_usage: Option<&BundleUsage>,
) -> Vec<OwnedTable<'a>> {
  let mut out = Vec::new();
  for tbl in catalog.table_map.values() {
    let tbl_usage = usage.table_usage(&tbl.name);
    if !tbl_usage.any() {
      continue;
    }
    let excl_u = if exclude_tbl_set.contains(tbl.name.as_str()) {
      exclude_usage.map(|u| u.table_usage(&tbl.name))
    } else {
      None
    };
    let (mut u_mask, mut z_mask) = (0u64, 0u64);
    for (pos, idx) in tbl.index_li.iter().enumerate() {
      if pos >= 64 {
        break;
      }
      let bit = 1u64 << pos;
      let self_u = idx.unique && tbl_usage.any();
      let self_z = tbl_usage.needs_zset(pos);
      if exclude_tbl_set.contains(tbl.name.as_str()) {
        if let Some(eu) = excl_u {
          if self_u && !(idx.unique && eu.any()) {
            u_mask |= bit;
          }
          if self_z && !eu.needs_zset(pos) {
            z_mask |= bit;
          }
        }
      } else {
        if self_u {
          u_mask |= bit;
        }
        if self_z {
          z_mask |= bit;
        }
      }
    }
    let pk_scan = if exclude_tbl_set.contains(tbl.name.as_str()) {
      excl_u.is_some_and(|eu| tbl_usage.pk_scan && !eu.pk_scan)
    } else {
      tbl_usage.pk_scan
    };
    let mut cnt_views = Vec::new();
    for &vidx in &tbl_usage.cnt_view_li {
      let view = &catalog.count_view_li[vidx];
      if exclude_view_set.contains(view.name.as_str()) {
        continue;
      }
      if matches!(view.kind, CountViewKind::TableTotal) || view.reuse_index_idx.is_some() {
        continue;
      }
      cnt_views.push(view);
    }
    if u_mask == 0 && z_mask == 0 && !pk_scan && cnt_views.is_empty() {
      continue;
    }
    out.push(OwnedTable {
      tbl,
      u_mask,
      z_mask,
      pk_scan,
      usage: tbl_usage,
      cnt_views,
    });
  }
  out
}

fn emit_lua_helpers(out: &mut String) {
  out.push_str(
    r#"local function mig_split_list(csv)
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

"#,
  );
}

fn emit_rewrite_lua_fn(out: &mut String, fn_pfx: &str) {
  let _ = writeln!(out, "reg_rw('{fn_pfx}_rewrite_step', function(keys, args)");
  out.push_str(
    r#"  local src_key, dst_key, cursor, batch, old_fixed_len, old_spec, new_spec =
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

"#,
  );
}

fn emit_swap_clean_diff_lua_fns(out: &mut String, fn_pfx: &str) {
  let _ = writeln!(out, "reg_rw('{fn_pfx}_swap_commit', function(keys, args)");
  out.push_str(
    r#"  local shadow_pfx = args[1] or '__mig_'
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

"#,
  );

  let _ = writeln!(out, "reg_rw('{fn_pfx}_clean_prefix', function(keys, args)");
  out.push_str(
    r#"  local pfx = args[1] or '__mig_'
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

"#,
  );

  let _ = writeln!(out, "reg_ro('{fn_pfx}_diff_key', function(keys, args)");
  out.push_str(
    r#"  local live_k, vfy_k, kind = args[1], args[2], args[3]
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

"#,
  );
}

fn emit_owned_table_helpers(out: &mut String, ot: &OwnedTable<'_>) {
  let tbl = ot.tbl;
  let fixed_li: Vec<_> = tbl
    .col_li
    .iter()
    .filter(|c| matches!(c.slot, StorageSlot::Fixed { .. }))
    .collect();
  let var_li: Vec<_> = tbl
    .col_li
    .iter()
    .filter(|c| matches!(c.slot, StorageSlot::Var { .. }))
    .collect();

  let _ = writeln!(
    out,
    "do\nlocal T_{} = {{ t = 't:{}', pk = '{}' }}\n",
    tbl.name, tbl.name, tbl.pk_col
  );
  emit_tbl_unpack(out, tbl, &fixed_li, &var_li);

  for (pos, idx) in tbl.index_li.iter().enumerate() {
    if pos < 64 && (ot.u_mask & (1u64 << pos)) != 0 && idx.unique && idx_has_nullable_col(tbl, idx)
    {
      emit_idx_key_fn(out, tbl, idx);
    }
  }

  let _ = writeln!(out, "function T_{}.apply(r, shadow_pfx, filt)", tbl.name);
  if ot.pk_scan {
    let _ = writeln!(
      out,
      "  if not filt or filt['__pk__'] then ZADD(shadow_pfx .. 'pk:{}', r.{}) end",
      tbl.name, tbl.pk_col
    );
  }
  let cse = CseScope::default();
  for item in collect_idx_op_li(tbl, ot.u_mask | ot.z_mask, ot.usage) {
    let bit = 1u64 << item.pos;
    let do_u = item.need_u && (ot.u_mask & bit) != 0;
    let do_z = item.need_z && (ot.z_mask & bit) != 0;
    if !do_u && !do_z {
      continue;
    }
    let _ = writeln!(out, "  if not filt or filt['{}'] then", item.idx.name);
    let inner_indent = if let Some(g) = &item.guard {
      let _ = writeln!(out, "    if {g} then");
      "      "
    } else {
      "    "
    };
    if do_u {
      let uval = unique_val_expr(tbl, item.idx, "r");
      if idx_has_nullable_col(tbl, item.idx) {
        let _ = writeln!(
          out,
          "{inner_indent}local uk = T_{}.uk_{}(r)",
          tbl.name, item.idx.name
        );
        let _ = writeln!(
          out,
          "{inner_indent}if uk ~= nil then\n{inner_indent}  local uk_key = shadow_pfx .. 'u:{}'\n{inner_indent}  local uval = {uval}\n{inner_indent}  local prev = HGET(uk_key, uk)\n{inner_indent}  if prev and prev ~= uval then error('unique violation on ' .. uk_key) end\n{inner_indent}  HSET(uk_key, uk, uval)\n{inner_indent}end",
          item.idx.name
        );
      } else {
        let uk_expr = ukey_expr_inline(tbl, item.idx, "r", &cse);
        let _ = writeln!(
          out,
          "{inner_indent}local uk_key = shadow_pfx .. 'u:{}'\n{inner_indent}local uk = {uk_expr}\n{inner_indent}local uval = {uval}\n{inner_indent}local prev = HGET(uk_key, uk)\n{inner_indent}if prev and prev ~= uval then error('unique violation on ' .. uk_key) end\n{inner_indent}HSET(uk_key, uk, uval)",
          item.idx.name
        );
      }
    }
    if do_z {
      let zk_expr = zkey_expr_with_cse(tbl, item.idx, "r", &cse);
      let _ = writeln!(
        out,
        "{inner_indent}ZADD(shadow_pfx .. 'i:{}', {zk_expr})",
        item.idx.name
      );
    }
    if item.guard.is_some() {
      out.push_str("    end\n");
    }
    out.push_str("  end\n");
  }
  for view in &ot.cnt_views {
    let _ = writeln!(out, "  if not filt or filt['{}'] then", view.name);
    emit_cnt_view_mut(out, tbl, view, Some("shadow_pfx"), true, "    ");
    out.push_str("  end\n");
  }
  out.push_str("end\n");
  let t = &tbl.name;
  if !ot.cnt_views.is_empty() {
    let _ = writeln!(out, "T_{t}.dedup = true");
  }
  let _ = writeln!(out, "mig_table['{t}'] = T_{t}\nend\n");
}

fn emit_schema_keys_fn(out: &mut String, fn_pfx: &str, owned: &[OwnedTable<'_>]) {
  let _ = writeln!(out, "reg_ro('{fn_pfx}_schema_keys', function(keys, args)");
  out.push_str("  return {\n");
  for ot in owned {
    let t = &ot.tbl.name;
    if ot.pk_scan {
      let _ = writeln!(out, "    {{ '{t}', '__pk__', 'z', 'pk:{t}' }},");
    }
    for item in collect_idx_op_li(ot.tbl, ot.u_mask | ot.z_mask, ot.usage) {
      let bit = 1u64 << item.pos;
      if item.need_u && (ot.u_mask & bit) != 0 {
        let _ = writeln!(
          out,
          "    {{ '{t}', '{}', 'h', 'u:{}' }},",
          item.idx.name, item.idx.name
        );
      }
      if item.need_z && (ot.z_mask & bit) != 0 {
        let _ = writeln!(
          out,
          "    {{ '{t}', '{}', 'z', 'i:{}' }},",
          item.idx.name, item.idx.name
        );
      }
    }
    for view in &ot.cnt_views {
      let vn = &view.name;
      match &view.kind {
        CountViewKind::TableTotal => unreachable!(),
        CountViewKind::GlobalFiltered => {
          let _ = writeln!(out, "    {{ '{t}', '{vn}', 'g', '{vn}' }},");
        }
        CountViewKind::GroupHash => {
          let _ = writeln!(out, "    {{ '{t}', '{vn}', 'h', 'c:{vn}' }},");
          if view.need_group_zset {
            let _ = writeln!(out, "    {{ '{t}', '{vn}', 'z', 'cg:{vn}' }},");
          }
        }
        CountViewKind::Range { .. } => {
          let _ = writeln!(out, "    {{ '{t}', '{vn}', 'z', 'cz:{vn}' }},");
        }
        CountViewKind::Distinct { .. } => {
          let _ = writeln!(out, "    {{ '{t}', '{vn}', 'h', 'cr:{vn}' }},");
          if view.key_col_li.is_empty() {
            let _ = writeln!(out, "    {{ '{t}', '{vn}', 'g', '{vn}' }},");
          } else {
            let _ = writeln!(out, "    {{ '{t}', '{vn}', 'h', 'c:{vn}' }},");
            if view.need_group_zset {
              let _ = writeln!(out, "    {{ '{t}', '{vn}', 'z', 'cg:{vn}' }},");
            }
          }
        }
      }
    }
  }
  out.push_str("  }\nend)\n\n");
}

fn emit_rebuild_step_fn(out: &mut String, fn_pfx: &str, owned: &[OwnedTable<'_>]) {
  let _ = writeln!(out, "reg_rw('{fn_pfx}_rebuild_step', function(keys, args)");
  out.push_str(
    r#"  local tbl_name, src_key, cursor, batch, shadow_pfx, filter_csv =
    args[1], args[2], args[3] or '0', tonumber(args[4]) or 256, args[5] or '', args[6] or ''
  local filt = mig_split_set(filter_csv)
  local res = redis.call('HSCAN', src_key, cursor, 'COUNT', batch)
  local flat = res[2]
  local scanned = #flat / 2
"#,
  );
  if owned.is_empty() {
    out.push_str("  return { res[1], 0 }\nend)\n\n");
    return;
  }
  out.push_str(
    r#"  local tbl = mig_table[tbl_name]
  if not tbl then error('unknown migration table: ' .. tostring(tbl_name)) end
  local unpack_fn, apply = tbl.unpack, tbl.apply
"#,
  );
  if owned.iter().any(|ot| !ot.cnt_views.is_empty()) {
    out.push_str(
      r#"  if tbl.dedup then
    local seen_k = shadow_pfx .. 'seen:' .. tbl_name
    local pk_li, batch_seen = {}, {}
    for start = 1, #flat, 2 * CHUNK do
      local n = 0
      for i = start, math.min(start + 2 * CHUNK - 1, #flat), 2 do
        n = n + 1
        pk_li[n] = flat[i]
      end
      local seen = redis.call('SMISMEMBER', seen_k, tunpack(pk_li, 1, n))
      local fresh = 0
      for i = 1, n do
        local pk = pk_li[i]
        if seen[i] == 0 and not batch_seen[pk] then
          batch_seen[pk] = true
          fresh = fresh + 1
          pk_li[fresh] = pk
          apply(unpack_fn(pk, flat[start + 2 * i - 1]), shadow_pfx, filt)
        end
      end
      if fresh > 0 and res[1] ~= '0' then
        redis.call('SADD', seen_k, tunpack(pk_li, 1, fresh))
      end
    end
    if res[1] == '0' then redis.call('DEL', seen_k) end
    return { res[1], scanned }
  end
"#,
    );
  }
  out.push_str(
    r#"  for i = 1, #flat, 2 do
    apply(unpack_fn(flat[i], flat[i + 1]), shadow_pfx, filt)
  end
  return { res[1], scanned }
end)
"#,
  );
}
