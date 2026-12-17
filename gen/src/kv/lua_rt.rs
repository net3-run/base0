use std::{fmt::Write, mem::take, str::from_utf8, sync::LazyLock};

use ihash::{HashMap, HashMapExt};

const LUA_RT_SRC: &str = include_str!("lua_rt.lua");
const RT_TAG: &str = "-- @rt ";
const PKZ_TAG: &str = "-- @pkz ";
const RTINIT_TAG: &str = "-- @rtinit ";

struct RtItem {
  dep_idx_li: Vec<usize>,
  code: String,
  pkz_code: Option<String>,
  rtinit_code: Option<String>,
}

struct RtRegistry {
  item_li: Vec<RtItem>,
  idx_by_name: HashMap<&'static str, usize>,
  zdel_batch_idx: usize,
  zrem_m_idx: usize,
  reg_ro_idx: usize,
  null_idx: usize,
  inv_map_idx: usize,
  floor_idx: usize,
  pack_init_idx: usize,
  tconcat_idx: usize,
  tunpack_idx: usize,
  rt_init_mask: u128,
}

static REGISTRY: LazyLock<RtRegistry> = LazyLock::new(RtRegistry::parse);

impl RtRegistry {
  fn parse() -> Self {
    struct RawItem {
      name: &'static str,
      dep_li: Vec<&'static str>,
      code: String,
    }

    let mut raw_li: Vec<RawItem> = Vec::new();
    let mut cur_name: Option<&'static str> = None;
    let mut cur_dep_li: Vec<&'static str> = Vec::new();
    let mut cur_code = String::new();

    for line in LUA_RT_SRC.lines() {
      if let Some(rest) = line.strip_prefix(RT_TAG) {
        if let Some(name) = cur_name.take() {
          raw_li.push(RawItem {
            name,
            dep_li: take(&mut cur_dep_li),
            code: cur_code.trim_end().to_owned(),
          });
          cur_code.clear();
        }
        let mut part_li = rest.split_whitespace();
        let name = part_li
          .next()
          .expect("lua_rt.lua @rt marker missing item name");
        cur_name = Some(name);
        cur_dep_li = part_li.collect();
      } else if cur_name.is_some() {
        if !cur_code.is_empty() {
          cur_code.push('\n');
        }
        cur_code.push_str(line);
      }
    }
    if let Some(name) = cur_name.take() {
      raw_li.push(RawItem {
        name,
        dep_li: cur_dep_li,
        code: cur_code.trim_end().to_owned(),
      });
    }

    assert!(
      raw_li.len() <= 128,
      "lua_rt items ({}) exceed 128-bit dependency mask limit",
      raw_li.len()
    );

    let mut raw_idx_map = HashMap::with_capacity(raw_li.len());
    for (idx, item) in raw_li.iter().enumerate() {
      let prev = raw_idx_map.insert(item.name, idx);
      assert!(prev.is_none(), "duplicate lua_rt item: {}", item.name);
    }

    // Validate all declared dependencies exist and sit strictly earlier in topological file order.
    let mut item_li = Vec::with_capacity(raw_li.len());
    for (idx, raw) in raw_li.into_iter().enumerate() {
      let mut dep_idx_li = Vec::with_capacity(raw.dep_li.len());
      for dep in raw.dep_li {
        let &d_idx = raw_idx_map
          .get(dep)
          .unwrap_or_else(|| panic!("unknown lua_rt dep {dep:?} on item {}", raw.name));
        assert!(
          d_idx < idx,
          "lua_rt dependency {dep} (#{d_idx}) must appear before {} (#{idx})",
          raw.name
        );
        dep_idx_li.push(d_idx);
      }

      let code = strip_rt_tag(&raw.code, false, false);
      let pkz_code = raw
        .code
        .contains(PKZ_TAG)
        .then(|| strip_rt_tag(&raw.code, true, false));
      let rtinit_code = raw
        .code
        .contains(RTINIT_TAG)
        .then(|| strip_rt_tag(&raw.code, false, true));

      item_li.push(RtItem {
        dep_idx_li,
        code,
        pkz_code,
        rtinit_code,
      });
    }

    let req = |name: &str| -> usize {
      *raw_idx_map
        .get(name)
        .unwrap_or_else(|| panic!("missing required lua_rt item: {name}"))
    };

    let null_idx = req("NULL");
    let inv_map_idx = req("INV_MAP");
    let floor_idx = req("floor");
    let pack_init_idx = req("pack_init");
    let tconcat_idx = req("tconcat");
    let tunpack_idx = req("tunpack");
    let rt_init_mask = (1u128 << null_idx)
      | (1u128 << inv_map_idx)
      | (1u128 << floor_idx)
      | (1u128 << pack_init_idx)
      | (1u128 << tconcat_idx)
      | (1u128 << tunpack_idx);

    Self {
      zdel_batch_idx: req("zdel_batch"),
      zrem_m_idx: req("ZREM_M"),
      reg_ro_idx: req("reg_ro"),
      null_idx,
      inv_map_idx,
      floor_idx,
      pack_init_idx,
      tconcat_idx,
      tunpack_idx,
      rt_init_mask,
      item_li,
      idx_by_name: raw_idx_map,
    }
  }
}

fn strip_rt_tag(code: &str, include_pkz: bool, include_rtinit: bool) -> String {
  let mut out = String::with_capacity(code.len());
  for line in code.lines() {
    let active = if let Some(rest) = line.strip_prefix(PKZ_TAG) {
      if include_pkz { Some(rest) } else { None }
    } else if let Some(rest) = line.strip_prefix(RTINIT_TAG) {
      if include_rtinit { Some(rest) } else { None }
    } else {
      Some(line)
    };
    if let Some(s) = active {
      if !out.is_empty() {
        out.push('\n');
      }
      out.push_str(s);
    }
  }
  out
}

fn emit_rt_init(out: &mut String, reg: &RtRegistry, mask: u128) {
  out.push_str("local _rt = false\nlocal function _rt_init()\n  _rt = true\n");
  if (mask & (1u128 << reg.null_idx)) != 0 {
    out.push_str("  NULL = cjson.null\n");
  }
  if (mask & (1u128 << reg.inv_map_idx)) != 0 {
    out.push_str("  INV_MAP = {}\n  for i = 0, 255 do INV_MAP[schar(i)] = schar(255 - i) end\n");
  }
  if (mask & (1u128 << reg.floor_idx)) != 0 {
    out.push_str("  floor = math.floor\n");
  }
  if (mask & (1u128 << reg.pack_init_idx)) != 0 {
    out.push_str("  if struct then\n    spack = struct.pack\n    sunpack = struct.unpack\n  else\n    spack = string.pack\n    sunpack = string.unpack\n  end\n");
  }
  if (mask & (1u128 << reg.tconcat_idx)) != 0 {
    out.push_str("  tconcat = table.concat\n");
  }
  if (mask & (1u128 << reg.tunpack_idx)) != 0 {
    out.push_str("  tunpack = table.unpack or unpack\n");
  }
  out.push_str("end\n");
}

/// Emit only the runtime constants, Redis command wrappers, and helper functions
/// transitively referenced by `body`, preserving Valkey 9 Lua 5.1 sandbox safety.
pub(crate) fn emit_preamble(out: &mut String, body: &str, has_pk_scan: bool) {
  let reg = &*REGISTRY;
  let mut mask = scan_body_rt_mask(reg, body);

  for idx in (0..reg.item_li.len()).rev() {
    if (mask & (1u128 << idx)) == 0 {
      continue;
    }
    for &d_idx in &reg.item_li[idx].dep_idx_li {
      mask |= 1u128 << d_idx;
    }
    if has_pk_scan && idx == reg.zdel_batch_idx {
      mask |= 1u128 << reg.zrem_m_idx;
    }
  }

  let need_rt_init = (mask & reg.rt_init_mask) != 0;

  for (idx, item) in reg.item_li.iter().enumerate() {
    if idx == reg.reg_ro_idx && need_rt_init {
      emit_rt_init(out, reg, mask);
    }
    if (mask & (1u128 << idx)) == 0 {
      continue;
    }
    if has_pk_scan && let Some(pkz) = &item.pkz_code {
      let _ = writeln!(out, "{pkz}");
    } else if need_rt_init && let Some(rt) = &item.rtinit_code {
      let _ = writeln!(out, "{rt}");
    } else if !item.code.is_empty() {
      let _ = writeln!(out, "{}", item.code);
    }
  }
  if mask != 0 {
    out.push('\n');
  }
}

fn scan_body_rt_mask(reg: &RtRegistry, body: &str) -> u128 {
  let byte_li = body.as_bytes();
  let mut i = 0usize;
  let mut mask = 0u128;
  let mut prev_non_ws = b'\0';

  while i < byte_li.len() {
    let b = byte_li[i];
    if b == b'\'' || b == b'"' {
      let quote = b;
      i += 1;
      while i < byte_li.len() {
        if byte_li[i] == b'\\' && i + 1 < byte_li.len() {
          i += 2;
        } else if byte_li[i] == quote {
          i += 1;
          break;
        } else {
          i += 1;
        }
      }
      prev_non_ws = quote;
      continue;
    }
    if b == b'-' && i + 1 < byte_li.len() && byte_li[i + 1] == b'-' {
      i += 2;
      while i < byte_li.len() && byte_li[i] != b'\n' {
        i += 1;
      }
      prev_non_ws = b'\n';
      continue;
    }
    if b.is_ascii_alphabetic() || b == b'_' {
      let start = i;
      i += 1;
      while i < byte_li.len() && (byte_li[i].is_ascii_alphanumeric() || byte_li[i] == b'_') {
        i += 1;
      }
      // Skip field accesses (`tbl.col`) and table-constructor key labels (`{ col = ... }`).
      let mut look = i;
      while look < byte_li.len() && byte_li[look].is_ascii_whitespace() {
        look += 1;
      }
      let is_table_key =
        look < byte_li.len() && byte_li[look] == b'=' && byte_li.get(look + 1) != Some(&b'=');

      if prev_non_ws != b'.'
        && !is_table_key
        && let Ok(ident) = from_utf8(&byte_li[start..i])
        && let Some(&idx) = reg.idx_by_name.get(ident)
      {
        mask |= 1u128 << idx;
      }
      prev_non_ws = b'a';
      continue;
    }
    if b == b'.' && i + 1 < byte_li.len() && byte_li[i + 1] == b'.' {
      prev_non_ws = b'+';
      i += 2;
      continue;
    }
    if !b.is_ascii_whitespace() {
      prev_non_ws = b;
    }
    i += 1;
  }
  mask
}
