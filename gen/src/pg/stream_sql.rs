use std::fmt::Write;

use ihash::{HashMap, HashMapExt};
use itoa::Buffer as ItoaBuf;

use crate::{
  kv::plan::{StreamKeyCol, StreamPlan},
  sql::ast::{
    BinOp, Expr, FnDecl, FnRet, OrderItem, SelectItem, SelectStmt, SqlType, Stmt, TableRef,
  },
};

/// Render static PostgreSQL `*_FIRST` and `*_NEXT` queries for a `-- @stream` function.
/// Parameter placeholders: `$1..=$N` biz params, `$<N+1>` `LIMIT`, `$<N+2>..` keyset cursor.
pub(crate) fn render_stream_sql(
  decl: &FnDecl,
  stream: &StreamPlan,
  ddl: &mut String,
) -> (String, String) {
  let Stmt::Select(sel) = decl.body.as_ref() else {
    unreachable!("validated stream SELECT");
  };
  let mut param_map = HashMap::with_capacity(decl.param_li.len());
  for (i, p) in decl.param_li.iter().enumerate() {
    param_map.insert(p.name.as_str(), (i as u32) + 1);
  }
  let lim_slot = (decl.param_li.len() as u32) + 1;
  let cur_start = lim_slot + 1;

  let first = render_stream_select(sel, stream, &param_map, lim_slot, None);
  let next = render_stream_select(sel, stream, &param_map, lim_slot, Some(cur_start));
  let mut input: Vec<_> = decl.param_li.iter().map(|p| pg_type_name(p.ty)).collect();
  input.push("BIGINT");
  let mut output: Vec<_> = match &decl.ret {
    FnRet::Table(col_li) => col_li.iter().map(|c| c.ty).collect(),
    FnRet::SetOf(ty) => vec![*ty],
    _ => unreachable!("validated stream return type"),
  };
  output.extend(
    stream
      .key_li
      .iter()
      .filter(|k| k.proj_idx.is_none())
      .map(|k| k.ty),
  );
  let ret = output
    .iter()
    .enumerate()
    .map(|(i, ty)| format!("c{i} {}", pg_type_name(*ty)))
    .collect::<Vec<_>>()
    .join(", ");
  let mut wrap = |suffix: &str, arg: &[&str], body: &str| {
    let name = format!("{}_{suffix}", decl.name);
    let escaped = body.replace('\'', "''");
    let _ = writeln!(
      ddl,
      "CREATE OR REPLACE FUNCTION {name}({}) RETURNS TABLE({ret}) LANGUAGE sql STABLE AS '{escaped}';",
      arg.join(", ")
    );
    let slot = (1..=arg.len())
      .map(|i| format!("${i}"))
      .collect::<Vec<_>>()
      .join(", ");
    format!("SELECT * FROM public.{name}({slot});")
  };
  let first_call = wrap("first", &input, &first);
  input.extend(stream.key_li.iter().map(|k| pg_type_name(k.ty)));
  (first_call, wrap("next", &input, &next))
}

fn render_stream_select(
  sel: &SelectStmt,
  stream: &StreamPlan,
  param_map: &HashMap<&str, u32>,
  lim_slot: u32,
  cur_start: Option<u32>,
) -> String {
  let mut out = String::with_capacity(256);
  let mut ibuf = ItoaBuf::new();
  out.push_str("SELECT ");
  if sel.distinct {
    out.push_str("DISTINCT ");
  }

  let mut first_item = true;
  for item in &sel.proj_li {
    if !first_item {
      out.push_str(", ");
    }
    first_item = false;
    render_select_item(&mut out, item, param_map);
  }
  for k in &stream.key_li {
    if k.proj_idx.is_none() {
      if !first_item {
        out.push_str(", ");
      }
      first_item = false;
      render_col_ref(&mut out, k);
    }
  }

  if !sel.from_li.is_empty() {
    out.push_str(" FROM ");
    render_from_li(&mut out, &sel.from_li, param_map);
  }

  let keyset = cur_start.map(|base| render_keyset_pred(stream, base));
  match (&sel.where_pred, &keyset) {
    (Some(wp), Some(ks)) => {
      out.push_str(" WHERE (");
      render_expr(&mut out, wp, param_map);
      out.push_str(") AND ");
      out.push_str(ks);
    }
    (Some(wp), None) => {
      out.push_str(" WHERE ");
      render_expr(&mut out, wp, param_map);
    }
    (None, Some(ks)) => {
      out.push_str(" WHERE ");
      out.push_str(ks);
    }
    (None, None) => {}
  }

  if !sel.order_li.is_empty() {
    out.push_str(" ORDER BY ");
    for (idx, ord) in sel.order_li.iter().enumerate() {
      if idx > 0 {
        out.push_str(", ");
      }
      render_order_item(&mut out, ord, param_map);
    }
  }

  out.push_str(" LIMIT $");
  out.push_str(ibuf.format(lim_slot));
  out.push(';');
  out
}

fn render_col_ref(out: &mut String, k: &StreamKeyCol) {
  if let Expr::Col {
    qualifier: Some(q),
    name,
  } = &k.expr
  {
    let _ = write!(out, "{q}.{name}");
  } else {
    out.push_str(&k.col);
  }
}

fn render_keyset_pred(stream: &StreamPlan, cur_base: u32) -> String {
  let mut out = String::with_capacity(64);
  let mut ibuf = ItoaBuf::new();
  if stream.uniform_dir {
    let op = if stream.key_li[0].desc { "<" } else { ">" };
    if stream.key_li.len() == 1 {
      out.push('(');
      render_col_ref(&mut out, &stream.key_li[0]);
      out.push(' ');
      out.push_str(op);
      out.push_str(" $");
      out.push_str(ibuf.format(cur_base));
      out.push(')');
    } else {
      out.push('(');
      for (i, k) in stream.key_li.iter().enumerate() {
        if i > 0 {
          out.push_str(", ");
        }
        render_col_ref(&mut out, k);
      }
      out.push_str(") ");
      out.push_str(op);
      out.push_str(" (");
      for i in 0..stream.key_li.len() {
        if i > 0 {
          out.push_str(", ");
        }
        out.push('$');
        out.push_str(ibuf.format(cur_base + i as u32));
      }
      out.push(')');
    }
    return out;
  }

  out.push('(');
  for depth in 0..stream.key_li.len() {
    if depth > 0 {
      out.push_str(" OR ");
    }
    out.push('(');
    for (prev, prev_col) in stream.key_li.iter().enumerate().take(depth) {
      render_col_ref(&mut out, prev_col);
      out.push_str(" = $");
      out.push_str(ibuf.format(cur_base + prev as u32));
      out.push_str(" AND ");
    }
    let k = &stream.key_li[depth];
    render_col_ref(&mut out, k);
    out.push_str(if k.desc { " < $" } else { " > $" });
    out.push_str(ibuf.format(cur_base + depth as u32));
    out.push(')');
  }
  out.push(')');
  out
}

pub(super) fn render_from_li(
  out: &mut String,
  from_li: &[TableRef],
  param_map: &HashMap<&str, u32>,
) {
  for (idx, tr) in from_li.iter().enumerate() {
    if idx > 0 {
      out.push_str(if tr.join_on.is_some() { " JOIN " } else { ", " });
    }
    out.push_str("public.");
    out.push_str(&tr.name);
    if let Some(alias) = &tr.alias {
      out.push_str(" AS ");
      out.push_str(alias);
    }
    if let Some(on_pred) = &tr.join_on {
      out.push_str(" ON ");
      render_expr(out, on_pred, param_map);
    }
  }
}

pub(super) fn render_select_item(
  out: &mut String,
  item: &SelectItem,
  param_map: &HashMap<&str, u32>,
) {
  render_expr(out, &item.expr, param_map);
  if let Some(alias) = &item.alias {
    out.push_str(" AS ");
    out.push_str(alias);
  }
}

pub(super) fn render_order_item(out: &mut String, ord: &OrderItem, param_map: &HashMap<&str, u32>) {
  render_expr(out, &ord.expr, param_map);
  out.push_str(if ord.asc { " ASC" } else { " DESC" });
  if ord.nulls_first != !ord.asc {
    out.push_str(if ord.nulls_first {
      " NULLS FIRST"
    } else {
      " NULLS LAST"
    });
  }
}

fn render_subquery_select(out: &mut String, sel: &SelectStmt, param_map: &HashMap<&str, u32>) {
  out.push_str("SELECT ");
  if sel.distinct {
    out.push_str("DISTINCT ");
  }
  for (idx, item) in sel.proj_li.iter().enumerate() {
    if idx > 0 {
      out.push_str(", ");
    }
    render_select_item(out, item, param_map);
  }
  if !sel.from_li.is_empty() {
    out.push_str(" FROM ");
    render_from_li(out, &sel.from_li, param_map);
  }
  if let Some(wp) = &sel.where_pred {
    out.push_str(" WHERE ");
    render_expr(out, wp, param_map);
  }
  if !sel.group_by_li.is_empty() {
    out.push_str(" GROUP BY ");
    for (idx, g) in sel.group_by_li.iter().enumerate() {
      if idx > 0 {
        out.push_str(", ");
      }
      render_expr(out, g, param_map);
    }
  }
  if !sel.order_li.is_empty() {
    out.push_str(" ORDER BY ");
    for (idx, ord) in sel.order_li.iter().enumerate() {
      if idx > 0 {
        out.push_str(", ");
      }
      render_order_item(out, ord, param_map);
    }
  }
  if let Some(lim) = &sel.limit {
    out.push_str(" LIMIT ");
    render_expr(out, lim, param_map);
  }
  if let Some(off) = &sel.offset {
    out.push_str(" OFFSET ");
    render_expr(out, off, param_map);
  }
}

fn render_stmt(out: &mut String, stmt: &Stmt, param_map: &HashMap<&str, u32>) {
  match stmt {
    Stmt::Select(sel) => render_subquery_select(out, sel, param_map),
    Stmt::With { .. } | Stmt::Insert { .. } | Stmt::Update { .. } | Stmt::Delete { .. } => {
      unreachable!("unexpected non-SELECT subquery in stream SQL")
    }
  }
}

pub(super) fn render_expr(out: &mut String, expr: &Expr, param_map: &HashMap<&str, u32>) {
  let mut ibuf = ItoaBuf::new();
  match expr {
    Expr::Param(idx) => {
      out.push('$');
      out.push_str(ibuf.format(*idx));
    }
    Expr::Col { qualifier, name } => {
      if qualifier.is_none()
        && let Some(&idx) = param_map.get(name.as_str())
      {
        out.push('$');
        out.push_str(ibuf.format(idx));
        return;
      }
      if let Some(q) = qualifier {
        out.push_str(q);
        out.push('.');
      }
      out.push_str(name);
    }
    Expr::Int(v) => out.push_str(ibuf.format(*v)),
    Expr::Str(s) => {
      out.push('\'');
      for ch in s.chars() {
        if ch == '\'' {
          out.push_str("''");
        } else {
          out.push(ch);
        }
      }
      out.push('\'');
    }
    Expr::Bool(b) => out.push_str(if *b { "TRUE" } else { "FALSE" }),
    Expr::Null => out.push_str("NULL"),
    Expr::Neg(inner) => {
      out.push('-');
      render_atom(out, inner, param_map);
    }
    Expr::Not(inner) => {
      out.push_str("NOT ");
      render_atom(out, inner, param_map);
    }
    Expr::Cast { expr, ty } => {
      if ty.integer() {
        match expr.as_ref() {
          Expr::Int(v) => {
            let _ = write!(out, "'{v}'::{}", pg_type_name(*ty));
            return;
          }
          Expr::Neg(inner) => {
            if let Expr::Int(v) = inner.as_ref() {
              let _ = write!(out, "'-{v}'::{}", pg_type_name(*ty));
              return;
            }
          }
          _ => {}
        }
      }
      render_atom(out, expr, param_map);
      out.push_str("::");
      out.push_str(pg_type_name(*ty));
    }
    Expr::Call { name, arg_li } => {
      out.push_str(name);
      out.push('(');
      for (i, a) in arg_li.iter().enumerate() {
        if i > 0 {
          out.push_str(", ");
        }
        render_expr(out, a, param_map);
      }
      out.push(')');
    }
    Expr::CountDistinct(arg) => {
      out.push_str("count(DISTINCT ");
      render_expr(out, arg, param_map);
      out.push(')');
    }
    Expr::Binary { op, lhs, rhs } => {
      let wrap_lhs =
        matches!(op, BinOp::And) && matches!(lhs.as_ref(), Expr::Binary { op: BinOp::Or, .. });
      let wrap_rhs =
        matches!(op, BinOp::And) && matches!(rhs.as_ref(), Expr::Binary { op: BinOp::Or, .. });
      if wrap_lhs {
        out.push('(');
      }
      render_expr(out, lhs, param_map);
      if wrap_lhs {
        out.push(')');
      }
      out.push(' ');
      out.push_str(bin_op_sql(*op));
      out.push(' ');
      if wrap_rhs {
        out.push('(');
      }
      render_expr(out, rhs, param_map);
      if wrap_rhs {
        out.push(')');
      }
    }
    Expr::IsNull { expr, negated } => {
      render_atom(out, expr, param_map);
      out.push_str(if *negated { " IS NOT NULL" } else { " IS NULL" });
    }
    Expr::In {
      expr,
      list,
      negated,
    } => {
      render_atom(out, expr, param_map);
      out.push_str(if *negated { " NOT IN (" } else { " IN (" });
      for (i, item) in list.iter().enumerate() {
        if i > 0 {
          out.push_str(", ");
        }
        render_expr(out, item, param_map);
      }
      out.push(')');
    }
    Expr::Tuple(li) => {
      out.push('(');
      for (i, item) in li.iter().enumerate() {
        if i > 0 {
          out.push_str(", ");
        }
        render_expr(out, item, param_map);
      }
      out.push(')');
    }
    Expr::Subquery(sub) => {
      out.push('(');
      render_stmt(out, sub, param_map);
      out.push(')');
    }
    Expr::Exists(sub) => {
      out.push_str("EXISTS (");
      render_stmt(out, sub, param_map);
      out.push(')');
    }
    Expr::NowEpoch => out.push_str("FLOOR(EXTRACT(EPOCH FROM now()))::BIGINT"),
  }
}

pub(super) fn render_atom(out: &mut String, expr: &Expr, param_map: &HashMap<&str, u32>) {
  let paren = matches!(
    expr,
    Expr::Binary { .. } | Expr::IsNull { .. } | Expr::In { .. }
  );
  if paren {
    out.push('(');
  }
  render_expr(out, expr, param_map);
  if paren {
    out.push(')');
  }
}

pub(super) const fn bin_op_sql(op: BinOp) -> &'static str {
  match op {
    BinOp::Eq => "=",
    BinOp::Ne => "<>",
    BinOp::Lt => "<",
    BinOp::Le => "<=",
    BinOp::Gt => ">",
    BinOp::Ge => ">=",
    BinOp::Add => "+",
    BinOp::Sub => "-",
    BinOp::Concat => "||",
    BinOp::And => "AND",
    BinOp::Or => "OR",
  }
}

pub(crate) const fn pg_type_name(ty: SqlType) -> &'static str {
  match ty {
    SqlType::U8 => "u8",
    SqlType::U32 => "u32",
    SqlType::U64 => "u64",
    SqlType::U128 => "u128",
    SqlType::I64 => "BIGINT",
    SqlType::I128 => "i128",
    SqlType::Bool => "BOOLEAN",
    SqlType::Text => "TEXT",
    SqlType::Bytea => "BYTEA",
    SqlType::Inet => "INET",
  }
}
