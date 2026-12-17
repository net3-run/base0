use std::{collections::BTreeMap, fmt::Write};

use ihash::{HashMap, HashMapExt};

use crate::{
  kv::{
    plan::{
      BoundConflict, BoundInsert, BoundInsertSource, BoundStmt, CountQueryPlan, FnPlan,
      StreamKeyCol, StreamPlan,
    },
    rust::{KvConstSpec, emit_kv_const_body},
    schema::Catalog,
  },
  module::RustPluginCfg,
  sql::ast::{ConflictAction, Expr, FnParam, FnRet, SqlType},
};

const HEADER: &str = "// DON'T EDIT , GEN BY base0_gen\n\n";
// Keep paged rows readable inside Future<Result<Page<Row, Cursor>, Err>>.
const ROW_ALIAS_MIN_LEN: usize = 3;

#[derive(Clone, Copy)]
enum StreamRowKind<'a> {
  SetOf(SqlType),
  Table(&'a [FnParam]),
}

#[derive(Clone, Copy)]
enum FnShape<'a> {
  Void,
  Scalar {
    ty: SqlType,
    nullable: bool,
  },
  SetOf(SqlType),
  Table {
    col_li: &'a [FnParam],
    singleton: bool,
  },
  Stream {
    row: StreamRowKind<'a>,
    stream: &'a StreamPlan,
  },
}

fn classify_shape<'a>(catalog: &Catalog, plan: &'a FnPlan) -> FnShape<'a> {
  if let Some(stream) = &plan.stream {
    let row = match &plan.ret {
      FnRet::SetOf(ty) => StreamRowKind::SetOf(*ty),
      FnRet::Table(col_li) => StreamRowKind::Table(col_li),
      _ => unreachable!("validated stream return"),
    };
    return FnShape::Stream { row, stream };
  }
  match &plan.ret {
    FnRet::Void => FnShape::Void,
    FnRet::Scalar(ty) => FnShape::Scalar {
      ty: *ty,
      nullable: scalar_is_nullable(catalog, &plan.body, *ty, &plan.param_li, plan.strict),
    },
    FnRet::SetOf(ty) => FnShape::SetOf(*ty),
    FnRet::Table(col_li) => FnShape::Table {
      col_li,
      singleton: plan.body.is_singleton(),
    },
  }
}

fn stmt_can_be_empty<'a>(stmt: &'a BoundStmt, cte_empty: &HashMap<&'a str, bool>) -> bool {
  match stmt {
    BoundStmt::With { cte_li, main } => {
      let mut inner = cte_empty.clone();
      for c in cte_li {
        let empty = stmt_can_be_empty(&c.stmt, &inner);
        inner.insert(c.name.as_str(), empty);
      }
      stmt_can_be_empty(main, &inner)
    }
    BoundStmt::Insert(ins) => {
      matches!(
        ins.conflict,
        Some(BoundConflict {
          action: ConflictAction::Nothing
            | ConflictAction::Update {
              where_pred: Some(_),
              ..
            },
          ..
        })
      ) || matches!(
        &ins.source,
        BoundInsertSource::CteSelect { cte_li, .. }
          if cte_li
            .iter()
            .any(|c| cte_empty.get(c.as_str()).copied().unwrap_or(false))
      )
    }
    BoundStmt::Select(sel) => {
      if matches!(
        sel.count_plan.as_deref(),
        Some(CountQueryPlan::Grouped { .. })
      ) {
        return true;
      }
      if !sel.step_li.is_empty()
        || !sel.const_filter_li.is_empty()
        || sel
          .limit
          .as_ref()
          .is_some_and(|l| !matches!(l, Expr::Int(n) if *n >= 1))
        || sel.offset.as_ref().is_some_and(|o| !o.is_zero())
      {
        return true;
      }
      if let Some(cte) = &sel.cte_source {
        return cte_empty.get(cte.as_str()).copied().unwrap_or(false);
      }
      false
    }
    BoundStmt::Update(_) | BoundStmt::Delete(_) => true,
  }
}

fn expr_is_non_null_scalar(
  expr: &Expr<BoundStmt>,
  param_li: &[FnParam],
  cte_non_null_col: &HashMap<(&str, &str), bool>,
  cte_override: Option<&str>,
) -> bool {
  match expr {
    Expr::Cast { expr: inner, ty } => {
      *ty != SqlType::Inet
        && expr_is_non_null_scalar(inner, param_li, cte_non_null_col, cte_override)
    }
    Expr::Neg(inner) | Expr::Not(inner) => {
      expr_is_non_null_scalar(inner, param_li, cte_non_null_col, cte_override)
    }
    Expr::In { expr, list, .. } => {
      expr_is_non_null_scalar(expr, param_li, cte_non_null_col, cte_override)
        && list
          .iter()
          .all(|e| expr_is_non_null_scalar(e, param_li, cte_non_null_col, cte_override))
    }
    Expr::Col { qualifier, name } => cte_override
      .filter(|_| qualifier.is_none())
      .or(qualifier.as_deref())
      .is_some_and(|cte| {
        cte_non_null_col
          .get(&(cte, name.as_str()))
          .copied()
          .unwrap_or(false)
      }),
    Expr::Exists(_) => true,
    Expr::Call { name, .. } if name == "count" => true,
    Expr::CountDistinct(_) => true,
    Expr::Call { name, arg_li } if matches!(name.as_str(), "coalesce" | "greatest" | "least") => {
      arg_li
        .iter()
        .any(|arg| expr_is_non_null_scalar(arg, param_li, cte_non_null_col, cte_override))
    }
    Expr::Int(_) | Expr::Str(_) | Expr::Bool(_) | Expr::NowEpoch => true,
    Expr::Param(idx) => (*idx as usize)
      .checked_sub(1)
      .and_then(|i| param_li.get(i))
      .is_some_and(|p| p.ty != SqlType::Inet),
    Expr::Binary { lhs, rhs, .. } => {
      expr_is_non_null_scalar(lhs, param_li, cte_non_null_col, cte_override)
        && expr_is_non_null_scalar(rhs, param_li, cte_non_null_col, cte_override)
    }
    _ => false,
  }
}

fn insert_ret_expr_non_null(
  catalog: &Catalog,
  ins: &BoundInsert,
  expr: &Expr<BoundStmt>,
  param_li: &[FnParam],
  cte_non_null_col: &HashMap<(&str, &str), bool>,
) -> bool {
  if let Expr::Col { name, .. } = expr {
    if catalog
      .table(&ins.table)
      .and_then(|t| t.col(name))
      .is_some_and(|c| c.not_null && c.ty != SqlType::Inet)
    {
      return true;
    }
    if matches!(
      ins.conflict,
      Some(BoundConflict {
        action: ConflictAction::Select | ConflictAction::Update { .. },
        ..
      })
    ) {
      return false;
    }
    if let Some(pos) = ins.col_li.iter().position(|c| c == name) {
      return match &ins.source {
        BoundInsertSource::Values(val_li) => val_li
          .get(pos)
          .is_some_and(|v| expr_is_non_null_scalar(v, param_li, cte_non_null_col, None)),
        BoundInsertSource::CteSelect { cte_li, proj_li } => proj_li.get(pos).is_some_and(|v| {
          let cte = (cte_li.len() == 1).then_some(cte_li[0].as_str());
          expr_is_non_null_scalar(v, param_li, cte_non_null_col, cte)
        }),
      };
    }
    return false;
  }
  expr_is_non_null_scalar(expr, param_li, cte_non_null_col, None)
}

fn scalar_is_nullable(
  catalog: &Catalog,
  stmt: &BoundStmt,
  ret_ty: SqlType,
  param_li: &[FnParam],
  strict: bool,
) -> bool {
  if ret_ty == SqlType::Inet {
    return true;
  }
  if strict && param_li.iter().any(|p| p.ty == SqlType::Inet) {
    return true;
  }
  let mut cte_empty: HashMap<&str, bool> = HashMap::new();
  let mut cte_non_null_col: HashMap<(&str, &str), bool> = HashMap::new();
  let mut cur = stmt;
  while let BoundStmt::With { cte_li, main } = cur {
    for c in cte_li {
      let empty = stmt_can_be_empty(&c.stmt, &cte_empty);
      cte_empty.insert(c.name.as_str(), empty);
      if !empty {
        match c.stmt.as_ref() {
          BoundStmt::Select(sel)
            if sel.step_li.is_empty()
              && sel.const_filter_li.is_empty()
              && sel.count_plan.is_none() =>
          {
            for item in &sel.proj_li {
              let col_name = item
                .alias
                .as_deref()
                .or(match &item.expr {
                  Expr::Col { name, .. } => Some(name.as_str()),
                  _ => None,
                })
                .unwrap_or("v");
              if expr_is_non_null_scalar(
                &item.expr,
                param_li,
                &cte_non_null_col,
                sel.cte_source.as_deref(),
              ) {
                cte_non_null_col.insert((c.name.as_str(), col_name), true);
              }
            }
          }
          BoundStmt::Insert(ins) => {
            for item in &ins.returning_li {
              let col_name = item
                .alias
                .as_deref()
                .or(match &item.expr {
                  Expr::Col { name, .. } => Some(name.as_str()),
                  _ => None,
                })
                .unwrap_or("v");
              if insert_ret_expr_non_null(catalog, ins, &item.expr, param_li, &cte_non_null_col) {
                cte_non_null_col.insert((c.name.as_str(), col_name), true);
              }
            }
          }
          _ => {}
        }
      }
    }
    cur = main;
  }
  match cur {
    BoundStmt::Insert(ins) => {
      if stmt_can_be_empty(cur, &cte_empty) {
        return true;
      }
      ins.returning_li.first().is_none_or(|first| {
        !insert_ret_expr_non_null(catalog, ins, &first.expr, param_li, &cte_non_null_col)
      })
    }
    BoundStmt::Select(sel) => {
      let Some(first) = sel.proj_li.first() else {
        return true;
      };
      let lim_empty = sel
        .limit
        .as_ref()
        .is_some_and(|l| !matches!(l, Expr::Int(n) if *n >= 1));
      let off_empty = sel.offset.as_ref().is_some_and(|o| !o.is_zero());
      let mut unwrapped = &first.expr;
      while let Expr::Cast { expr, .. } = unwrapped {
        unwrapped = expr;
      }
      if matches!(unwrapped, Expr::Exists(_)) {
        let cte_can_be_empty = sel
          .cte_source
          .as_deref()
          .is_some_and(|c| cte_empty.get(c).copied().unwrap_or(false));
        return lim_empty
          || off_empty
          || cte_can_be_empty
          || !sel.step_li.is_empty()
          || !sel.const_filter_li.is_empty();
      }
      if matches!(
        sel.count_plan.as_deref(),
        Some(CountQueryPlan::Grouped { .. })
      ) {
        return true;
      }
      if matches!(
        unwrapped,
        Expr::Call { name, .. } if name == "count"
      ) || matches!(unwrapped, Expr::CountDistinct(_))
      {
        return lim_empty || off_empty;
      }
      if lim_empty || off_empty || !sel.step_li.is_empty() || !sel.const_filter_li.is_empty() {
        return true;
      }
      if let Some(cte) = &sel.cte_source {
        if cte_empty.get(cte.as_str()).copied().unwrap_or(false) {
          return true;
        }
        return !expr_is_non_null_scalar(&first.expr, param_li, &cte_non_null_col, Some(cte));
      }
      !expr_is_non_null_scalar(&first.expr, param_li, &cte_non_null_col, None)
    }
    BoundStmt::Update(_) | BoundStmt::Delete(_) => true,
    BoundStmt::With { .. } => unreachable!(),
  }
}

fn rust_param_ty(ty: SqlType) -> &'static str {
  match ty {
    SqlType::U8 => "u8",
    SqlType::U32 => "u32",
    SqlType::U64 => "u64",
    SqlType::I64 => "i64",
    SqlType::I128 => "i128",
    SqlType::U128 => "u128",
    SqlType::Bool => "bool",
    SqlType::Text => "&str",
    SqlType::Bytea => "&[u8]",
    SqlType::Inet => "Option<IpAddr>",
  }
}

fn rust_own_ty(ty: SqlType) -> &'static str {
  match ty {
    SqlType::U8 => "u8",
    SqlType::U32 => "u32",
    SqlType::U64 => "u64",
    SqlType::I64 => "i64",
    SqlType::I128 => "i128",
    SqlType::U128 => "u128",
    SqlType::Bool => "bool",
    SqlType::Text => "String",
    SqlType::Bytea => "Vec<u8>",
    SqlType::Inet => "Option<IpAddr>",
  }
}

fn write_tuple<T>(slice: &[T], mut push_item: impl FnMut(usize, &T, &mut String)) -> String {
  let mut out = String::with_capacity(slice.len() * 12 + 4);
  out.push('(');
  for (idx, item) in slice.iter().enumerate() {
    if idx > 0 {
      out.push_str(", ");
    }
    push_item(idx, item, &mut out);
  }
  if slice.len() == 1 {
    out.push(',');
  }
  out.push(')');
  out
}

fn rust_tuple_ty(col_li: &[FnParam]) -> String {
  write_tuple(col_li, |_, c, out| out.push_str(rust_own_ty(c.ty)))
}

fn row_alias_name(fn_name: &str) -> String {
  format!("{}Row", to_pascal_case(fn_name))
}

fn kv_row_alias_name(fn_name: &str) -> String {
  format!("{}KvRow", to_pascal_case(fn_name))
}

fn cursor_alias_name(fn_name: &str) -> String {
  format!("{}Cursor", to_pascal_case(fn_name))
}

fn rust_cursor_ty(key_li: &[StreamKeyCol]) -> String {
  if key_li.len() == 1 {
    return rust_own_ty(key_li[0].ty).to_owned();
  }
  let mut out = String::from("(");
  for (i, k) in key_li.iter().enumerate() {
    if i > 0 {
      out.push_str(", ");
    }
    out.push_str(rust_own_ty(k.ty));
  }
  out.push(')');
  out
}

fn row_alias_col_li(ret: &FnRet) -> Option<&[FnParam]> {
  match ret {
    FnRet::Table(col_li) if col_li.len() >= ROW_ALIAS_MIN_LEN => Some(col_li),
    _ => None,
  }
}

fn stream_elem_ty(fn_name: &str, row: StreamRowKind<'_>) -> String {
  match row {
    StreamRowKind::SetOf(ty) => rust_own_ty(ty).to_owned(),
    StreamRowKind::Table(col_li) => {
      if col_li.len() >= ROW_ALIAS_MIN_LEN {
        row_alias_name(fn_name)
      } else {
        rust_tuple_ty(col_li)
      }
    }
  }
}

fn rust_ret_ty(fn_name: &str, shape: FnShape<'_>) -> String {
  match shape {
    FnShape::Void => "()".to_owned(),
    FnShape::Scalar { ty, nullable } => {
      if nullable && ty != SqlType::Inet {
        format!("Option<{}>", rust_own_ty(ty))
      } else {
        rust_own_ty(ty).to_owned()
      }
    }
    FnShape::SetOf(ty) => format!("Vec<{}>", rust_own_ty(ty)),
    FnShape::Table { col_li, singleton } => {
      let elem = if col_li.len() >= ROW_ALIAS_MIN_LEN {
        row_alias_name(fn_name)
      } else {
        rust_tuple_ty(col_li)
      };
      if singleton {
        format!("Option<{elem}>")
      } else {
        format!("Vec<{elem}>")
      }
    }
    FnShape::Stream { row, .. } => format!(
      "Page<{}, {}>",
      stream_elem_ty(fn_name, row),
      cursor_alias_name(fn_name)
    ),
  }
}

fn clean_param_name(raw: &str) -> &str {
  raw.strip_prefix("p_").unwrap_or(raw)
}

fn to_pascal_case(snake: &str) -> String {
  let mut out = String::with_capacity(snake.len());
  for part in snake.split('_') {
    let mut ch = part.chars();
    if let Some(first) = ch.next() {
      out.push(first.to_ascii_uppercase());
      out.push_str(ch.as_str());
    }
  }
  out
}

fn uses_ip<'a>(fn_li: impl Iterator<Item = &'a FnPlan>) -> bool {
  for f in fn_li {
    if f.param_li.iter().any(|p| p.ty == SqlType::Inet) {
      return true;
    }
    match &f.ret {
      FnRet::Scalar(SqlType::Inet) | FnRet::SetOf(SqlType::Inet) => return true,
      FnRet::Table(col_li) if col_li.iter().any(|c| c.ty == SqlType::Inet) => return true,
      _ => {}
    }
  }
  false
}

// Keep wide SQL calls named at the Rust boundary, without allocating or copying strings.
fn wide(plan: &FnPlan) -> bool {
  plan.param_li.len() + if plan.stream.is_some() { 2 } else { 0 } > 6
}

fn arg_name(plan: &FnPlan) -> String {
  format!("{}Arg", to_pascal_case(&plan.name))
}

fn borrowed(plan: &FnPlan) -> bool {
  plan
    .param_li
    .iter()
    .any(|p| matches!(p.ty, SqlType::Text | SqlType::Bytea))
}

fn unpack_arg(out: &mut String, plan: &FnPlan) {
  if wide(plan) {
    let _ = write!(out, "let {} {{", arg_name(plan));
    for p in &plan.param_li {
      let _ = write!(out, "{},", clean_param_name(&p.name));
    }
    out.push_str("} = arg;\n");
  }
}

fn format_param_li(plan: &FnPlan, shape: FnShape<'_>) -> String {
  let mut out = String::from("&self");
  if wide(plan) {
    let lifetime = if borrowed(plan) { "<'_>" } else { "" };
    let _ = write!(out, ", arg: {}{lifetime}", arg_name(plan));
  } else {
    for p in &plan.param_li {
      let _ = write!(
        out,
        ", {}: {}",
        clean_param_name(&p.name),
        rust_param_ty(p.ty)
      );
    }
  }
  if matches!(shape, FnShape::Stream { .. }) {
    let _ = write!(
      out,
      ", after: Option<{}>, limit: u32",
      cursor_alias_name(&plan.name)
    );
  }
  out
}

fn format_sig(plan: &FnPlan, shape: FnShape<'_>) -> String {
  let param_sig = format_param_li(plan, shape);
  let ret = rust_ret_ty(&plan.name, shape);
  format!(
    "fn {}({param_sig}) -> impl Future<Output = Result<{ret}, Self::Err>>",
    plan.name
  )
}

fn format_async_sig(plan: &FnPlan, shape: FnShape<'_>, err_ty: &str) -> String {
  let param_sig = format_param_li(plan, shape);
  let ret = rust_ret_ty(&plan.name, shape);
  format!(
    "async fn {}({param_sig}) -> Result<{ret}, {err_ty}>",
    plan.name
  )
}

fn emit_row_alias_li<'a>(out: &mut String, fn_li: impl IntoIterator<Item = &'a FnPlan>) {
  let mut wrote = false;
  for plan in fn_li {
    if wide(plan) {
      let lifetime = if borrowed(plan) { "<'a>" } else { "" };
      let _ = writeln!(out, "pub struct {}{lifetime} {{", arg_name(plan));
      for p in &plan.param_li {
        let ty = rust_param_ty(p.ty).replace('&', "&'a ");
        let _ = writeln!(out, "  pub {}: {ty},", clean_param_name(&p.name));
      }
      out.push_str("}\n");
      wrote = true;
    }
    if let Some(col_li) = row_alias_col_li(&plan.ret) {
      let _ = writeln!(
        out,
        "pub type {} = {};",
        row_alias_name(&plan.name),
        rust_tuple_ty(col_li)
      );
      wrote = true;
    }
    if let Some(stream) = &plan.stream {
      let _ = writeln!(
        out,
        "pub type {} = {};",
        cursor_alias_name(&plan.name),
        rust_cursor_ty(&stream.key_li)
      );
      wrote = true;
    }
  }
  if wrote {
    out.push('\n');
  }
}

fn emit_kv_row_alias_li<'a>(
  out: &mut String,
  fn_li: impl IntoIterator<Item = &'a FnPlan>,
  indent: &str,
) {
  let mut wrote = false;
  for plan in fn_li {
    if let Some(col_li) = row_alias_col_li(&plan.ret)
      && !col_li
        .iter()
        .all(|c| kv_decode_ty(c.ty) == rust_own_ty(c.ty))
    {
      let _ = writeln!(
        out,
        "{indent}type {} = {};",
        kv_row_alias_name(&plan.name),
        kv_row_decode_tuple(col_li)
      );
      wrote = true;
    }
  }
  if wrote {
    out.push('\n');
  }
}

fn push_pg_val(ty: SqlType, expr: &str, out: &mut String) {
  match ty {
    SqlType::U8 => {
      let _ = write!(out, "U8({expr})");
    }
    SqlType::U32 => {
      let _ = write!(out, "U32({expr})");
    }
    SqlType::U64 => {
      let _ = write!(out, "U64({expr})");
    }
    SqlType::I128 => {
      let _ = write!(out, "I128({expr})");
    }
    SqlType::U128 => {
      let _ = write!(out, "U128({expr})");
    }
    SqlType::Text => {
      let _ = write!(out, "{expr}");
    }
    SqlType::Bytea => {
      let _ = write!(out, "{expr}");
    }
    SqlType::I64 | SqlType::Bool | SqlType::Inet => {
      out.push_str(expr);
    }
  }
}

fn push_pg_arg(p: &FnParam, out: &mut String) {
  push_pg_val(p.ty, clean_param_name(&p.name), out);
}

fn pg_arg_tuple(param_li: &[FnParam]) -> String {
  write_tuple(param_li, |_, p, out| push_pg_arg(p, out))
}

fn pg_stream_arg_tuple(param_li: &[FnParam], stream: Option<&StreamPlan>) -> String {
  let mut part_li = Vec::with_capacity(param_li.len() + 1 + stream.map_or(0, |s| s.key_li.len()));
  for p in param_li {
    let mut s = String::new();
    push_pg_arg(p, &mut s);
    part_li.push(s);
  }
  part_li.push("fetch_lim".to_owned());
  if let Some(st) = stream {
    if st.key_li.len() == 1 {
      let mut s = String::new();
      let ex = match st.key_li[0].ty {
        SqlType::Text => "cur.as_str()",
        SqlType::Bytea => "cur.as_slice()",
        _ => "cur",
      };
      push_pg_val(st.key_li[0].ty, ex, &mut s);
      part_li.push(s);
    } else {
      for (i, k) in st.key_li.iter().enumerate() {
        let mut s = String::new();
        let ex = match k.ty {
          SqlType::Text => format!("cur.{i}.as_str()"),
          SqlType::Bytea => format!("cur.{i}.as_slice()"),
          _ => format!("cur.{i}"),
        };
        push_pg_val(k.ty, &ex, &mut s);
        part_li.push(s);
      }
    }
  }
  if part_li.len() == 1 {
    format!("({},)", part_li[0])
  } else {
    format!("({})", part_li.join(", "))
  }
}

fn push_pg_row_get(ty: SqlType, idx: usize, out: &mut String) {
  let _ = match ty {
    SqlType::U8 => write!(out, "r.get::<_, U8>({idx}).get()"),
    SqlType::U32 => write!(out, "r.get::<_, U32>({idx}).get()"),
    SqlType::U64 => write!(out, "r.get::<_, U64>({idx}).get()"),
    SqlType::I128 => write!(out, "r.get::<_, I128>({idx}).get()"),
    SqlType::U128 => write!(out, "r.get::<_, U128>({idx}).get()"),
    SqlType::I64 | SqlType::Bool | SqlType::Text | SqlType::Bytea | SqlType::Inet => {
      write!(out, "r.get({idx})")
    }
  };
}

fn pg_tuple_map(col_li: &[FnParam]) -> String {
  write_tuple(col_li, |i, c, out| push_pg_row_get(c.ty, i, out))
}

fn pg_stream_cursor_extract(row: StreamRowKind<'_>, stream: &StreamPlan) -> String {
  let proj_len = match row {
    StreamRowKind::SetOf(_) => 1,
    StreamRowKind::Table(col_li) => col_li.len(),
  };
  let mut hidden_pos = proj_len;
  let mut idx_li = Vec::with_capacity(stream.key_li.len());
  for k in &stream.key_li {
    let idx = match k.proj_idx {
      Some(i) => i,
      None => {
        let i = hidden_pos;
        hidden_pos += 1;
        i
      }
    };
    idx_li.push((k.ty, idx));
  }
  if idx_li.len() == 1 {
    let mut s = String::new();
    push_pg_row_get(idx_li[0].0, idx_li[0].1, &mut s);
    return s;
  }
  write_tuple(&idx_li, |_, &(ty, idx), out| push_pg_row_get(ty, idx, out))
}

fn pg_scalar_wrapper(ty: SqlType) -> Option<&'static str> {
  match ty {
    SqlType::U8 => Some("U8"),
    SqlType::U32 => Some("U32"),
    SqlType::U64 => Some("U64"),
    SqlType::I128 => Some("I128"),
    SqlType::U128 => Some("U128"),
    SqlType::I64 | SqlType::Bool | SqlType::Text | SqlType::Bytea | SqlType::Inet => None,
  }
}

fn emit_pg_param_bound_check(
  out: &mut String,
  param: &FnParam,
  max_v: u32,
  limit_err_ctor: &str,
  indent: &str,
) {
  let name = clean_param_name(&param.name);
  let msg = "LIMIT out of range";
  match param.ty {
    SqlType::U8 if max_v < u32::from(u8::MAX) => {
      let _ = writeln!(
        out,
        "{indent}if u32::from({name}) > {max_v} {{\n{indent}  return Err({limit_err_ctor}(\"{msg}\"));\n{indent}}}"
      );
    }
    SqlType::U32 if max_v < u32::MAX => {
      let _ = writeln!(
        out,
        "{indent}if {name} > {max_v} {{\n{indent}  return Err({limit_err_ctor}(\"{msg}\"));\n{indent}}}"
      );
    }
    SqlType::U64 => {
      let _ = writeln!(
        out,
        "{indent}if {name} > u64::from({max_v}u32) {{\n{indent}  return Err({limit_err_ctor}(\"{msg}\"));\n{indent}}}"
      );
    }
    SqlType::U128 => {
      let _ = writeln!(
        out,
        "{indent}if {name} > u128::from({max_v}u32) {{\n{indent}  return Err({limit_err_ctor}(\"{msg}\"));\n{indent}}}"
      );
    }
    SqlType::I64 => {
      let _ = writeln!(
        out,
        "{indent}if {name} < 0 || {name} > i64::from({max_v}u32) {{\n{indent}  return Err({limit_err_ctor}(\"{msg}\"));\n{indent}}}"
      );
    }
    SqlType::I128 => {
      let _ = writeln!(
        out,
        "{indent}if {name} < 0 || {name} > i128::from({max_v}u32) {{\n{indent}  return Err({limit_err_ctor}(\"{msg}\"));\n{indent}}}"
      );
    }
    _ => {}
  }
}

struct PgBodySpec<'a> {
  client_expr: &'a str,
  sql_mod: &'a str,
  map_err_suffix: &'a str,
  limit_err_ctor: &'a str,
  indent: &'a str,
}

fn emit_pg_body(out: &mut String, plan: &FnPlan, shape: FnShape<'_>, spec: PgBodySpec<'_>) {
  unpack_arg(out, plan);
  let PgBodySpec {
    client_expr,
    sql_mod,
    map_err_suffix,
    limit_err_ctor,
    indent,
  } = spec;
  for &idx in &plan.limit_param_li {
    emit_pg_param_bound_check(
      out,
      &plan.param_li[idx],
      plan.max_limit,
      limit_err_ctor,
      indent,
    );
  }

  let sql_const = plan.name.to_ascii_uppercase();
  let arg_tup = pg_arg_tuple(&plan.param_li);
  match shape {
    FnShape::Void => {
      let _ = writeln!(
        out,
        "{indent}let _ = {client_expr}.exec({sql_mod}::{sql_const}, {arg_tup}).await{map_err_suffix}?;\n{indent}Ok(())"
      );
    }
    FnShape::Scalar { ty, nullable } => {
      if let Some(w) = pg_scalar_wrapper(ty) {
        if nullable {
          let _ = writeln!(
            out,
            "{indent}let val: Option<{w}> = {client_expr}.one0({sql_mod}::{sql_const}, {arg_tup}).await{map_err_suffix}?;\n{indent}Ok(val.map({w}::get))"
          );
        } else {
          let _ = writeln!(
            out,
            "{indent}let val: {w} = {client_expr}.one0({sql_mod}::{sql_const}, {arg_tup}).await{map_err_suffix}?;\n{indent}Ok(val.get())"
          );
        }
      } else {
        let _ = writeln!(
          out,
          "{indent}{client_expr}.one0({sql_mod}::{sql_const}, {arg_tup}).await{map_err_suffix}"
        );
      }
    }
    FnShape::SetOf(ty) => {
      let _ = writeln!(
        out,
        "{indent}let row_li = {client_expr}.li({sql_mod}::{sql_const}, {arg_tup}).await{map_err_suffix}?;"
      );
      if plan.bounded && plan.limit_param_li.is_empty() {
        let _ = writeln!(
          out,
          "{indent}if row_li.len() > {} {{\n{indent}  return Err({limit_err_ctor}(\"result exceeds max_limit\"));\n{indent}}}",
          plan.max_limit
        );
      }
      if let Some(w) = pg_scalar_wrapper(ty) {
        let _ = writeln!(
          out,
          "{indent}Ok(row_li.into_iter().map(|r| r.get::<_, {w}>(0).get()).collect())"
        );
      } else {
        let _ = writeln!(
          out,
          "{indent}Ok(row_li.into_iter().map(|r| r.get(0)).collect())"
        );
      }
    }
    FnShape::Table { col_li, singleton } => {
      let tup = pg_tuple_map(col_li);
      if singleton {
        let _ = writeln!(
          out,
          "{indent}let row = {client_expr}.opt({sql_mod}::{sql_const}, {arg_tup}).await{map_err_suffix}?;\n{indent}Ok(row.map(|r| {tup}))"
        );
      } else {
        let _ = writeln!(
          out,
          "{indent}let row_li = {client_expr}.li({sql_mod}::{sql_const}, {arg_tup}).await{map_err_suffix}?;"
        );
        if plan.bounded && plan.limit_param_li.is_empty() {
          let _ = writeln!(
            out,
            "{indent}if row_li.len() > {} {{\n{indent}  return Err({limit_err_ctor}(\"result exceeds max_limit\"));\n{indent}}}",
            plan.max_limit
          );
        }
        let _ = writeln!(
          out,
          "{indent}Ok(row_li.into_iter().map(|r| {tup}).collect())"
        );
      }
    }
    FnShape::Stream { row, stream } => {
      let max_lim = plan.max_limit;
      let first_tup = pg_stream_arg_tuple(&plan.param_li, None);
      let next_tup = pg_stream_arg_tuple(&plan.param_li, Some(stream));
      let cur_extract = pg_stream_cursor_extract(row, stream);
      let row_map = match row {
        StreamRowKind::SetOf(ty) => match pg_scalar_wrapper(ty) {
          Some(w) => format!("r.get::<_, {w}>(0).get()"),
          None => "r.get(0)".to_owned(),
        },
        StreamRowKind::Table(col_li) => pg_tuple_map(col_li),
      };
      let _ = writeln!(
        out,
        "{indent}if limit == 0 {{\n\
         {indent}  return Ok(Page::empty());\n\
         {indent}}}\n\
         {indent}if limit > {max_lim} {{\n\
         {indent}  return Err({limit_err_ctor}(\"LIMIT exceeds max_limit\"));\n\
         {indent}}}\n\
         {indent}let fetch_lim = i64::from(limit) + 1;\n\
         {indent}let mut raw_li = match after {{\n\
         {indent}  None => {client_expr}.li({sql_mod}::{sql_const}_FIRST, {first_tup}).await{map_err_suffix}?,\n\
         {indent}  Some(cur) => {client_expr}.li({sql_mod}::{sql_const}_NEXT, {next_tup}).await{map_err_suffix}?,\n\
         {indent}}};\n\
         {indent}let has_more = raw_li.len() > limit as usize;\n\
         {indent}if has_more {{\n\
         {indent}  raw_li.truncate(limit as usize);\n\
         {indent}}}\n\
         {indent}let next = has_more.then(|| raw_li.last().map(|r| {cur_extract})).flatten();\n\
         {indent}let row_li = raw_li.into_iter().map(|r| {row_map}).collect();\n\
         {indent}Ok(Page {{ row_li, next }})"
      );
    }
  }
}

fn push_kv_val(ty: SqlType, name: &str, out: &mut String) {
  let _ = match ty {
    SqlType::U8 => write!(out, "U8({name})"),
    SqlType::U32 => write!(out, "U32({name})"),
    SqlType::U64 => write!(out, "U64({name})"),
    SqlType::I64 => write!(out, "I64({name})"),
    SqlType::I128 => write!(out, "I128({name})"),
    SqlType::U128 => write!(out, "U128({name})"),
    SqlType::Bool => write!(out, "U8(u8::from({name}))"),
    SqlType::Text | SqlType::Bytea => {
      out.push_str(name);
      Ok(())
    }
    SqlType::Inet => write!(out, "Ip({name})"),
  };
}

fn push_kv_arg(p: &FnParam, out: &mut String) {
  push_kv_val(p.ty, clean_param_name(&p.name), out);
}

fn kv_arg_tuple(param_li: &[FnParam]) -> String {
  write_tuple(param_li, |_, p, out| push_kv_arg(p, out))
}

fn kv_stream_arg_tuple(param_li: &[FnParam], stream: Option<&StreamPlan>) -> String {
  let mut part_li = Vec::with_capacity(param_li.len() + 2 + stream.map_or(0, |s| s.key_li.len()));
  for p in param_li {
    let mut s = String::new();
    push_kv_arg(p, &mut s);
    part_li.push(s);
  }
  if let Some(st) = stream {
    part_li.push("U8(1)".to_owned());
    part_li.push("U32(limit)".to_owned());
    if st.key_li.len() == 1 {
      let mut s = String::new();
      let ex = match st.key_li[0].ty {
        SqlType::Text => "cur.as_str()",
        SqlType::Bytea => "cur.as_slice()",
        _ => "cur",
      };
      push_kv_val(st.key_li[0].ty, ex, &mut s);
      part_li.push(s);
    } else {
      for (i, k) in st.key_li.iter().enumerate() {
        let mut s = String::new();
        let ex = match k.ty {
          SqlType::Text => format!("cur.{i}.as_str()"),
          SqlType::Bytea => format!("cur.{i}.as_slice()"),
          _ => format!("cur.{i}"),
        };
        push_kv_val(k.ty, &ex, &mut s);
        part_li.push(s);
      }
    }
  } else {
    part_li.push("U8(0)".to_owned());
    part_li.push("U32(limit)".to_owned());
  }
  if part_li.len() == 1 {
    format!("({},)", part_li[0])
  } else {
    format!("({})", part_li.join(", "))
  }
}

fn kv_decode_ty(ty: SqlType) -> &'static str {
  match ty {
    SqlType::U8 => "U8",
    SqlType::U32 => "U32",
    SqlType::U64 => "U64",
    SqlType::I64 => "I64",
    SqlType::I128 => "I128",
    SqlType::U128 => "U128",
    SqlType::Bool => "bool",
    SqlType::Text => "String",
    SqlType::Bytea => "ByteVec",
    SqlType::Inet => "Ip",
  }
}

fn kv_unwrap_expr(ty: SqlType, var: &str) -> String {
  match ty {
    SqlType::U8 | SqlType::U32 | SqlType::U64 | SqlType::I64 | SqlType::U128 | SqlType::I128 => {
      format!("{var}.get()")
    }
    SqlType::Bytea | SqlType::Inet => format!("{var}.0"),
    SqlType::Bool | SqlType::Text => var.to_owned(),
  }
}

fn push_kv_unwrap(ty: SqlType, idx: usize, out: &mut String) {
  let _ = match ty {
    SqlType::U8 | SqlType::U32 | SqlType::U64 | SqlType::I64 | SqlType::U128 | SqlType::I128 => {
      write!(out, "c{idx}.get()")
    }
    SqlType::Bytea | SqlType::Inet => write!(out, "c{idx}.0"),
    SqlType::Bool | SqlType::Text => write!(out, "c{idx}"),
  };
}

fn kv_row_pattern(col_li: &[FnParam]) -> String {
  write_tuple(col_li, |i, _, out| {
    let _ = write!(out, "c{i}");
  })
}

fn kv_row_unwrap(col_li: &[FnParam]) -> String {
  write_tuple(col_li, |i, c, out| push_kv_unwrap(c.ty, i, out))
}

fn kv_row_decode_tuple(col_li: &[FnParam]) -> String {
  write_tuple(col_li, |_, c, out| out.push_str(kv_decode_ty(c.ty)))
}

struct KvBodySpec<'a> {
  client_expr: &'a str,
  const_prefix: &'a str,
  map_err_suffix: &'a str,
  limit_err_ctor: &'a str,
  indent: &'a str,
}

fn emit_kv_body(out: &mut String, plan: &FnPlan, shape: FnShape<'_>, spec: KvBodySpec<'_>) {
  unpack_arg(out, plan);
  let KvBodySpec {
    client_expr,
    const_prefix,
    map_err_suffix,
    limit_err_ctor,
    indent,
  } = spec;
  let fn_const = plan.name.to_ascii_uppercase();
  let arg_tup = kv_arg_tuple(&plan.param_li);
  match shape {
    FnShape::Void => {
      let _ = writeln!(
        out,
        "{indent}{client_expr}.call_arg({const_prefix}{fn_const}, {arg_tup}).await{map_err_suffix}"
      );
    }
    FnShape::Scalar { ty, nullable } => {
      let dec_ty = kv_decode_ty(ty);
      if dec_ty == rust_own_ty(ty) {
        let _ = writeln!(
          out,
          "{indent}{client_expr}.call_arg({const_prefix}{fn_const}, {arg_tup}).await{map_err_suffix}"
        );
      } else if ty == SqlType::Inet {
        let _ = writeln!(
          out,
          "{indent}let val: Ip = {client_expr}.call_arg({const_prefix}{fn_const}, {arg_tup}).await{map_err_suffix}?;\n{indent}Ok(val.0)"
        );
      } else if nullable {
        let map_fn = match ty {
          SqlType::U8
          | SqlType::U32
          | SqlType::U64
          | SqlType::I64
          | SqlType::U128
          | SqlType::I128 => {
            format!("{dec_ty}::get")
          }
          SqlType::Bytea => "|b| b.0".to_owned(),
          _ => unreachable!(),
        };
        let _ = writeln!(
          out,
          "{indent}let val: Option<{dec_ty}> = {client_expr}.call_arg({const_prefix}{fn_const}, {arg_tup}).await{map_err_suffix}?;\n{indent}Ok(val.map({map_fn}))"
        );
      } else {
        let unwrap = kv_unwrap_expr(ty, "val");
        let _ = writeln!(
          out,
          "{indent}let val: {dec_ty} = {client_expr}.call_arg({const_prefix}{fn_const}, {arg_tup}).await{map_err_suffix}?;\n{indent}Ok({unwrap})"
        );
      }
    }
    FnShape::SetOf(ty) => {
      let dec_ty = kv_decode_ty(ty);
      if dec_ty == rust_own_ty(ty) {
        let _ = writeln!(
          out,
          "{indent}{client_expr}.call_arg({const_prefix}{fn_const}, {arg_tup}).await{map_err_suffix}"
        );
      } else {
        let unwrap = kv_unwrap_expr(ty, "v");
        let _ = writeln!(
          out,
          "{indent}let val_li: Vec<{dec_ty}> = {client_expr}.call_arg({const_prefix}{fn_const}, {arg_tup}).await{map_err_suffix}?;\n{indent}Ok(val_li.into_iter().map(|v| {unwrap}).collect())"
        );
      }
    }
    FnShape::Table { col_li, singleton } => {
      let dec_tup = if col_li.len() >= ROW_ALIAS_MIN_LEN {
        kv_row_alias_name(&plan.name)
      } else {
        kv_row_decode_tuple(col_li)
      };
      let pat = kv_row_pattern(col_li);
      let unwrap = kv_row_unwrap(col_li);
      let all_native = col_li
        .iter()
        .all(|c| kv_decode_ty(c.ty) == rust_own_ty(c.ty));
      if singleton {
        if all_native {
          let _ = writeln!(
            out,
            "{indent}let OptRow(row): OptRow<{dec_tup}> = {client_expr}.call_arg({const_prefix}{fn_const}, {arg_tup}).await{map_err_suffix}?;\n{indent}Ok(row)"
          );
        } else {
          let _ = writeln!(
            out,
            "{indent}let OptRow(row): OptRow<{dec_tup}> = {client_expr}.call_arg({const_prefix}{fn_const}, {arg_tup}).await{map_err_suffix}?;\n{indent}Ok(row.map(|{pat}| {unwrap}))"
          );
        }
      } else if all_native {
        let _ = writeln!(
          out,
          "{indent}{client_expr}.call_arg({const_prefix}{fn_const}, {arg_tup}).await{map_err_suffix}"
        );
      } else {
        let _ = writeln!(
          out,
          "{indent}let row_li: Vec<{dec_tup}> = {client_expr}.call_arg({const_prefix}{fn_const}, {arg_tup}).await{map_err_suffix}?;\n{indent}Ok(row_li.into_iter().map(|{pat}| {unwrap}).collect())"
        );
      }
    }
    FnShape::Stream { row, stream } => {
      let max_lim = plan.max_limit;
      let none_tup = kv_stream_arg_tuple(&plan.param_li, None);
      let some_tup = kv_stream_arg_tuple(&plan.param_li, Some(stream));
      let dec_elem_ty = match row {
        StreamRowKind::SetOf(ty) => kv_decode_ty(ty).to_owned(),
        StreamRowKind::Table(col_li) => {
          if col_li.len() >= ROW_ALIAS_MIN_LEN {
            kv_row_alias_name(&plan.name)
          } else {
            kv_row_decode_tuple(col_li)
          }
        }
      };
      let dec_cur_ty = if stream.key_li.len() == 1 {
        kv_decode_ty(stream.key_li[0].ty).to_owned()
      } else {
        let mut s = String::from("(");
        for (i, k) in stream.key_li.iter().enumerate() {
          if i > 0 {
            s.push_str(", ");
          }
          s.push_str(kv_decode_ty(k.ty));
        }
        s.push(')');
        s
      };
      let _ = writeln!(
        out,
        "{indent}type KvPage = (Vec<{dec_elem_ty}>, Option<{dec_cur_ty}>);\n\
         {indent}if limit == 0 {{\n\
         {indent}  return Ok(Page::empty());\n\
         {indent}}}\n\
         {indent}if limit > {max_lim} {{\n\
         {indent}  return Err({limit_err_ctor}(\"LIMIT exceeds max_limit\"));\n\
         {indent}}}\n\
         {indent}let (raw_li, raw_next): KvPage = match after {{\n\
         {indent}  None => {client_expr}.call_arg({const_prefix}{fn_const}, {none_tup}).await{map_err_suffix}?,\n\
         {indent}  Some(cur) => {client_expr}.call_arg({const_prefix}{fn_const}, {some_tup}).await{map_err_suffix}?,\n\
         {indent}}};"
      );
      let row_li_expr = match row {
        StreamRowKind::SetOf(ty) => {
          if kv_decode_ty(ty) == rust_own_ty(ty) {
            "raw_li".to_owned()
          } else {
            let unwrap = kv_unwrap_expr(ty, "v");
            format!("raw_li.into_iter().map(|v| {unwrap}).collect()")
          }
        }
        StreamRowKind::Table(col_li) => {
          let all_native = col_li
            .iter()
            .all(|c| kv_decode_ty(c.ty) == rust_own_ty(c.ty));
          if all_native {
            "raw_li".to_owned()
          } else {
            let pat = kv_row_pattern(col_li);
            let unwrap = kv_row_unwrap(col_li);
            format!("raw_li.into_iter().map(|{pat}| {unwrap}).collect()")
          }
        }
      };
      let next_expr = if stream.key_li.len() == 1 {
        let k = &stream.key_li[0];
        if kv_decode_ty(k.ty) == rust_own_ty(k.ty) {
          "raw_next".to_owned()
        } else {
          let unwrap = kv_unwrap_expr(k.ty, "v");
          format!("raw_next.map(|v| {unwrap})")
        }
      } else {
        let all_native = stream
          .key_li
          .iter()
          .all(|k| kv_decode_ty(k.ty) == rust_own_ty(k.ty));
        if all_native {
          "raw_next".to_owned()
        } else {
          let k_params: Vec<FnParam> = stream
            .key_li
            .iter()
            .map(|k| FnParam {
              name: k.col.clone(),
              ty: k.ty,
            })
            .collect();
          let pat = kv_row_pattern(&k_params);
          let unwrap = kv_row_unwrap(&k_params);
          format!("raw_next.map(|{pat}| {unwrap})")
        }
      };
      let _ = writeln!(
        out,
        "{indent}Ok(Page {{\n{indent}  row_li: {row_li_expr},\n{indent}  next: {next_expr},\n{indent}}})"
      );
    }
  }
}

struct UsedWrapper {
  u8: bool,
  u32: bool,
  u64: bool,
  i64: bool,
  i128: bool,
  u128: bool,
  kv_u8: bool,
  kv_u32: bool,
  byte_vec: bool,
  ip: bool,
  opt_row: bool,
}

impl UsedWrapper {
  fn scan(fn_li: &[&FnPlan]) -> Self {
    let mut u = Self {
      u8: false,
      u32: false,
      u64: false,
      i64: false,
      i128: false,
      u128: false,
      kv_u8: false,
      kv_u32: false,
      byte_vec: false,
      ip: false,
      opt_row: false,
    };
    let mut mark = |ty: SqlType, is_ret: bool| match ty {
      SqlType::U8 => u.u8 = true,
      SqlType::U32 => u.u32 = true,
      SqlType::U64 => u.u64 = true,
      SqlType::I64 => u.i64 = true,
      SqlType::I128 => u.i128 = true,
      SqlType::U128 => u.u128 = true,
      SqlType::Bytea if is_ret => u.byte_vec = true,
      SqlType::Inet => u.ip = true,
      _ => {}
    };
    for &f in fn_li {
      for p in &f.param_li {
        mark(p.ty, false);
      }
      if let Some(st) = &f.stream {
        u.kv_u8 = true;
        u.kv_u32 = true;
        for k in &st.key_li {
          mark(k.ty, true);
        }
      }
      match &f.ret {
        FnRet::Void => {}
        FnRet::Scalar(ty) => mark(*ty, true),
        FnRet::SetOf(ty) => mark(*ty, true),
        FnRet::Table(col_li) => {
          if f.stream.is_none() && f.body.is_singleton() {
            u.opt_row = true;
          }
          for c in col_li {
            mark(c.ty, true);
          }
        }
      }
    }
    u
  }

  fn emit_pgext_import(&self, out: &mut String, indent: &str, prefix: &str) {
    let mut part_li = Vec::new();
    if self.u8 {
      part_li.push("U8");
    }
    if self.u32 {
      part_li.push("U32");
    }
    if self.u64 {
      part_li.push("U64");
    }
    if self.i128 {
      part_li.push("I128");
    }
    if self.u128 {
      part_li.push("U128");
    }
    if !part_li.is_empty() {
      let _ = writeln!(
        out,
        "{indent}use {prefix}pgext::{{{}}};",
        part_li.join(", ")
      );
    }
  }

  fn emit_hivk_bin_import(&self, out: &mut String, indent: &str) {
    let mut top_li = Vec::new();
    if self.byte_vec {
      top_li.push("ByteVec");
    }
    if self.opt_row {
      top_li.push("OptRow");
    }
    let mut bin_part_li = Vec::new();
    if self.i64 {
      bin_part_li.push("I64");
    }
    if self.ip {
      bin_part_li.push("Ip");
    }
    if self.u8 || self.kv_u8 {
      bin_part_li.push("U8");
    }
    if self.u32 || self.kv_u32 {
      bin_part_li.push("U32");
    }
    if self.u64 {
      bin_part_li.push("U64");
    }
    if self.i128 {
      bin_part_li.push("I128");
    }
    if self.u128 {
      bin_part_li.push("U128");
    }
    if !bin_part_li.is_empty() {
      let _ = writeln!(
        out,
        "{indent}use hivk::bin::{{{}}};",
        bin_part_li.join(", ")
      );
    }
    if !top_li.is_empty() {
      let _ = writeln!(out, "{indent}use hivk::{{{}}};", top_li.join(", "));
    }
  }
}

/// Configuration options for generating `site_db/src/raw_gen.rs`.
pub(crate) struct SiteRawOpt<'a> {
  pub ext_plugin_map: &'a HashMap<&'a str, &'a RustPluginCfg>,
  pub site_ver: u32,
  pub layout_hash: &'a str,
  pub lua_code: &'a str,
  pub lua_include: &'a str,
  pub mig_lib: Option<(&'a str, &'a str)>,
}

/// Emit `site_db/src/raw_gen.rs` containing domain `*Raw` traits, `SiteRaw`,
/// PG impls, KV Lua constants & impls, and `AnyRaw` dispatch impls.
pub(crate) fn emit_site_raw_rs(
  catalog: &Catalog,
  site_fn_li: &[(&str, &FnPlan)],
  opt: &SiteRawOpt<'_>,
) -> String {
  let ext_plugin_map = opt.ext_plugin_map;
  let mut domain_map: BTreeMap<&str, Vec<&FnPlan>> = BTreeMap::new();
  let mut all_fn: Vec<&FnPlan> = Vec::with_capacity(site_fn_li.len());
  let mut local_fn: Vec<&FnPlan> = Vec::with_capacity(site_fn_li.len());
  let mut ext_import_map: BTreeMap<(&str, &str), Vec<String>> = BTreeMap::new();

  for &(domain, plan) in site_fn_li {
    domain_map.entry(domain).or_default().push(plan);
    all_fn.push(plan);
    if !ext_plugin_map.contains_key(domain) {
      local_fn.push(plan);
    }
  }
  for (&domain, fn_li) in &domain_map {
    if let Some(rcfg) = ext_plugin_map.get(domain) {
      let trait_name = format!("{}Raw", to_pascal_case(domain));
      let item_li = collect_fn_export_item_li(fn_li.iter().copied(), &trait_name);
      ext_import_map
        .entry((rcfg.crate_name.as_str(), rcfg.trait_mod.as_str()))
        .or_default()
        .extend(item_li);
    }
  }

  let used = UsedWrapper::scan(&all_fn);
  let has_ip = uses_ip(all_fn.iter().copied());
  let local_has_ip = uses_ip(local_fn.iter().copied());
  let any_stream = all_fn.iter().any(|f| f.stream.is_some());
  let local_any_stream = local_fn.iter().any(|f| f.stream.is_some());

  let mut out = String::with_capacity(32 * 1024);
  out.push_str(HEADER);
  out.push_str("use core::future::Future;\n");
  if local_has_ip {
    out.push_str("use std::net::IpAddr;\n");
  }
  if local_any_stream {
    out.push('\n');
    out.push_str("use base0_trait::stream::Page;\n");
  }
  out.push_str("\npub use base0_trait::RawErr;\n");
  for ((crate_name, trait_mod), mut item_li) in ext_import_map {
    item_li.sort();
    item_li.dedup();
    let _ = writeln!(
      out,
      "pub use {crate_name}::{trait_mod}::{{{}}};",
      item_li.join(", ")
    );
  }
  out.push('\n');

  let mut trait_name_li = Vec::with_capacity(domain_map.len());
  for (&domain, fn_li) in &domain_map {
    let trait_name = format!("{}Raw", to_pascal_case(domain));
    if !ext_plugin_map.contains_key(domain) {
      emit_row_alias_li(&mut out, fn_li.iter().copied());
      let _ = writeln!(
        out,
        "/// Generated raw `{domain}` backend contract.\n\
         pub trait {trait_name}: RawErr {{"
      );
      for &plan in fn_li {
        let shape = classify_shape(catalog, plan);
        let _ = writeln!(out, "  {};", format_sig(plan, shape));
      }
      out.push_str("}\n\n");
    }
    trait_name_li.push((domain, trait_name));
  }

  let bound_li: Vec<_> = trait_name_li.iter().map(|(_, t)| t.as_str()).collect();
  if bound_li.is_empty() {
    out.push_str(
      "/// Aggregate raw backend contract combining all site data-plane domain traits.\n\
       pub trait SiteRaw: RawErr {\n  fn close(self) -> impl Future<Output = Result<(), Self::Err>>;\n}\n",
    );
  } else {
    let _ = writeln!(
      out,
      "/// Aggregate raw backend contract combining all site data-plane domain traits.\n\
       pub trait SiteRaw: {} {{\n  fn close(self) -> impl Future<Output = Result<(), Self::Err>>;\n}}\n",
      bound_li.join(" + ")
    );
  }

  // `kv` constants module (available under `kv` feature).
  out.push_str("#[cfg(feature = \"kv\")]\npub mod kv_const {\n  use hivk::{Func, FuncLib};\n\n");
  emit_kv_const_body(
    &mut out,
    &KvConstSpec {
      lib: "site_db",
      ver: opt.site_ver,
      layout_hash: opt.layout_hash,
      lua_code: opt.lua_code,
      lua_include: Some(opt.lua_include),
      mig_lib: opt.mig_lib,
    },
    all_fn.iter().copied(),
    "  ",
  );
  out.push_str("}\n\n");

  let extra_ip = if !local_has_ip && has_ip {
    "  use std::net::IpAddr;\n"
  } else {
    ""
  };
  let extra_page = if !local_any_stream && any_stream {
    "  use base0_trait::stream::Page;\n"
  } else {
    ""
  };

  // PostgreSQL implementation module.
  out.push_str("#[cfg(feature = \"pg\")]\nmod pg_impl {\n");
  out.push_str(extra_ip);
  out.push_str("  use base0_sql::site;\n");
  out.push_str(extra_page);
  out.push_str("  use hipg::{Conn, Executor};\n");
  used.emit_pgext_import(&mut out, "  ", "hipg::");
  out.push_str("\n  use super::*;\n  use crate::pg::{PgErr, PgRaw};\n\n");
  out.push_str("  impl<C: Executor> RawErr for PgRaw<C> {\n    type Err = PgErr;\n  }\n\n");
  for (&domain, fn_li) in &domain_map {
    let trait_name = format!("{}Raw", to_pascal_case(domain));
    let _ = writeln!(out, "  impl<C: Executor> {trait_name} for PgRaw<C> {{");
    for &plan in fn_li {
      let shape = classify_shape(catalog, plan);
      let _ = writeln!(out, "    {} {{", format_async_sig(plan, shape, "PgErr"));
      emit_pg_body(
        &mut out,
        plan,
        shape,
        PgBodySpec {
          client_expr: "self.0",
          sql_mod: "site",
          map_err_suffix: ".map_err(PgErr::Pg)",
          limit_err_ctor: "PgErr::Limit",
          indent: "      ",
        },
      );
      out.push_str("    }\n");
    }
    out.push_str("  }\n\n");
  }
  out.push_str(
    "  impl<C: Conn> SiteRaw for PgRaw<C> {\n    async fn close(self) -> Result<(), PgErr> {\n      self.0.close().await.map_err(PgErr::Pg)\n    }\n  }\n}\n\n",
  );

  // KV implementation module.
  out.push_str("#[cfg(feature = \"kv\")]\nmod kv_impl {\n");
  out.push_str(extra_ip);
  out.push_str(extra_page);
  used.emit_hivk_bin_import(&mut out, "  ");
  out.push_str("\n  use super::{*, kv_const::*};\n  use crate::kv::{KvErr, KvRaw};\n\n");
  emit_kv_row_alias_li(&mut out, all_fn.iter().copied(), "  ");
  out.push_str("  impl RawErr for KvRaw {\n    type Err = KvErr;\n  }\n\n");
  for (&domain, fn_li) in &domain_map {
    let trait_name = format!("{}Raw", to_pascal_case(domain));
    let _ = writeln!(out, "  impl {trait_name} for KvRaw {{");
    for &plan in fn_li {
      let shape = classify_shape(catalog, plan);
      let _ = writeln!(out, "    {} {{", format_async_sig(plan, shape, "KvErr"));
      emit_kv_body(
        &mut out,
        plan,
        shape,
        KvBodySpec {
          client_expr: "self.0",
          const_prefix: "",
          map_err_suffix: ".map_err(KvErr::Vk)",
          limit_err_ctor: "KvErr::Limit",
          indent: "      ",
        },
      );
      out.push_str("    }\n");
    }
    out.push_str("  }\n\n");
  }
  out.push_str(
    "  impl SiteRaw for KvRaw {\n    async fn close(self) -> Result<(), KvErr> {\n      self.0.close().await.map_err(KvErr::Vk)\n    }\n  }\n}\n\n",
  );

  // AnyRaw dispatch module (`pg`, `kv`, or `full`).
  out.push_str("#[cfg(any(feature = \"pg\", feature = \"kv\"))]\nmod any_impl {\n");
  out.push_str(extra_ip);
  out.push_str(extra_page);
  out.push_str(
    "  use super::*;\n  use crate::any::{AnyRaw, DbErr};\n\n  macro_rules! dispatch_any {\n    ($self:expr, $r:ident => $call:expr) => {\n      match $self {\n        #[cfg(feature = \"pg\")]\n        AnyRaw::Pg($r) => $call.await.map_err(DbErr::Pg),\n        #[cfg(all(feature = \"pg\", feature = \"peer\"))]\n        AnyRaw::PgPeer($r) => $call.await.map_err(DbErr::Pg),\n        #[cfg(feature = \"kv\")]\n        AnyRaw::Kv($r) => $call.await.map_err(DbErr::Kv),\n      }\n    };\n  }\n\n  impl RawErr for AnyRaw {\n    type Err = DbErr;\n  }\n\n",
  );
  for (&domain, fn_li) in &domain_map {
    let trait_name = format!("{}Raw", to_pascal_case(domain));
    let _ = writeln!(out, "  impl {trait_name} for AnyRaw {{");
    for &plan in fn_li {
      let shape = classify_shape(catalog, plan);
      let mut arg_name_li: Vec<&str> = if wide(plan) {
        vec!["arg"]
      } else {
        plan
          .param_li
          .iter()
          .map(|p| clean_param_name(&p.name))
          .collect()
      };
      if matches!(shape, FnShape::Stream { .. }) {
        arg_name_li.push("after");
        arg_name_li.push("limit");
      }
      let _ = writeln!(
        out,
        "    {} {{\n      dispatch_any!(self, r => r.{}({}))\n    }}",
        format_async_sig(plan, shape, "DbErr"),
        plan.name,
        arg_name_li.join(", ")
      );
    }
    out.push_str("  }\n\n");
  }
  out.push_str(
    "  impl SiteRaw for AnyRaw {\n    async fn close(self) -> Result<(), DbErr> {\n      dispatch_any!(self, r => r.close())\n    }\n  }\n}\n",
  );
  out
}

/// Emit standalone zero-driver raw traits (`pub trait <Domain>Raw: RawErr`) for an external plugin crate.
pub(crate) fn emit_plugin_trait_rs(
  catalog: &Catalog,
  domain_fn_li: &[(&str, &FnPlan)],
  plugin_name: &str,
) -> String {
  let mut domain_map: BTreeMap<&str, Vec<&FnPlan>> = BTreeMap::new();
  let mut all_fn: Vec<&FnPlan> = Vec::with_capacity(domain_fn_li.len());
  for &(domain, plan) in domain_fn_li {
    domain_map.entry(domain).or_default().push(plan);
    all_fn.push(plan);
  }
  let has_ip = uses_ip(all_fn.iter().copied());
  let any_stream = all_fn.iter().any(|f| f.stream.is_some());

  let mut out = String::with_capacity(4096);
  out.push_str(HEADER);
  if all_fn.is_empty() {
    return out;
  }
  out.push_str("use core::future::Future;\n");
  if has_ip {
    out.push_str("use std::net::IpAddr;\n");
  }
  out.push('\n');
  if any_stream {
    out.push_str("use base0_trait::{RawErr, stream::Page};\n\n");
  } else {
    out.push_str("use base0_trait::RawErr;\n\n");
  }
  for (&domain, fn_li) in &domain_map {
    emit_row_alias_li(&mut out, fn_li.iter().copied());
    let trait_name = format!("{}Raw", to_pascal_case(domain));
    let _ = writeln!(
      out,
      "/// Generated raw `{domain}` contract for module `{plugin_name}`.\n\
       pub trait {trait_name}: RawErr {{"
    );
    for &plan in fn_li {
      let shape = classify_shape(catalog, plan);
      let _ = writeln!(out, "  {};", format_sig(plan, shape));
    }
    out.push_str("}\n\n");
  }
  out.pop();
  out
}

/// Emit `trait/src/site0_raw_gen.rs` defining `Site0Raw` for all control-plane `site0` SQL functions.
pub(crate) fn emit_site0_trait_rs(catalog: &Catalog, site0_fn_li: &[FnPlan]) -> String {
  let has_ip = uses_ip(site0_fn_li.iter());
  let any_stream = site0_fn_li.iter().any(|f| f.stream.is_some());
  let mut out = String::with_capacity(4096);
  out.push_str(HEADER);
  out.push_str("use core::future::Future;\n");
  if has_ip {
    out.push_str("use std::net::IpAddr;\n");
  }
  if any_stream {
    out.push('\n');
    out.push_str("use crate::stream::Page;\n");
  }
  out.push('\n');
  emit_row_alias_li(&mut out, site0_fn_li.iter());
  out.push_str(
    "/// Generated raw control-plane SQL contract derived from `site0` SQL modules.\npub trait Site0Raw {\n  type Err;\n\n",
  );
  for plan in site0_fn_li {
    let shape = classify_shape(catalog, plan);
    let _ = writeln!(out, "  {};", format_sig(plan, shape));
  }
  out.push_str("}\n");
  out
}

fn collect_fn_export_item_li<'a>(
  fn_li: impl IntoIterator<Item = &'a FnPlan>,
  extra_trait: &str,
) -> Vec<String> {
  let mut item_li = Vec::new();
  for p in fn_li {
    if wide(p) {
      item_li.push(arg_name(p));
    }
    if row_alias_col_li(&p.ret).is_some() {
      item_li.push(row_alias_name(&p.name));
    }
    if p.stream.is_some() {
      item_li.push(cursor_alias_name(&p.name));
    }
  }
  item_li.push(extra_trait.to_owned());
  item_li
}

fn site0_raw_import_line(site0_fn_li: &[FnPlan]) -> String {
  let item_li = collect_fn_export_item_li(site0_fn_li.iter(), "Site0Raw");
  let mut out = format!("use base0_trait::site0_raw::{{{}}};\n", item_li.join(", "));
  if site0_fn_li.iter().any(|f| f.stream.is_some()) {
    out.push_str("use base0_trait::stream::Page;\n");
  }
  out
}

/// Emit `pg/src/raw_gen.rs` implementing `Site0Raw` for `crate::Base0<C>`.
pub(crate) fn emit_site0_pg_rs(catalog: &Catalog, site0_fn_li: &[FnPlan]) -> String {
  let fn_ref_li: Vec<&FnPlan> = site0_fn_li.iter().collect();
  let used = UsedWrapper::scan(&fn_ref_li);
  let has_ip = uses_ip(site0_fn_li.iter());

  let mut out = String::with_capacity(6144);
  out.push_str(HEADER);
  if has_ip {
    out.push_str("use std::net::IpAddr;\n\n");
  }
  out.push_str("use base0_sql::site0;\n");
  out.push_str(&site0_raw_import_line(site0_fn_li));
  out.push_str("use hipg::Conn;\n");
  used.emit_pgext_import(&mut out, "", "hipg::");
  out.push_str("\nuse crate::{Base0, Error, error::PgResExt};\n\n");
  out.push_str("impl<C: Conn> Site0Raw for Base0<C> {\n  type Err = Error;\n\n");
  for plan in site0_fn_li {
    let shape = classify_shape(catalog, plan);
    let _ = writeln!(out, "  {} {{", format_async_sig(plan, shape, "Error"));
    emit_pg_body(
      &mut out,
      plan,
      shape,
      PgBodySpec {
        client_expr: "self.client",
        sql_mod: "site0",
        map_err_suffix: ".pg()",
        limit_err_ctor: "Error::InvalidVal",
        indent: "    ",
      },
    );
    out.push_str("  }\n\n");
  }
  out.push_str("}\n");
  out
}

/// Emit `kv/src/kv_gen.rs` containing `VER`/`LIB`/`Func` constants and `Site0Raw` impl for `crate::Base0`.
pub(crate) fn emit_site0_kv_rs(
  catalog: &Catalog,
  site0_fn_li: &[FnPlan],
  site0_ver: u32,
  layout_hash: &str,
  lua_code: &str,
  lua_include: &str,
  mig_lib: Option<(&str, &str)>,
) -> String {
  let fn_ref_li: Vec<&FnPlan> = site0_fn_li.iter().collect();
  let used = UsedWrapper::scan(&fn_ref_li);
  let has_ip = uses_ip(site0_fn_li.iter());

  let mut out = String::with_capacity(8192);
  out.push_str(HEADER);
  if has_ip {
    out.push_str("use std::net::IpAddr;\n\n");
  }
  out.push_str(&site0_raw_import_line(site0_fn_li));
  out.push_str("use hivk::{Func, FuncLib};\n");
  used.emit_hivk_bin_import(&mut out, "");
  out.push('\n');
  emit_kv_const_body(
    &mut out,
    &KvConstSpec {
      lib: "base0",
      ver: site0_ver,
      layout_hash,
      lua_code,
      lua_include: Some(lua_include),
      mig_lib,
    },
    site0_fn_li,
    "",
  );
  out.push_str("\nuse crate::{Base0, Error, error::KvResExt};\n\n");
  emit_kv_row_alias_li(&mut out, site0_fn_li, "");
  out.push_str("impl Site0Raw for Base0 {\n  type Err = Error;\n\n");
  for plan in site0_fn_li {
    let shape = classify_shape(catalog, plan);
    let _ = writeln!(out, "  {} {{", format_async_sig(plan, shape, "Error"));
    emit_kv_body(
      &mut out,
      plan,
      shape,
      KvBodySpec {
        client_expr: "self.kv",
        const_prefix: "",
        map_err_suffix: ".kv()",
        limit_err_ctor: "Error::InvalidVal",
        indent: "    ",
      },
    );
    out.push_str("  }\n\n");
  }
  out.push_str("}\n");
  out
}
