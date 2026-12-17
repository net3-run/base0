use std::collections::BTreeMap;

use ihash::{HashSet, HashSetExt};

use crate::{
  Error, Result,
  kv::plan::CountViewDef,
  span::Span,
  sql::{
    ast::{BinOp, Expr, IndexDecl, SqlType, TableDecl},
    parse::ParsedBundle,
  },
};

/// Binary storage placement for a table column inside `t:<table>`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum StorageSlot {
  /// Primary key stored as the 8-byte big-endian Hash field name (not duplicated in the value).
  Pk,
  /// Fixed-width non-null column packed at 1-based byte range `[off .. off + len]` inside row header.
  Fixed { off: usize, len: usize },
  /// Variable-length or nullable column appended sequentially after the fixed header.
  Var { idx: usize, nullable: bool },
}

/// Bound column metadata on a [`TableDef`].
#[derive(Debug, Clone)]
pub struct ColDef {
  pub name: String,
  pub ty: SqlType,
  pub not_null: bool,
  pub primary_key: bool,
  pub default: Option<Expr>,
  pub slot: StorageSlot,
}

/// Supported partial-index predicate forms enforced at both write and query compile time.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum PartialPred {
  GtZero(String),
  EqZero(String),
  NotNull(String),
}

/// Byte range in a ZSet member. A negative offset counts from the end.
#[derive(Debug, Clone, Copy)]
pub struct MemberSlice {
  pub offset: isize,
  pub width: isize,
  pub desc: bool,
  pub signed: bool,
}

/// Ordered key column inside an [`IndexDef`].
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct IndexKey {
  pub name: String,
  pub asc: bool,
  pub nulls_first: bool,
}

/// Bound index definition attached to a [`TableDef`].
#[derive(Debug, Clone)]
pub struct IndexDef {
  pub name: String,
  pub unique: bool,
  /// Ordered index key columns.
  pub key_li: Vec<IndexKey>,
  /// Raw, fixed-width values following the unique member identity in `i:<idx>`.
  pub include_li: Vec<String>,
  /// Original PG `INCLUDE (...)` column list preserved before KV payload pruning.
  pub ddl_include_li: Vec<String>,
  /// Raw, fixed-width values appended after PK in `u:<idx>`.
  pub u_include_li: Vec<String>,
  pub partial: Option<PartialPred>,
  pub append_pk: bool,
  slice_li: Vec<Option<MemberSlice>>,
  u_slice_li: Vec<Option<MemberSlice>>,
}

impl IndexDef {
  #[inline]
  pub fn member(&self, tbl: &TableDef, name: &str) -> Option<MemberSlice> {
    let pos = tbl.col_li.iter().position(|c| c.name == name)?;
    self.slice_li[pos]
  }

  #[inline]
  pub fn u_member(&self, tbl: &TableDef, name: &str) -> Option<MemberSlice> {
    let pos = tbl.col_li.iter().position(|c| c.name == name)?;
    self.u_slice_li[pos]
  }

  // Derive both addressable ends for ZSet members and offsets for unique Hash payloads.
  pub fn layout(&mut self, col_li: &[ColDef], pk: &str) {
    self.slice_li.clear();
    self.slice_li.resize(col_li.len(), None);
    self.u_slice_li.clear();
    self.u_slice_li.resize(col_li.len(), None);
    let pos = |name: &str| {
      col_li
        .iter()
        .position(|c| c.name == name)
        .expect("validated index column")
    };
    let fixed = |i: usize| {
      col_li[i]
        .ty
        .fixed_size()
        .filter(|_| col_li[i].not_null)
        .map(|w| isize::try_from(w).expect("fixed width"))
    };
    let mut head = 1;
    for k in &self.key_li {
      let i = pos(&k.name);
      let Some(width) = fixed(i) else { break };
      self.slice_li[i] = Some(MemberSlice {
        offset: head,
        width,
        desc: !k.asc,
        signed: col_li[i].ty.signed(),
      });
      head += width;
    }
    let mut tail = 0;
    for name in self.include_li.iter().rev() {
      let i = pos(name);
      let width = fixed(i).expect("fixed INCLUDE");
      tail -= width;
      self.slice_li[i] = Some(MemberSlice {
        offset: tail,
        width,
        desc: false,
        signed: false,
      });
    }
    let pk_pos = pos(pk);
    self.append_pk = self.slice_li[pk_pos].is_none()
      && !self
        .key_li
        .iter()
        .rev()
        .take_while(|k| fixed(pos(&k.name)).is_some())
        .any(|k| k.name == pk);
    if self.append_pk {
      tail -= 8;
      self.slice_li[pk_pos] = Some(MemberSlice {
        offset: tail,
        width: 8,
        desc: false,
        signed: false,
      });
    }
    for k in self.key_li.iter().rev() {
      let i = pos(&k.name);
      let Some(width) = fixed(i) else { break };
      if self.slice_li[i].is_some() {
        break;
      }
      tail -= width;
      self.slice_li[i] = Some(MemberSlice {
        offset: tail,
        width,
        desc: !k.asc,
        signed: col_li[i].ty.signed(),
      });
    }

    if self.unique {
      self.u_slice_li[pk_pos] = Some(MemberSlice {
        offset: 1,
        width: 8,
        desc: false,
        signed: false,
      });
      let mut u_head = 9;
      for name in &self.u_include_li {
        let i = pos(name);
        let width = fixed(i).expect("fixed unique INCLUDE");
        self.u_slice_li[i] = Some(MemberSlice {
          offset: u_head,
          width,
          desc: false,
          signed: false,
        });
        u_head += width;
      }
    }
  }
}

/// Bound table definition including deterministic binary row layout and indexes.
#[derive(Debug, Clone)]
pub struct TableDef {
  pub permanent: bool,
  pub name: String,
  pub pk_col: String,
  pub col_li: Vec<ColDef>,
  pub fixed_len: usize,
  pub index_li: Vec<IndexDef>,
}

impl TableDef {
  #[inline]
  pub fn col(&self, name: &str) -> Option<&ColDef> {
    self.col_li.iter().find(|c| c.name == name)
  }
}

/// Validated database schema catalog shared across all compiled functions.
#[derive(Debug, Default, Clone)]
pub struct Catalog {
  pub table_map: BTreeMap<String, TableDef>,
  pub count_view_li: Vec<CountViewDef>,
}

impl Catalog {
  /// Build a schema catalog from parsed DDL tables and indexes.
  pub fn build(bundle: &ParsedBundle) -> Result<Self> {
    let mut table_map = BTreeMap::new();
    for tbl in &bundle.table_li {
      if table_map.contains_key(&tbl.name) {
        return Err(Error::plan(
          &tbl.file,
          tbl.span,
          format!("duplicate table declaration: {}", tbl.name),
        ));
      }
      let def = build_table_def(tbl)?;
      table_map.insert(def.name.clone(), def);
    }

    let mut seen_idx = HashSet::new();
    for idx in &bundle.index_li {
      if table_map.contains_key(&idx.name) || !seen_idx.insert(idx.name.as_str()) {
        return Err(Error::plan(
          &idx.file,
          idx.span,
          format!("duplicate index declaration: {}", idx.name),
        ));
      }
      let Some(tbl) = table_map.get_mut(&idx.table) else {
        return Err(Error::plan(
          &idx.file,
          idx.span,
          format!("index {} references unknown table {}", idx.name, idx.table),
        ));
      };
      let def = build_index_def(tbl, idx)?;
      if tbl.index_li.len() >= 64 {
        return Err(Error::plan(
          &idx.file,
          idx.span,
          format!("table {} exceeds maximum 64 indexes", tbl.name),
        ));
      }
      tbl.index_li.push(def);
    }

    Ok(Self {
      table_map,
      count_view_li: Vec::new(),
    })
  }

  #[inline]
  pub fn table(&self, name: &str) -> Option<&TableDef> {
    self.table_map.get(name)
  }
}

fn build_table_def(tbl: &TableDecl) -> Result<TableDef> {
  let file = tbl.file.as_str();
  let mut pk_col = None;
  let mut fixed_len = 0usize;
  let mut var_cnt = 0usize;
  let mut col_li = Vec::with_capacity(tbl.col_li.len());

  for col in &tbl.col_li {
    if col.primary_key {
      if pk_col.is_some() {
        return Err(Error::plan(
          file,
          col.span,
          "multiple primary keys are not supported",
        ));
      }
      if col.ty != SqlType::U64 {
        return Err(Error::plan(file, col.span, "primary key must be u64"));
      }
      pk_col = Some(col.name.clone());
      col_li.push(ColDef {
        name: col.name.clone(),
        ty: col.ty,
        not_null: true,
        primary_key: true,
        default: col.default.clone(),
        slot: StorageSlot::Pk,
      });
      continue;
    }

    let slot = if col.not_null
      && let Some(width) = col.ty.fixed_size()
    {
      // Lua string slicing is 1-based (`off = 1` for the first fixed column).
      let off = fixed_len + 1;
      fixed_len += width;
      StorageSlot::Fixed { off, len: width }
    } else {
      let idx = var_cnt;
      var_cnt += 1;
      StorageSlot::Var {
        idx,
        nullable: !col.not_null,
      }
    };

    col_li.push(ColDef {
      name: col.name.clone(),
      ty: col.ty,
      not_null: col.not_null,
      primary_key: false,
      default: col.default.clone(),
      slot,
    });
  }

  let Some(pk_col) = pk_col else {
    return Err(Error::plan(
      file,
      tbl.span,
      format!("table {} must declare a PRIMARY KEY", tbl.name),
    ));
  };

  Ok(TableDef {
    permanent: tbl.permanent,
    name: tbl.name.clone(),
    pk_col,
    col_li,
    fixed_len,
    index_li: Vec::new(),
  })
}

fn build_index_def(tbl: &TableDef, idx: &IndexDecl) -> Result<IndexDef> {
  let file = idx.file.as_str();
  let mut key_li = Vec::with_capacity(idx.key_li.len());
  for k in &idx.key_li {
    if tbl.col(&k.name).is_none() {
      return Err(Error::plan(
        file,
        idx.span,
        format!(
          "index {} references unknown column {}.{}",
          idx.name, tbl.name, k.name
        ),
      ));
    }
    key_li.push(IndexKey {
      name: k.name.clone(),
      asc: k.asc,
      nulls_first: k.nulls_first,
    });
  }

  let mut ddl_include_li = Vec::new();
  let mut include_li = Vec::new();
  for inc in &idx.include_li {
    let Some(col) = tbl.col(inc) else {
      return Err(Error::plan(
        file,
        idx.span,
        format!(
          "index {} INCLUDE unknown column {}.{}",
          idx.name, tbl.name, inc
        ),
      ));
    };
    if !ddl_include_li.contains(inc) {
      ddl_include_li.push(inc.clone());
    }
    if col.not_null
      && col.ty.fixed_size().is_some()
      && inc != &tbl.pk_col
      && !key_li.iter().any(|k| k.name == *inc)
      && !include_li.contains(inc)
    {
      include_li.push(inc.clone());
    }
  }

  let partial = match &idx.where_pred {
    Some(pred) => Some(parse_partial_pred(file, tbl, idx.span, pred)?),
    None => None,
  };

  let u_include_li = if idx.unique {
    include_li.clone()
  } else {
    Vec::new()
  };

  let mut index = IndexDef {
    name: idx.name.clone(),
    unique: idx.unique,
    key_li,
    include_li,
    ddl_include_li,
    u_include_li,
    partial,
    append_pk: false,
    slice_li: Vec::new(),
    u_slice_li: Vec::new(),
  };
  index.layout(&tbl.col_li, &tbl.pk_col);
  Ok(index)
}

fn parse_partial_pred(file: &str, tbl: &TableDef, span: Span, expr: &Expr) -> Result<PartialPred> {
  match expr {
    Expr::IsNull {
      expr: inner,
      negated: true,
    } => {
      if let Expr::Col { name, .. } = inner.as_ref()
        && tbl.col(name).is_some()
      {
        return Ok(PartialPred::NotNull(name.clone()));
      }
    }
    Expr::Binary {
      op: BinOp::Gt | BinOp::Lt | BinOp::Eq,
      lhs,
      rhs,
    } => {
      let Expr::Binary { op, .. } = expr else {
        unreachable!();
      };
      if rhs.is_zero()
        && let Expr::Col { name, .. } = lhs.as_ref()
        && tbl.col(name).is_some()
      {
        return match *op {
          BinOp::Gt => Ok(PartialPred::GtZero(name.clone())),
          BinOp::Eq => Ok(PartialPred::EqZero(name.clone())),
          BinOp::Lt => Err(Error::plan(
            file,
            span,
            "unsupported partial index WHERE predicate (only `col > 0`, `col = 0`, and `col IS NOT NULL` are supported)",
          )),
          _ => unreachable!(),
        };
      }
      if (*op == BinOp::Eq || *op == BinOp::Lt)
        && lhs.is_zero()
        && let Expr::Col { name, .. } = rhs.as_ref()
        && tbl.col(name).is_some()
      {
        return Ok(if *op == BinOp::Lt {
          PartialPred::GtZero(name.clone())
        } else {
          PartialPred::EqZero(name.clone())
        });
      }
    }
    _ => {}
  }
  Err(Error::plan(
    file,
    span,
    "unsupported partial index WHERE predicate (only `col > 0`, `col = 0`, and `col IS NOT NULL` are supported)",
  ))
}
