use std::fmt::Write;

use ihash::{HashMap, HashMapExt, HashSet};
use itoa::Buffer as ItoaBuf;

use super::{
  PlanEntry,
  stream_sql::{
    bin_op_sql, pg_type_name, render_expr as render_ast_expr, render_from_li, render_order_item,
  },
};
use crate::{
  kv::{
    plan::{
      BoundDelete, BoundExpr, BoundInsertSource, BoundSelect, BoundStmt, BoundUpdate, CountCombine,
      CountConst, CountGroupProj, CountLookup, CountLookupKind, CountPred, CountQueryPlan,
      CountViewDef, CountViewKind, GroupOrderTarget, RangeBound, TableStep, count::CountViewSpec,
      param::BoundConflictAction,
    },
    schema::{Catalog, TableDef},
  },
  lock::count_view_slug,
  span::Span,
  sql::ast::{
    BinOp, ConflictAction, Expr, FnDecl, FnRet, InsertSource, SelectItem, SelectStmt, SqlType,
    Stmt, Volatility,
  },
};

const CNT_HEADER: &str = "-- DON'T EDIT , GEN BY base0_gen\n";
const RANGE_SHIFT_LO: i32 = 10;
const RANGE_SHIFT_HI: i32 = 20;
const U8_SHIFT: i32 = 4;

/// Generated PostgreSQL DDL/triggers and rewritten count-query functions.
pub struct PgCntSql {
  pub ddl: String,
  pub fn_sql: String,
}

#[inline]
fn view_slug(view: &CountViewDef) -> String {
  count_view_slug(matches!(view.kind, CountViewKind::TableTotal), &view.name)
}

#[inline]
fn cnt_table_name(view: &CountViewDef) -> String {
  format!("_cnt_{}", view_slug(view))
}

#[inline]
fn cnt_ref_table_name(view: &CountViewDef) -> String {
  format!("_cnt_ref_{}", view_slug(view))
}

#[inline]
fn cnt_rng_table_name(view: &CountViewDef, level: u8) -> String {
  format!("_cnt_rng_{}_l{level}", view_slug(view))
}

#[inline]
fn cnt_rng_fn_name(view: &CountViewDef) -> String {
  format!("_cnt_rng_get_{}", view_slug(view))
}

#[inline]
fn view_uses_null_distinct_keys(tbl: &TableDef, view: &CountViewDef) -> bool {
  view.include_null_key
    && view
      .key_col_li
      .iter()
      .any(|cname| tbl.col(cname).is_some_and(|c| !c.not_null))
}

#[inline]
fn push_pg_str_lit(out: &mut String, s: &str) {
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

fn push_count_const(out: &mut String, ty: SqlType, c: &CountConst) {
  match c {
    CountConst::Bool(b) => out.push_str(if *b { "TRUE" } else { "FALSE" }),
    CountConst::Int(v) => {
      let _ = write!(out, "'{v}'::{}", pg_type_name(ty));
    }
    CountConst::UInt(v) => {
      let _ = write!(out, "'{v}'::{}", pg_type_name(ty));
    }
    CountConst::Str(s) => {
      push_pg_str_lit(out, s);
      let _ = write!(out, "::{}", pg_type_name(ty));
    }
  }
}

fn push_col_ref(out: &mut String, alias: Option<&str>, col: &str) {
  if let Some(a) = alias {
    out.push_str(a);
    out.push('.');
  }
  out.push_str(col);
}

fn render_pred_cond(out: &mut String, tbl: &TableDef, pred: &CountPred, alias: Option<&str>) {
  let col_ty = tbl.col(pred.col()).expect("validated pred col").ty;
  match pred {
    CountPred::Eq(c, v) => {
      push_col_ref(out, alias, c);
      out.push_str(" = ");
      push_count_const(out, col_ty, v);
    }
    CountPred::Ne(c, v) => {
      push_col_ref(out, alias, c);
      out.push_str(" <> ");
      push_count_const(out, col_ty, v);
    }
    CountPred::Lt(c, v) => {
      push_col_ref(out, alias, c);
      out.push_str(" < ");
      push_count_const(out, col_ty, v);
    }
    CountPred::Le(c, v) => {
      push_col_ref(out, alias, c);
      out.push_str(" <= ");
      push_count_const(out, col_ty, v);
    }
    CountPred::Gt(c, v) => {
      push_col_ref(out, alias, c);
      out.push_str(" > ");
      push_count_const(out, col_ty, v);
    }
    CountPred::Ge(c, v) => {
      push_col_ref(out, alias, c);
      out.push_str(" >= ");
      push_count_const(out, col_ty, v);
    }
    CountPred::IsNull(c) => {
      push_col_ref(out, alias, c);
      out.push_str(" IS NULL");
    }
    CountPred::IsNotNull(c) => {
      push_col_ref(out, alias, c);
      out.push_str(" IS NOT NULL");
    }
    CountPred::In(c, v_li) => {
      push_col_ref(out, alias, c);
      out.push_str(" IN (");
      for (i, v) in v_li.iter().enumerate() {
        if i > 0 {
          out.push_str(", ");
        }
        push_count_const(out, col_ty, v);
      }
      out.push(')');
    }
    CountPred::NotIn(c, v_li) => {
      push_col_ref(out, alias, c);
      out.push_str(" NOT IN (");
      for (i, v) in v_li.iter().enumerate() {
        if i > 0 {
          out.push_str(", ");
        }
        push_count_const(out, col_ty, v);
      }
      out.push(')');
    }
  }
}

fn build_row_filter_sql(
  tbl: &TableDef,
  view: &CountViewDef,
  alias: Option<&str>,
) -> Option<String> {
  let mut parts: Vec<String> = Vec::with_capacity(view.pred_li.len() + view.key_col_li.len() + 1);
  for p in &view.pred_li {
    let mut s = String::new();
    render_pred_cond(&mut s, tbl, p, alias);
    parts.push(s);
  }
  if !view.include_null_key {
    for k in &view.key_col_li {
      if tbl.col(k).is_some_and(|c| !c.not_null) {
        let mut s = String::new();
        push_col_ref(&mut s, alias, k);
        s.push_str(" IS NOT NULL");
        parts.push(s);
      }
    }
  }
  match &view.kind {
    CountViewKind::Range { range_col } => {
      if tbl.col(range_col).is_some_and(|c| !c.not_null) {
        let mut s = String::new();
        push_col_ref(&mut s, alias, range_col);
        s.push_str(" IS NOT NULL");
        parts.push(s);
      }
    }
    CountViewKind::Distinct { distinct_col } => {
      if tbl.col(distinct_col).is_some_and(|c| !c.not_null) {
        let mut s = String::new();
        push_col_ref(&mut s, alias, distinct_col);
        s.push_str(" IS NOT NULL");
        parts.push(s);
      }
    }
    CountViewKind::TableTotal | CountViewKind::GlobalFiltered | CountViewKind::GroupHash => {}
  }
  if parts.is_empty() {
    None
  } else {
    Some(parts.join(" AND "))
  }
}

#[inline]
fn where_clause(cond: Option<&str>) -> String {
  match cond {
    Some(c) => format!(" WHERE {c}"),
    None => String::new(),
  }
}

fn emit_key_cols_ddl(out: &mut String, tbl: &TableDef, cols: &[String], allow_null: bool) {
  for col_name in cols {
    let col = tbl.col(col_name).expect("validated key col");
    let null_kw = if allow_null && !col.not_null {
      ""
    } else {
      " NOT NULL"
    };
    let _ = writeln!(out, "  {col_name} {}{null_kw},", pg_type_name(col.ty));
  }
}

fn format_key_join_eq(
  tbl: &TableDef,
  cols: &[String],
  left_alias: &str,
  right_alias: &str,
  null_distinct: bool,
) -> String {
  cols
    .iter()
    .map(|c| {
      let col = tbl.col(c).expect("validated key col");
      if null_distinct && !col.not_null {
        format!("{left_alias}.{c} IS NOT DISTINCT FROM {right_alias}.{c}")
      } else {
        format!("{left_alias}.{c} = {right_alias}.{c}")
      }
    })
    .collect::<Vec<_>>()
    .join(" AND ")
}

fn emit_trigger_bind(
  out: &mut String,
  table: &str,
  trig_prefix: &str,
  fn_prefix: &str,
  with_update: bool,
) {
  let _ = writeln!(
    out,
    "DROP TRIGGER IF EXISTS {trig_prefix}_i ON public.{table};\n\
     CREATE TRIGGER {trig_prefix}_i AFTER INSERT ON public.{table}\n\
     REFERENCING NEW TABLE AS _n FOR EACH STATEMENT EXECUTE FUNCTION {fn_prefix}_i();"
  );
  let _ = writeln!(
    out,
    "DROP TRIGGER IF EXISTS {trig_prefix}_d ON public.{table};\n\
     CREATE TRIGGER {trig_prefix}_d AFTER DELETE ON public.{table}\n\
     REFERENCING OLD TABLE AS _o FOR EACH STATEMENT EXECUTE FUNCTION {fn_prefix}_d();"
  );
  if with_update {
    let _ = writeln!(
      out,
      "DROP TRIGGER IF EXISTS {trig_prefix}_u ON public.{table};\n\
       CREATE TRIGGER {trig_prefix}_u AFTER UPDATE ON public.{table}\n\
       REFERENCING OLD TABLE AS _o NEW TABLE AS _n FOR EACH STATEMENT EXECUTE FUNCTION {fn_prefix}_u();"
    );
  }
  let _ = writeln!(
    out,
    "DROP TRIGGER IF EXISTS {trig_prefix}_t ON public.{table};\n\
     CREATE TRIGGER {trig_prefix}_t AFTER TRUNCATE ON public.{table}\n\
     FOR EACH STATEMENT EXECUTE FUNCTION {fn_prefix}_t();"
  );
}

fn emit_table_total_ddl(out: &mut String, view: &CountViewDef) {
  let ct = cnt_table_name(view);
  let slug = view_slug(view);
  let tbl_name = &view.table;
  let tg = format!("_cnt_{slug}_tg");
  let fnp = format!("_cnt_{slug}_fn");

  let _ = writeln!(
    out,
    "CREATE TABLE IF NOT EXISTS {ct} (\n  \
       _c_b SMALLINT PRIMARY KEY,\n  \
       _c_n BIGINT NOT NULL DEFAULT 0\n\
     );\n\
     INSERT INTO {ct} (_c_b, _c_n)\n\
     SELECT 0, (SELECT count(*)::BIGINT FROM public.{tbl_name})\n\
     WHERE NOT EXISTS (SELECT 1 FROM {ct});\n\
     INSERT INTO {ct} (_c_b, _c_n)\n\
     SELECT i, 0 FROM generate_series(0, 15) AS i\n\
     ON CONFLICT (_c_b) DO NOTHING;"
  );

  let _ = writeln!(
    out,
    "CREATE OR REPLACE FUNCTION {fnp}_i() RETURNS TRIGGER LANGUAGE plpgsql AS $$\n\
     DECLARE _d BIGINT;\n\
     BEGIN\n  \
       SELECT count(*)::BIGINT INTO _d FROM _n;\n  \
       IF _d > 0 THEN\n    \
         UPDATE {ct} SET _c_n = _c_n + _d WHERE _c_b = (pg_backend_pid() & 15);\n  \
       END IF;\n  \
       RETURN NULL;\n\
     END;\n\
     $$;\n\
     CREATE OR REPLACE FUNCTION {fnp}_d() RETURNS TRIGGER LANGUAGE plpgsql AS $$\n\
     DECLARE _d BIGINT;\n\
     BEGIN\n  \
       SELECT count(*)::BIGINT INTO _d FROM _o;\n  \
       IF _d > 0 THEN\n    \
         UPDATE {ct} SET _c_n = _c_n - _d WHERE _c_b = (pg_backend_pid() & 15);\n  \
       END IF;\n  \
       RETURN NULL;\n\
     END;\n\
     $$;\n\
     CREATE OR REPLACE FUNCTION {fnp}_t() RETURNS TRIGGER LANGUAGE plpgsql AS $$\n\
     BEGIN\n  \
       UPDATE {ct} SET _c_n = 0;\n  \
       RETURN NULL;\n\
     END;\n\
     $$;"
  );
  emit_trigger_bind(out, tbl_name, &tg, &fnp, false);
  out.push('\n');
}

fn emit_global_filtered_ddl(out: &mut String, tbl: &TableDef, view: &CountViewDef) {
  let ct = cnt_table_name(view);
  let slug = view_slug(view);
  let tbl_name = &view.table;
  let tg = format!("{ct}_tg");
  let fnp = format!("_cnt_{slug}_fn");

  let base_wh = where_clause(build_row_filter_sql(tbl, view, None).as_deref());
  let n_wh = where_clause(build_row_filter_sql(tbl, view, Some("_n")).as_deref());
  let o_wh = where_clause(build_row_filter_sql(tbl, view, Some("_o")).as_deref());

  let _ = writeln!(
    out,
    "CREATE TABLE IF NOT EXISTS {ct} (\n  \
       _c_k SMALLINT PRIMARY KEY DEFAULT 0,\n  \
       _c_n BIGINT NOT NULL DEFAULT 0\n\
     );\n\
     INSERT INTO {ct} (_c_k, _c_n)\n\
     SELECT 0, (SELECT count(*)::BIGINT FROM public.{tbl_name}{base_wh})\n\
     WHERE NOT EXISTS (SELECT 1 FROM {ct});"
  );

  let _ = writeln!(
    out,
    "CREATE OR REPLACE FUNCTION {fnp}_i() RETURNS TRIGGER LANGUAGE plpgsql AS $$\n\
     DECLARE _d BIGINT;\n\
     BEGIN\n  \
       SELECT count(*)::BIGINT INTO _d FROM _n{n_wh};\n  \
       IF _d <> 0 THEN\n    \
         UPDATE {ct} SET _c_n = _c_n + _d WHERE _c_k = 0;\n  \
       END IF;\n  \
       RETURN NULL;\n\
     END;\n\
     $$;\n\
     CREATE OR REPLACE FUNCTION {fnp}_d() RETURNS TRIGGER LANGUAGE plpgsql AS $$\n\
     DECLARE _d BIGINT;\n\
     BEGIN\n  \
       SELECT count(*)::BIGINT INTO _d FROM _o{o_wh};\n  \
       IF _d <> 0 THEN\n    \
         UPDATE {ct} SET _c_n = _c_n - _d WHERE _c_k = 0;\n  \
       END IF;\n  \
       RETURN NULL;\n\
     END;\n\
     $$;\n\
     CREATE OR REPLACE FUNCTION {fnp}_u() RETURNS TRIGGER LANGUAGE plpgsql AS $$\n\
     DECLARE _d BIGINT;\n\
     BEGIN\n  \
       SELECT (SELECT count(*)::BIGINT FROM _n{n_wh}) - (SELECT count(*)::BIGINT FROM _o{o_wh}) INTO _d;\n  \
       IF _d <> 0 THEN\n    \
         UPDATE {ct} SET _c_n = _c_n + _d WHERE _c_k = 0;\n  \
       END IF;\n  \
       RETURN NULL;\n\
     END;\n\
     $$;\n\
     CREATE OR REPLACE FUNCTION {fnp}_t() RETURNS TRIGGER LANGUAGE plpgsql AS $$\n\
     BEGIN\n  \
       UPDATE {ct} SET _c_n = 0 WHERE _c_k = 0;\n  \
       RETURN NULL;\n\
     END;\n\
     $$;"
  );
  emit_trigger_bind(out, tbl_name, &tg, &fnp, true);
  out.push('\n');
}

fn emit_group_hash_ddl(out: &mut String, tbl: &TableDef, view: &CountViewDef) {
  let ct = cnt_table_name(view);
  let slug = view_slug(view);
  let tbl_name = &view.table;
  let tg = format!("{ct}_tg");
  let fnp = format!("_cnt_{slug}_fn");

  let null_distinct = view_uses_null_distinct_keys(tbl, view);
  let key_csv = view.key_col_li.join(", ");
  let base_wh = where_clause(build_row_filter_sql(tbl, view, None).as_deref());
  let n_wh = where_clause(build_row_filter_sql(tbl, view, Some("_n")).as_deref());
  let o_wh = where_clause(build_row_filter_sql(tbl, view, Some("_o")).as_deref());
  let join_eq = format_key_join_eq(tbl, &view.key_col_li, "_t", "_d", null_distinct);

  let _ = writeln!(out, "CREATE TABLE IF NOT EXISTS {ct} (");
  emit_key_cols_ddl(out, tbl, &view.key_col_li, null_distinct);
  let _ = writeln!(out, "  _c_n BIGINT NOT NULL DEFAULT 0,");
  if null_distinct {
    let _ = writeln!(
      out,
      "  CONSTRAINT {ct}_uq UNIQUE NULLS NOT DISTINCT ({key_csv})\n);"
    );
  } else {
    let _ = writeln!(out, "  PRIMARY KEY ({key_csv})\n);");
  }
  let _ = writeln!(
    out,
    "INSERT INTO {ct} ({key_csv}, _c_n)\n\
     SELECT {key_csv}, count(*)::BIGINT FROM public.{tbl_name}{base_wh}\n\
     GROUP BY {key_csv}\n\
     ON CONFLICT ({key_csv}) DO NOTHING;"
  );

  let _ = writeln!(
    out,
    "CREATE OR REPLACE FUNCTION {fnp}_i() RETURNS TRIGGER LANGUAGE plpgsql AS $$\n\
     BEGIN\n  \
       INSERT INTO {ct} ({key_csv}, _c_n)\n  \
       SELECT {key_csv}, count(*)::BIGINT FROM _n{n_wh}\n  \
       GROUP BY {key_csv}\n  \
       ON CONFLICT ({key_csv}) DO UPDATE SET _c_n = {ct}._c_n + EXCLUDED._c_n;\n  \
       RETURN NULL;\n\
     END;\n\
     $$;\n\
     CREATE OR REPLACE FUNCTION {fnp}_d() RETURNS TRIGGER LANGUAGE plpgsql AS $$\n\
     BEGIN\n  \
       WITH _d AS (\n    \
         SELECT {key_csv}, count(*)::BIGINT AS _c FROM _o{o_wh} GROUP BY {key_csv}\n  \
       )\n  \
       UPDATE {ct} AS _t SET _c_n = _t._c_n - _d._c FROM _d WHERE {join_eq};\n  \
       DELETE FROM {ct} AS _t\n  \
       USING (SELECT DISTINCT {key_csv} FROM _o{o_wh}) AS _d\n  \
       WHERE _t._c_n <= 0 AND {join_eq};\n  \
       RETURN NULL;\n\
     END;\n\
     $$;\n\
     CREATE OR REPLACE FUNCTION {fnp}_u() RETURNS TRIGGER LANGUAGE plpgsql AS $$\n\
     BEGIN\n  \
       WITH _d AS (\n    \
         SELECT {key_csv}, sum(_delta)::BIGINT AS _delta FROM (\n      \
           SELECT {key_csv}, 1::BIGINT AS _delta FROM _n{n_wh}\n      \
           UNION ALL\n      \
           SELECT {key_csv}, -1::BIGINT AS _delta FROM _o{o_wh}\n    \
         ) AS _u\n    \
         GROUP BY {key_csv}\n    \
         HAVING sum(_delta)::BIGINT <> 0\n  \
       )\n  \
       INSERT INTO {ct} ({key_csv}, _c_n)\n  \
       SELECT {key_csv}, _delta FROM _d\n  \
       ON CONFLICT ({key_csv}) DO UPDATE SET _c_n = {ct}._c_n + EXCLUDED._c_n;\n  \
       DELETE FROM {ct} AS _t\n  \
       USING (SELECT DISTINCT {key_csv} FROM _o{o_wh}) AS _d\n  \
       WHERE _t._c_n <= 0 AND {join_eq};\n  \
       RETURN NULL;\n\
     END;\n\
     $$;\n\
     CREATE OR REPLACE FUNCTION {fnp}_t() RETURNS TRIGGER LANGUAGE plpgsql AS $$\n\
     BEGIN\n  \
       TRUNCATE {ct};\n  \
       RETURN NULL;\n\
     END;\n\
     $$;"
  );
  emit_trigger_bind(out, tbl_name, &tg, &fnp, true);
  out.push('\n');
}

fn emit_range_text_ddl(out: &mut String, tbl: &TableDef, view: &CountViewDef, range_col: &str) {
  let slug = view_slug(view);
  let l0 = cnt_rng_table_name(view, 0);
  let fn_get = cnt_rng_fn_name(view);
  let tbl_name = &view.table;
  let tg = format!("_cnt_rng_{slug}_tg");
  let fnp = format!("_cnt_rng_{slug}_fn");

  let key_prefix = if view.key_col_li.is_empty() {
    String::new()
  } else {
    format!("{}, ", view.key_col_li.join(", "))
  };
  let full_cols = format!("{key_prefix}_c_x");
  let src_cols = format!("{key_prefix}{range_col}");
  let base_wh = where_clause(build_row_filter_sql(tbl, view, None).as_deref());
  let n_wh = where_clause(build_row_filter_sql(tbl, view, Some("_n")).as_deref());
  let o_wh = where_clause(build_row_filter_sql(tbl, view, Some("_o")).as_deref());

  let mut join_parts: Vec<String> = view
    .key_col_li
    .iter()
    .map(|k| format!("_t.{k} = _d.{k}"))
    .collect();
  join_parts.push("_t._c_x = _d._c_x".to_owned());
  let join_eq = join_parts.join(" AND ");

  let _ = writeln!(out, "CREATE TABLE IF NOT EXISTS {l0} (");
  emit_key_cols_ddl(out, tbl, &view.key_col_li, false);
  let _ = writeln!(
    out,
    "  _c_x TEXT NOT NULL,\n  \
       _c_n BIGINT NOT NULL DEFAULT 0,\n  \
       PRIMARY KEY ({full_cols})\n\
     );\n\
     INSERT INTO {l0} ({full_cols}, _c_n)\n\
     SELECT {src_cols}, count(*)::BIGINT FROM public.{tbl_name}{base_wh}\n\
     GROUP BY {src_cols}\n\
     ON CONFLICT ({full_cols}) DO NOTHING;"
  );

  let src_as_x = if view.key_col_li.is_empty() {
    format!("{range_col} AS _c_x")
  } else {
    format!("{}, {range_col} AS _c_x", view.key_col_li.join(", "))
  };
  let _ = writeln!(
    out,
    "CREATE OR REPLACE FUNCTION {fnp}_i() RETURNS TRIGGER LANGUAGE plpgsql AS $$\n\
     BEGIN\n  \
       INSERT INTO {l0} ({full_cols}, _c_n)\n  \
       SELECT {src_cols}, count(*)::BIGINT FROM _n{n_wh}\n  \
       GROUP BY {src_cols}\n  \
       ON CONFLICT ({full_cols}) DO UPDATE SET _c_n = {l0}._c_n + EXCLUDED._c_n;\n  \
       RETURN NULL;\n\
     END;\n\
     $$;"
  );
  let _ = writeln!(
    out,
    "CREATE OR REPLACE FUNCTION {fnp}_d() RETURNS TRIGGER LANGUAGE plpgsql AS $$\n\
     BEGIN\n  \
       WITH _d AS (\n    \
         SELECT {src_as_x}, count(*)::BIGINT AS _c FROM _o{o_wh} GROUP BY {src_cols}\n  \
       )\n  \
       UPDATE {l0} AS _t SET _c_n = _t._c_n - _d._c FROM _d WHERE {join_eq};\n  \
       DELETE FROM {l0} AS _t\n  \
       USING (SELECT DISTINCT {src_as_x} FROM _o{o_wh}) AS _d\n  \
       WHERE _t._c_n <= 0 AND {join_eq};\n  \
       RETURN NULL;\n\
     END;\n\
     $$;\n\
     CREATE OR REPLACE FUNCTION {fnp}_u() RETURNS TRIGGER LANGUAGE plpgsql AS $$\n\
     BEGIN\n  \
       WITH _d AS (\n    \
         SELECT {full_cols}, sum(_delta)::BIGINT AS _delta FROM (\n      \
           SELECT {src_as_x}, 1::BIGINT AS _delta FROM _n{n_wh}\n      \
           UNION ALL\n      \
           SELECT {src_as_x}, -1::BIGINT AS _delta FROM _o{o_wh}\n    \
         ) AS _u\n    \
         GROUP BY {full_cols}\n    \
         HAVING sum(_delta)::BIGINT <> 0\n  \
       )\n  \
       INSERT INTO {l0} ({full_cols}, _c_n)\n  \
       SELECT {full_cols}, _delta FROM _d\n  \
       ON CONFLICT ({full_cols}) DO UPDATE SET _c_n = {l0}._c_n + EXCLUDED._c_n;\n  \
       DELETE FROM {l0} AS _t\n  \
       USING (SELECT DISTINCT {src_as_x} FROM _o{o_wh}) AS _d\n  \
       WHERE _t._c_n <= 0 AND {join_eq};\n  \
       RETURN NULL;\n\
     END;\n\
     $$;\n\
     CREATE OR REPLACE FUNCTION {fnp}_t() RETURNS TRIGGER LANGUAGE plpgsql AS $$\n\
     BEGIN\n  \
       TRUNCATE {l0};\n  \
       RETURN NULL;\n\
     END;\n\
     $$;"
  );
  emit_trigger_bind(out, tbl_name, &tg, &fnp, true);

  let mut params = String::new();
  let mut eq_conds = Vec::with_capacity(view.key_col_li.len());
  let mut null_guards = Vec::with_capacity(view.key_col_li.len());
  for k in &view.key_col_li {
    let col = tbl.col(k).expect("validated key col");
    let _ = write!(params, "p_k_{k} {}, ", pg_type_name(col.ty));
    eq_conds.push(format!("{k} = p_k_{k}"));
    null_guards.push(format!("p_k_{k} IS NULL"));
  }
  let eq_prefix = if eq_conds.is_empty() {
    String::new()
  } else {
    format!("{} AND ", eq_conds.join(" AND "))
  };
  let key_null_if = if null_guards.is_empty() {
    String::new()
  } else {
    format!("  IF {} THEN RETURN 0; END IF;\n", null_guards.join(" OR "))
  };

  let _ = writeln!(
    out,
    "CREATE OR REPLACE FUNCTION {fn_get}({params}p_has_lo BOOLEAN, p_lo TEXT, p_lo_inc BOOLEAN, p_has_hi BOOLEAN, p_hi TEXT, p_hi_inc BOOLEAN)\n\
     RETURNS BIGINT LANGUAGE plpgsql STABLE AS $$\n\
     DECLARE _res BIGINT;\n\
     BEGIN\n\
     {key_null_if}  \
       IF (p_has_lo AND p_lo IS NULL) OR (p_has_hi AND p_hi IS NULL) THEN RETURN 0; END IF;\n  \
       IF p_has_lo AND p_has_hi THEN\n    \
         IF p_lo > p_hi OR (p_lo = p_hi AND (NOT p_lo_inc OR NOT p_hi_inc)) THEN RETURN 0; END IF;\n    \
         IF p_lo_inc AND p_hi_inc THEN\n      \
           SELECT COALESCE(sum(_c_n), 0)::BIGINT INTO _res FROM {l0} WHERE {eq_prefix}_c_x >= p_lo AND _c_x <= p_hi;\n    \
         ELSIF p_lo_inc THEN\n      \
           SELECT COALESCE(sum(_c_n), 0)::BIGINT INTO _res FROM {l0} WHERE {eq_prefix}_c_x >= p_lo AND _c_x < p_hi;\n    \
         ELSIF p_hi_inc THEN\n      \
           SELECT COALESCE(sum(_c_n), 0)::BIGINT INTO _res FROM {l0} WHERE {eq_prefix}_c_x > p_lo AND _c_x <= p_hi;\n    \
         ELSE\n      \
           SELECT COALESCE(sum(_c_n), 0)::BIGINT INTO _res FROM {l0} WHERE {eq_prefix}_c_x > p_lo AND _c_x < p_hi;\n    \
         END IF;\n  \
       ELSIF p_has_lo THEN\n    \
         IF p_lo_inc THEN\n      \
           SELECT COALESCE(sum(_c_n), 0)::BIGINT INTO _res FROM {l0} WHERE {eq_prefix}_c_x >= p_lo;\n    \
         ELSE\n      \
           SELECT COALESCE(sum(_c_n), 0)::BIGINT INTO _res FROM {l0} WHERE {eq_prefix}_c_x > p_lo;\n    \
         END IF;\n  \
       ELSIF p_has_hi THEN\n    \
         IF p_hi_inc THEN\n      \
           SELECT COALESCE(sum(_c_n), 0)::BIGINT INTO _res FROM {l0} WHERE {eq_prefix}_c_x <= p_hi;\n    \
         ELSE\n      \
           SELECT COALESCE(sum(_c_n), 0)::BIGINT INTO _res FROM {l0} WHERE {eq_prefix}_c_x < p_hi;\n    \
         END IF;\n  \
       ELSE\n    \
         SELECT COALESCE(sum(_c_n), 0)::BIGINT INTO _res FROM {l0}{};\n  \
       END IF;\n  \
       RETURN COALESCE(_res, 0);\n\
     END;\n\
     $$;\n",
    if eq_conds.is_empty() {
      String::new()
    } else {
      format!(" WHERE {}", eq_conds.join(" AND "))
    }
  );
}

fn emit_range_u8_ddl(out: &mut String, tbl: &TableDef, view: &CountViewDef, range_col: &str) {
  let slug = view_slug(view);
  let l0 = cnt_rng_table_name(view, 0);
  let l1 = cnt_rng_table_name(view, 1);
  let fn_get = cnt_rng_fn_name(view);
  let tbl_name = &view.table;
  let tg = format!("_cnt_rng_{slug}_tg");
  let fnp = format!("_cnt_rng_{slug}_fn");

  let key_prefix = if view.key_col_li.is_empty() {
    String::new()
  } else {
    format!("{}, ", view.key_col_li.join(", "))
  };
  let base_wh = where_clause(build_row_filter_sql(tbl, view, None).as_deref());
  let n_wh = where_clause(build_row_filter_sql(tbl, view, Some("_n")).as_deref());
  let o_wh = where_clause(build_row_filter_sql(tbl, view, Some("_o")).as_deref());

  let l0_cols = format!("{key_prefix}_c_b1, _c_x");
  let l1_cols = format!("{key_prefix}_c_b1");
  let l0_sel = format!("{key_prefix}({range_col} >> {U8_SHIFT}) AS _c_b1, {range_col} AS _c_x");
  let l1_sel = format!("{key_prefix}({range_col} >> {U8_SHIFT}) AS _c_b1");

  let join_l0 = view
    .key_col_li
    .iter()
    .map(|k| format!("_t.{k} = _d.{k}"))
    .chain([
      "_t._c_b1 = _d._c_b1".to_owned(),
      "_t._c_x = _d._c_x".to_owned(),
    ])
    .collect::<Vec<_>>()
    .join(" AND ");
  let join_l1 = view
    .key_col_li
    .iter()
    .map(|k| format!("_t.{k} = _d.{k}"))
    .chain(["_t._c_b1 = _d._c_b1".to_owned()])
    .collect::<Vec<_>>()
    .join(" AND ");

  let _ = writeln!(out, "CREATE TABLE IF NOT EXISTS {l0} (");
  emit_key_cols_ddl(out, tbl, &view.key_col_li, false);
  let _ = writeln!(
    out,
    "  _c_b1 u8 NOT NULL,\n  \
       _c_x u8 NOT NULL,\n  \
       _c_n BIGINT NOT NULL DEFAULT 0,\n  \
       PRIMARY KEY ({l0_cols})\n\
     );"
  );
  let _ = writeln!(out, "CREATE TABLE IF NOT EXISTS {l1} (");
  emit_key_cols_ddl(out, tbl, &view.key_col_li, false);
  let _ = writeln!(
    out,
    "  _c_b1 u8 NOT NULL,\n  \
       _c_n BIGINT NOT NULL DEFAULT 0,\n  \
       PRIMARY KEY ({l1_cols})\n\
     );\n\
     INSERT INTO {l0} ({l0_cols}, _c_n)\n\
     SELECT {l0_sel}, count(*)::BIGINT FROM public.{tbl_name}{base_wh}\n\
     GROUP BY {key_prefix}({range_col} >> {U8_SHIFT}), {range_col}\n\
     ON CONFLICT ({l0_cols}) DO NOTHING;\n\
     INSERT INTO {l1} ({l1_cols}, _c_n)\n\
     SELECT {l1_sel}, count(*)::BIGINT FROM public.{tbl_name}{base_wh}\n\
     GROUP BY {key_prefix}({range_col} >> {U8_SHIFT})\n\
     ON CONFLICT ({l1_cols}) DO NOTHING;"
  );

  let _ = writeln!(
    out,
    "CREATE OR REPLACE FUNCTION {fnp}_i() RETURNS TRIGGER LANGUAGE plpgsql AS $$\n\
     BEGIN\n  \
       INSERT INTO {l0} ({l0_cols}, _c_n)\n  \
       SELECT {l0_sel}, count(*)::BIGINT FROM _n{n_wh}\n  \
       GROUP BY {key_prefix}({range_col} >> {U8_SHIFT}), {range_col}\n  \
       ON CONFLICT ({l0_cols}) DO UPDATE SET _c_n = {l0}._c_n + EXCLUDED._c_n;\n  \
       INSERT INTO {l1} ({l1_cols}, _c_n)\n  \
       SELECT {l1_sel}, count(*)::BIGINT FROM _n{n_wh}\n  \
       GROUP BY {key_prefix}({range_col} >> {U8_SHIFT})\n  \
       ON CONFLICT ({l1_cols}) DO UPDATE SET _c_n = {l1}._c_n + EXCLUDED._c_n;\n  \
       RETURN NULL;\n\
     END;\n\
     $$;\n\
     CREATE OR REPLACE FUNCTION {fnp}_d() RETURNS TRIGGER LANGUAGE plpgsql AS $$\n\
     BEGIN\n  \
       WITH _d AS (\n    \
         SELECT {l0_sel}, count(*)::BIGINT AS _c FROM _o{o_wh}\n    \
         GROUP BY {key_prefix}({range_col} >> {U8_SHIFT}), {range_col}\n  \
       )\n  \
       UPDATE {l0} AS _t SET _c_n = _t._c_n - _d._c FROM _d WHERE {join_l0};\n  \
       DELETE FROM {l0} AS _t\n  \
       USING (SELECT DISTINCT {l0_sel} FROM _o{o_wh}) AS _d\n  \
       WHERE _t._c_n <= 0 AND {join_l0};\n  \
       WITH _d AS (\n    \
         SELECT {l1_sel}, count(*)::BIGINT AS _c FROM _o{o_wh}\n    \
         GROUP BY {key_prefix}({range_col} >> {U8_SHIFT})\n  \
       )\n  \
       UPDATE {l1} AS _t SET _c_n = _t._c_n - _d._c FROM _d WHERE {join_l1};\n  \
       DELETE FROM {l1} AS _t\n  \
       USING (SELECT DISTINCT {l1_sel} FROM _o{o_wh}) AS _d\n  \
       WHERE _t._c_n <= 0 AND {join_l1};\n  \
       RETURN NULL;\n\
     END;\n\
     $$;\n\
     CREATE OR REPLACE FUNCTION {fnp}_u() RETURNS TRIGGER LANGUAGE plpgsql AS $$\n\
     BEGIN\n  \
       WITH _d AS (\n    \
         SELECT {l0_cols}, sum(_delta)::BIGINT AS _delta FROM (\n      \
           SELECT {l0_sel}, 1::BIGINT AS _delta FROM _n{n_wh}\n      \
           UNION ALL\n      \
           SELECT {l0_sel}, -1::BIGINT AS _delta FROM _o{o_wh}\n    \
         ) AS _u GROUP BY {l0_cols} HAVING sum(_delta)::BIGINT <> 0\n  \
       )\n  \
       INSERT INTO {l0} ({l0_cols}, _c_n) SELECT {l0_cols}, _delta FROM _d\n  \
       ON CONFLICT ({l0_cols}) DO UPDATE SET _c_n = {l0}._c_n + EXCLUDED._c_n;\n  \
       DELETE FROM {l0} AS _t USING (SELECT DISTINCT {l0_sel} FROM _o{o_wh}) AS _d\n  \
       WHERE _t._c_n <= 0 AND {join_l0};\n  \
       WITH _d AS (\n    \
         SELECT {l1_cols}, sum(_delta)::BIGINT AS _delta FROM (\n      \
           SELECT {l1_sel}, 1::BIGINT AS _delta FROM _n{n_wh}\n      \
           UNION ALL\n      \
           SELECT {l1_sel}, -1::BIGINT AS _delta FROM _o{o_wh}\n    \
         ) AS _u GROUP BY {l1_cols} HAVING sum(_delta)::BIGINT <> 0\n  \
       )\n  \
       INSERT INTO {l1} ({l1_cols}, _c_n) SELECT {l1_cols}, _delta FROM _d\n  \
       ON CONFLICT ({l1_cols}) DO UPDATE SET _c_n = {l1}._c_n + EXCLUDED._c_n;\n  \
       DELETE FROM {l1} AS _t USING (SELECT DISTINCT {l1_sel} FROM _o{o_wh}) AS _d\n  \
       WHERE _t._c_n <= 0 AND {join_l1};\n  \
       RETURN NULL;\n\
     END;\n\
     $$;\n\
     CREATE OR REPLACE FUNCTION {fnp}_t() RETURNS TRIGGER LANGUAGE plpgsql AS $$\n\
     BEGIN\n  \
       TRUNCATE {l0}, {l1};\n  \
       RETURN NULL;\n\
     END;\n\
     $$;"
  );
  emit_trigger_bind(out, tbl_name, &tg, &fnp, true);

  let mut params = String::new();
  let mut eq_conds = Vec::with_capacity(view.key_col_li.len());
  let mut null_guards = Vec::with_capacity(view.key_col_li.len());
  for k in &view.key_col_li {
    let col = tbl.col(k).expect("validated key col");
    let _ = write!(params, "p_k_{k} {}, ", pg_type_name(col.ty));
    eq_conds.push(format!("{k} = p_k_{k}"));
    null_guards.push(format!("p_k_{k} IS NULL"));
  }
  let eq_prefix = if eq_conds.is_empty() {
    String::new()
  } else {
    format!("{} AND ", eq_conds.join(" AND "))
  };
  let key_null_if = if null_guards.is_empty() {
    String::new()
  } else {
    format!("  IF {} THEN RETURN 0; END IF;\n", null_guards.join(" OR "))
  };
  let eq_where = if eq_conds.is_empty() {
    String::new()
  } else {
    format!(" WHERE {}", eq_conds.join(" AND "))
  };

  let _ = writeln!(
    out,
    "CREATE OR REPLACE FUNCTION {fn_get}({params}p_has_lo BOOLEAN, p_lo u8, p_lo_inc BOOLEAN, p_has_hi BOOLEAN, p_hi u8, p_hi_inc BOOLEAN)\n\
     RETURNS BIGINT LANGUAGE plpgsql STABLE AS $$\n\
     DECLARE _b1_lo u8; _b1_hi u8; _res BIGINT := 0; _part BIGINT := 0;\n\
     BEGIN\n\
     {key_null_if}  \
       IF (p_has_lo AND p_lo IS NULL) OR (p_has_hi AND p_hi IS NULL) THEN RETURN 0; END IF;\n  \
       IF p_has_lo THEN _b1_lo := p_lo >> {U8_SHIFT}; END IF;\n  \
       IF p_has_hi THEN _b1_hi := p_hi >> {U8_SHIFT}; END IF;\n  \
       IF p_has_lo AND p_has_hi THEN\n    \
         IF p_lo > p_hi OR (p_lo = p_hi AND (NOT p_lo_inc OR NOT p_hi_inc)) THEN RETURN 0; END IF;\n    \
         IF _b1_lo = _b1_hi THEN\n      \
           IF p_lo_inc AND p_hi_inc THEN\n        \
             SELECT COALESCE(sum(_c_n), 0)::BIGINT INTO _res FROM {l0} WHERE {eq_prefix}_c_b1 = _b1_lo AND _c_x >= p_lo AND _c_x <= p_hi;\n      \
           ELSIF p_lo_inc THEN\n        \
             SELECT COALESCE(sum(_c_n), 0)::BIGINT INTO _res FROM {l0} WHERE {eq_prefix}_c_b1 = _b1_lo AND _c_x >= p_lo AND _c_x < p_hi;\n      \
           ELSIF p_hi_inc THEN\n        \
             SELECT COALESCE(sum(_c_n), 0)::BIGINT INTO _res FROM {l0} WHERE {eq_prefix}_c_b1 = _b1_lo AND _c_x > p_lo AND _c_x <= p_hi;\n      \
           ELSE\n        \
             SELECT COALESCE(sum(_c_n), 0)::BIGINT INTO _res FROM {l0} WHERE {eq_prefix}_c_b1 = _b1_lo AND _c_x > p_lo AND _c_x < p_hi;\n      \
           END IF;\n      \
           RETURN _res;\n    \
         END IF;\n    \
         IF p_lo_inc THEN\n      \
           SELECT COALESCE(sum(_c_n), 0)::BIGINT INTO _part FROM {l0} WHERE {eq_prefix}_c_b1 = _b1_lo AND _c_x >= p_lo;\n    \
         ELSE\n      \
           SELECT COALESCE(sum(_c_n), 0)::BIGINT INTO _part FROM {l0} WHERE {eq_prefix}_c_b1 = _b1_lo AND _c_x > p_lo;\n    \
         END IF;\n    \
         _res := _res + _part;\n    \
         SELECT COALESCE(sum(_c_n), 0)::BIGINT INTO _part FROM {l1} WHERE {eq_prefix}_c_b1 > _b1_lo AND _c_b1 < _b1_hi;\n    \
         _res := _res + _part;\n    \
         IF p_hi_inc THEN\n      \
           SELECT COALESCE(sum(_c_n), 0)::BIGINT INTO _part FROM {l0} WHERE {eq_prefix}_c_b1 = _b1_hi AND _c_x <= p_hi;\n    \
         ELSE\n      \
           SELECT COALESCE(sum(_c_n), 0)::BIGINT INTO _part FROM {l0} WHERE {eq_prefix}_c_b1 = _b1_hi AND _c_x < p_hi;\n    \
         END IF;\n    \
         RETURN _res + _part;\n  \
       ELSIF p_has_lo THEN\n    \
         IF p_lo_inc THEN\n      \
           SELECT COALESCE(sum(_c_n), 0)::BIGINT INTO _part FROM {l0} WHERE {eq_prefix}_c_b1 = _b1_lo AND _c_x >= p_lo;\n    \
         ELSE\n      \
           SELECT COALESCE(sum(_c_n), 0)::BIGINT INTO _part FROM {l0} WHERE {eq_prefix}_c_b1 = _b1_lo AND _c_x > p_lo;\n    \
         END IF;\n    \
         _res := _res + _part;\n    \
         SELECT COALESCE(sum(_c_n), 0)::BIGINT INTO _part FROM {l1} WHERE {eq_prefix}_c_b1 > _b1_lo;\n    \
         RETURN _res + _part;\n  \
       ELSIF p_has_hi THEN\n    \
         SELECT COALESCE(sum(_c_n), 0)::BIGINT INTO _part FROM {l1} WHERE {eq_prefix}_c_b1 < _b1_hi;\n    \
         _res := _res + _part;\n    \
         IF p_hi_inc THEN\n      \
           SELECT COALESCE(sum(_c_n), 0)::BIGINT INTO _part FROM {l0} WHERE {eq_prefix}_c_b1 = _b1_hi AND _c_x <= p_hi;\n    \
         ELSE\n      \
           SELECT COALESCE(sum(_c_n), 0)::BIGINT INTO _part FROM {l0} WHERE {eq_prefix}_c_b1 = _b1_hi AND _c_x < p_hi;\n    \
         END IF;\n    \
         RETURN _res + _part;\n  \
       ELSE\n    \
         SELECT COALESCE(sum(_c_n), 0)::BIGINT INTO _res FROM {l1}{eq_where};\n    \
         RETURN _res;\n  \
       END IF;\n\
     END;\n\
     $$;\n"
  );
}

fn emit_range_int2_ddl(
  out: &mut String,
  tbl: &TableDef,
  view: &CountViewDef,
  range_col: &str,
  range_ty: SqlType,
) {
  let slug = view_slug(view);
  let l0 = cnt_rng_table_name(view, 0);
  let l1 = cnt_rng_table_name(view, 1);
  let l2 = cnt_rng_table_name(view, 2);
  let fn_get = cnt_rng_fn_name(view);
  let tbl_name = &view.table;
  let tg = format!("_cnt_rng_{slug}_tg");
  let fnp = format!("_cnt_rng_{slug}_fn");
  let pg_ty = pg_type_name(range_ty);

  let key_prefix = if view.key_col_li.is_empty() {
    String::new()
  } else {
    format!("{}, ", view.key_col_li.join(", "))
  };
  let base_wh = where_clause(build_row_filter_sql(tbl, view, None).as_deref());
  let n_wh = where_clause(build_row_filter_sql(tbl, view, Some("_n")).as_deref());
  let o_wh = where_clause(build_row_filter_sql(tbl, view, Some("_o")).as_deref());

  let l0_cols = format!("{key_prefix}_c_b1, _c_x");
  let l1_cols = format!("{key_prefix}_c_b2, _c_b1");
  let l2_cols = format!("{key_prefix}_c_b2");

  let l0_sel =
    format!("{key_prefix}({range_col} >> {RANGE_SHIFT_LO}) AS _c_b1, {range_col} AS _c_x");
  let l1_sel = format!(
    "{key_prefix}({range_col} >> {RANGE_SHIFT_HI}) AS _c_b2, ({range_col} >> {RANGE_SHIFT_LO}) AS _c_b1"
  );
  let l2_sel = format!("{key_prefix}({range_col} >> {RANGE_SHIFT_HI}) AS _c_b2");

  let l0_grp = format!("{key_prefix}({range_col} >> {RANGE_SHIFT_LO}), {range_col}");
  let l1_grp =
    format!("{key_prefix}({range_col} >> {RANGE_SHIFT_HI}), ({range_col} >> {RANGE_SHIFT_LO})");
  let l2_grp = format!("{key_prefix}({range_col} >> {RANGE_SHIFT_HI})");

  let join_l0 = view
    .key_col_li
    .iter()
    .map(|k| format!("_t.{k} = _d.{k}"))
    .chain([
      "_t._c_b1 = _d._c_b1".to_owned(),
      "_t._c_x = _d._c_x".to_owned(),
    ])
    .collect::<Vec<_>>()
    .join(" AND ");
  let join_l1 = view
    .key_col_li
    .iter()
    .map(|k| format!("_t.{k} = _d.{k}"))
    .chain([
      "_t._c_b2 = _d._c_b2".to_owned(),
      "_t._c_b1 = _d._c_b1".to_owned(),
    ])
    .collect::<Vec<_>>()
    .join(" AND ");
  let join_l2 = view
    .key_col_li
    .iter()
    .map(|k| format!("_t.{k} = _d.{k}"))
    .chain(["_t._c_b2 = _d._c_b2".to_owned()])
    .collect::<Vec<_>>()
    .join(" AND ");

  let _ = writeln!(out, "CREATE TABLE IF NOT EXISTS {l0} (");
  emit_key_cols_ddl(out, tbl, &view.key_col_li, false);
  let _ = writeln!(
    out,
    "  _c_b1 {pg_ty} NOT NULL,\n  \
       _c_x {pg_ty} NOT NULL,\n  \
       _c_n BIGINT NOT NULL DEFAULT 0,\n  \
       PRIMARY KEY ({l0_cols})\n\
     );"
  );
  let _ = writeln!(out, "CREATE TABLE IF NOT EXISTS {l1} (");
  emit_key_cols_ddl(out, tbl, &view.key_col_li, false);
  let _ = writeln!(
    out,
    "  _c_b2 {pg_ty} NOT NULL,\n  \
       _c_b1 {pg_ty} NOT NULL,\n  \
       _c_n BIGINT NOT NULL DEFAULT 0,\n  \
       PRIMARY KEY ({l1_cols})\n\
     );"
  );
  let _ = writeln!(out, "CREATE TABLE IF NOT EXISTS {l2} (");
  emit_key_cols_ddl(out, tbl, &view.key_col_li, false);
  let _ = writeln!(
    out,
    "  _c_b2 {pg_ty} NOT NULL,\n  \
       _c_n BIGINT NOT NULL DEFAULT 0,\n  \
       PRIMARY KEY ({l2_cols})\n\
     );\n\
     INSERT INTO {l0} ({l0_cols}, _c_n) SELECT {l0_sel}, count(*)::BIGINT FROM public.{tbl_name}{base_wh} GROUP BY {l0_grp} ON CONFLICT ({l0_cols}) DO NOTHING;\n\
     INSERT INTO {l1} ({l1_cols}, _c_n) SELECT {l1_sel}, count(*)::BIGINT FROM public.{tbl_name}{base_wh} GROUP BY {l1_grp} ON CONFLICT ({l1_cols}) DO NOTHING;\n\
     INSERT INTO {l2} ({l2_cols}, _c_n) SELECT {l2_sel}, count(*)::BIGINT FROM public.{tbl_name}{base_wh} GROUP BY {l2_grp} ON CONFLICT ({l2_cols}) DO NOTHING;"
  );

  let _ = writeln!(
    out,
    "CREATE OR REPLACE FUNCTION {fnp}_i() RETURNS TRIGGER LANGUAGE plpgsql AS $$\n\
     BEGIN\n  \
       INSERT INTO {l0} ({l0_cols}, _c_n) SELECT {l0_sel}, count(*)::BIGINT FROM _n{n_wh} GROUP BY {l0_grp} ON CONFLICT ({l0_cols}) DO UPDATE SET _c_n = {l0}._c_n + EXCLUDED._c_n;\n  \
       INSERT INTO {l1} ({l1_cols}, _c_n) SELECT {l1_sel}, count(*)::BIGINT FROM _n{n_wh} GROUP BY {l1_grp} ON CONFLICT ({l1_cols}) DO UPDATE SET _c_n = {l1}._c_n + EXCLUDED._c_n;\n  \
       INSERT INTO {l2} ({l2_cols}, _c_n) SELECT {l2_sel}, count(*)::BIGINT FROM _n{n_wh} GROUP BY {l2_grp} ON CONFLICT ({l2_cols}) DO UPDATE SET _c_n = {l2}._c_n + EXCLUDED._c_n;\n  \
       RETURN NULL;\n\
     END;\n\
     $$;\n\
     CREATE OR REPLACE FUNCTION {fnp}_d() RETURNS TRIGGER LANGUAGE plpgsql AS $$\n\
     BEGIN\n  \
       WITH _d AS (SELECT {l0_sel}, count(*)::BIGINT AS _c FROM _o{o_wh} GROUP BY {l0_grp})\n  \
       UPDATE {l0} AS _t SET _c_n = _t._c_n - _d._c FROM _d WHERE {join_l0};\n  \
       DELETE FROM {l0} AS _t USING (SELECT DISTINCT {l0_sel} FROM _o{o_wh}) AS _d WHERE _t._c_n <= 0 AND {join_l0};\n  \
       WITH _d AS (SELECT {l1_sel}, count(*)::BIGINT AS _c FROM _o{o_wh} GROUP BY {l1_grp})\n  \
       UPDATE {l1} AS _t SET _c_n = _t._c_n - _d._c FROM _d WHERE {join_l1};\n  \
       DELETE FROM {l1} AS _t USING (SELECT DISTINCT {l1_sel} FROM _o{o_wh}) AS _d WHERE _t._c_n <= 0 AND {join_l1};\n  \
       WITH _d AS (SELECT {l2_sel}, count(*)::BIGINT AS _c FROM _o{o_wh} GROUP BY {l2_grp})\n  \
       UPDATE {l2} AS _t SET _c_n = _t._c_n - _d._c FROM _d WHERE {join_l2};\n  \
       DELETE FROM {l2} AS _t USING (SELECT DISTINCT {l2_sel} FROM _o{o_wh}) AS _d WHERE _t._c_n <= 0 AND {join_l2};\n  \
       RETURN NULL;\n\
     END;\n\
     $$;\n\
     CREATE OR REPLACE FUNCTION {fnp}_u() RETURNS TRIGGER LANGUAGE plpgsql AS $$\n\
     BEGIN\n  \
       WITH _d AS (\n    \
         SELECT {l0_cols}, sum(_delta)::BIGINT AS _delta FROM (\n      \
           SELECT {l0_sel}, 1::BIGINT AS _delta FROM _n{n_wh} UNION ALL SELECT {l0_sel}, -1::BIGINT AS _delta FROM _o{o_wh}\n    \
         ) AS _u GROUP BY {l0_cols} HAVING sum(_delta)::BIGINT <> 0\n  \
       ) INSERT INTO {l0} ({l0_cols}, _c_n) SELECT {l0_cols}, _delta FROM _d ON CONFLICT ({l0_cols}) DO UPDATE SET _c_n = {l0}._c_n + EXCLUDED._c_n;\n  \
       DELETE FROM {l0} AS _t USING (SELECT DISTINCT {l0_sel} FROM _o{o_wh}) AS _d WHERE _t._c_n <= 0 AND {join_l0};\n  \
       WITH _d AS (\n    \
         SELECT {l1_cols}, sum(_delta)::BIGINT AS _delta FROM (\n      \
           SELECT {l1_sel}, 1::BIGINT AS _delta FROM _n{n_wh} UNION ALL SELECT {l1_sel}, -1::BIGINT AS _delta FROM _o{o_wh}\n    \
         ) AS _u GROUP BY {l1_cols} HAVING sum(_delta)::BIGINT <> 0\n  \
       ) INSERT INTO {l1} ({l1_cols}, _c_n) SELECT {l1_cols}, _delta FROM _d ON CONFLICT ({l1_cols}) DO UPDATE SET _c_n = {l1}._c_n + EXCLUDED._c_n;\n  \
       DELETE FROM {l1} AS _t USING (SELECT DISTINCT {l1_sel} FROM _o{o_wh}) AS _d WHERE _t._c_n <= 0 AND {join_l1};\n  \
       WITH _d AS (\n    \
         SELECT {l2_cols}, sum(_delta)::BIGINT AS _delta FROM (\n      \
           SELECT {l2_sel}, 1::BIGINT AS _delta FROM _n{n_wh} UNION ALL SELECT {l2_sel}, -1::BIGINT AS _delta FROM _o{o_wh}\n    \
         ) AS _u GROUP BY {l2_cols} HAVING sum(_delta)::BIGINT <> 0\n  \
       ) INSERT INTO {l2} ({l2_cols}, _c_n) SELECT {l2_cols}, _delta FROM _d ON CONFLICT ({l2_cols}) DO UPDATE SET _c_n = {l2}._c_n + EXCLUDED._c_n;\n  \
       DELETE FROM {l2} AS _t USING (SELECT DISTINCT {l2_sel} FROM _o{o_wh}) AS _d WHERE _t._c_n <= 0 AND {join_l2};\n  \
       RETURN NULL;\n\
     END;\n\
     $$;\n\
     CREATE OR REPLACE FUNCTION {fnp}_t() RETURNS TRIGGER LANGUAGE plpgsql AS $$\n\
     BEGIN\n  \
       TRUNCATE {l0}, {l1}, {l2};\n  \
       RETURN NULL;\n\
     END;\n\
     $$;"
  );
  emit_trigger_bind(out, tbl_name, &tg, &fnp, true);

  let mut params = String::new();
  let mut eq_conds = Vec::with_capacity(view.key_col_li.len());
  let mut null_guards = Vec::with_capacity(view.key_col_li.len());
  for k in &view.key_col_li {
    let col = tbl.col(k).expect("validated key col");
    let _ = write!(params, "p_k_{k} {}, ", pg_type_name(col.ty));
    eq_conds.push(format!("{k} = p_k_{k}"));
    null_guards.push(format!("p_k_{k} IS NULL"));
  }
  let eq_prefix = if eq_conds.is_empty() {
    String::new()
  } else {
    format!("{} AND ", eq_conds.join(" AND "))
  };
  let key_null_if = if null_guards.is_empty() {
    String::new()
  } else {
    format!("  IF {} THEN RETURN 0; END IF;\n", null_guards.join(" OR "))
  };
  let eq_where = if eq_conds.is_empty() {
    String::new()
  } else {
    format!(" WHERE {}", eq_conds.join(" AND "))
  };

  let _ = writeln!(
    out,
    "CREATE OR REPLACE FUNCTION {fn_get}({params}p_has_lo BOOLEAN, p_lo {pg_ty}, p_lo_inc BOOLEAN, p_has_hi BOOLEAN, p_hi {pg_ty}, p_hi_inc BOOLEAN)\n\
     RETURNS BIGINT LANGUAGE plpgsql STABLE AS $$\n\
     DECLARE _b1_lo {pg_ty}; _b1_hi {pg_ty}; _b2_lo {pg_ty}; _b2_hi {pg_ty}; _res BIGINT := 0; _part BIGINT := 0;\n\
     BEGIN\n\
     {key_null_if}  \
       IF (p_has_lo AND p_lo IS NULL) OR (p_has_hi AND p_hi IS NULL) THEN RETURN 0; END IF;\n  \
       IF p_has_lo THEN _b1_lo := p_lo >> {RANGE_SHIFT_LO}; _b2_lo := p_lo >> {RANGE_SHIFT_HI}; END IF;\n  \
       IF p_has_hi THEN _b1_hi := p_hi >> {RANGE_SHIFT_LO}; _b2_hi := p_hi >> {RANGE_SHIFT_HI}; END IF;\n  \
       IF p_has_lo AND p_has_hi THEN\n    \
         IF p_lo > p_hi OR (p_lo = p_hi AND (NOT p_lo_inc OR NOT p_hi_inc)) THEN RETURN 0; END IF;\n    \
         IF _b1_lo = _b1_hi THEN\n      \
           IF p_lo_inc AND p_hi_inc THEN\n        \
             SELECT COALESCE(sum(_c_n), 0)::BIGINT INTO _res FROM {l0} WHERE {eq_prefix}_c_b1 = _b1_lo AND _c_x >= p_lo AND _c_x <= p_hi;\n      \
           ELSIF p_lo_inc THEN\n        \
             SELECT COALESCE(sum(_c_n), 0)::BIGINT INTO _res FROM {l0} WHERE {eq_prefix}_c_b1 = _b1_lo AND _c_x >= p_lo AND _c_x < p_hi;\n      \
           ELSIF p_hi_inc THEN\n        \
             SELECT COALESCE(sum(_c_n), 0)::BIGINT INTO _res FROM {l0} WHERE {eq_prefix}_c_b1 = _b1_lo AND _c_x > p_lo AND _c_x <= p_hi;\n      \
           ELSE\n        \
             SELECT COALESCE(sum(_c_n), 0)::BIGINT INTO _res FROM {l0} WHERE {eq_prefix}_c_b1 = _b1_lo AND _c_x > p_lo AND _c_x < p_hi;\n      \
           END IF;\n      \
           RETURN _res;\n    \
         END IF;\n    \
         IF p_lo_inc THEN\n      \
           SELECT COALESCE(sum(_c_n), 0)::BIGINT INTO _part FROM {l0} WHERE {eq_prefix}_c_b1 = _b1_lo AND _c_x >= p_lo;\n    \
         ELSE\n      \
           SELECT COALESCE(sum(_c_n), 0)::BIGINT INTO _part FROM {l0} WHERE {eq_prefix}_c_b1 = _b1_lo AND _c_x > p_lo;\n    \
         END IF;\n    \
         _res := _res + _part;\n    \
         IF _b2_lo = _b2_hi THEN\n      \
           SELECT COALESCE(sum(_c_n), 0)::BIGINT INTO _part FROM {l1} WHERE {eq_prefix}_c_b2 = _b2_lo AND _c_b1 > _b1_lo AND _c_b1 < _b1_hi;\n      \
           _res := _res + _part;\n    \
         ELSE\n      \
           SELECT COALESCE(sum(_c_n), 0)::BIGINT INTO _part FROM {l1} WHERE {eq_prefix}_c_b2 = _b2_lo AND _c_b1 > _b1_lo;\n      \
           _res := _res + _part;\n      \
           SELECT COALESCE(sum(_c_n), 0)::BIGINT INTO _part FROM {l2} WHERE {eq_prefix}_c_b2 > _b2_lo AND _c_b2 < _b2_hi;\n      \
           _res := _res + _part;\n      \
           SELECT COALESCE(sum(_c_n), 0)::BIGINT INTO _part FROM {l1} WHERE {eq_prefix}_c_b2 = _b2_hi AND _c_b1 < _b1_hi;\n      \
           _res := _res + _part;\n    \
         END IF;\n    \
         IF p_hi_inc THEN\n      \
           SELECT COALESCE(sum(_c_n), 0)::BIGINT INTO _part FROM {l0} WHERE {eq_prefix}_c_b1 = _b1_hi AND _c_x <= p_hi;\n    \
         ELSE\n      \
           SELECT COALESCE(sum(_c_n), 0)::BIGINT INTO _part FROM {l0} WHERE {eq_prefix}_c_b1 = _b1_hi AND _c_x < p_hi;\n    \
         END IF;\n    \
         RETURN _res + _part;\n  \
       ELSIF p_has_lo THEN\n    \
         IF p_lo_inc THEN\n      \
           SELECT COALESCE(sum(_c_n), 0)::BIGINT INTO _part FROM {l0} WHERE {eq_prefix}_c_b1 = _b1_lo AND _c_x >= p_lo;\n    \
         ELSE\n      \
           SELECT COALESCE(sum(_c_n), 0)::BIGINT INTO _part FROM {l0} WHERE {eq_prefix}_c_b1 = _b1_lo AND _c_x > p_lo;\n    \
         END IF;\n    \
         _res := _res + _part;\n    \
         SELECT COALESCE(sum(_c_n), 0)::BIGINT INTO _part FROM {l1} WHERE {eq_prefix}_c_b2 = _b2_lo AND _c_b1 > _b1_lo;\n    \
         _res := _res + _part;\n    \
         SELECT COALESCE(sum(_c_n), 0)::BIGINT INTO _part FROM {l2} WHERE {eq_prefix}_c_b2 > _b2_lo;\n    \
         RETURN _res + _part;\n  \
       ELSIF p_has_hi THEN\n    \
         SELECT COALESCE(sum(_c_n), 0)::BIGINT INTO _part FROM {l2} WHERE {eq_prefix}_c_b2 < _b2_hi;\n    \
         _res := _res + _part;\n    \
         SELECT COALESCE(sum(_c_n), 0)::BIGINT INTO _part FROM {l1} WHERE {eq_prefix}_c_b2 = _b2_hi AND _c_b1 < _b1_hi;\n    \
         _res := _res + _part;\n    \
         IF p_hi_inc THEN\n      \
           SELECT COALESCE(sum(_c_n), 0)::BIGINT INTO _part FROM {l0} WHERE {eq_prefix}_c_b1 = _b1_hi AND _c_x <= p_hi;\n    \
         ELSE\n      \
           SELECT COALESCE(sum(_c_n), 0)::BIGINT INTO _part FROM {l0} WHERE {eq_prefix}_c_b1 = _b1_hi AND _c_x < p_hi;\n    \
         END IF;\n    \
         RETURN _res + _part;\n  \
       ELSE\n    \
         SELECT COALESCE(sum(_c_n), 0)::BIGINT INTO _res FROM {l2}{eq_where};\n    \
         RETURN _res;\n  \
       END IF;\n\
     END;\n\
     $$;\n"
  );
}

fn emit_distinct_ddl(out: &mut String, tbl: &TableDef, view: &CountViewDef, distinct_col: &str) {
  let ct = cnt_table_name(view);
  let rt = cnt_ref_table_name(view);
  let slug = view_slug(view);
  let tbl_name = &view.table;
  let tg = format!("{rt}_tg");
  let fnp = format!("_cnt_{slug}_fn");

  let d_ty = pg_type_name(tbl.col(distinct_col).expect("validated distinct col").ty);
  let is_global = view.key_col_li.is_empty();
  let null_distinct = !is_global && view_uses_null_distinct_keys(tbl, view);
  let key_prefix = if is_global {
    String::new()
  } else {
    format!("{}, ", view.key_col_li.join(", "))
  };
  let ref_cols = format!("{key_prefix}_c_val");
  let base_wh = where_clause(build_row_filter_sql(tbl, view, None).as_deref());
  let n_wh = where_clause(build_row_filter_sql(tbl, view, Some("_n")).as_deref());
  let o_wh = where_clause(build_row_filter_sql(tbl, view, Some("_o")).as_deref());

  let join_ref = {
    let mut parts: Vec<String> = view
      .key_col_li
      .iter()
      .map(|k| {
        let col = tbl.col(k).expect("validated key col");
        if null_distinct && !col.not_null {
          format!("_t.{k} IS NOT DISTINCT FROM _d.{k}")
        } else {
          format!("_t.{k} = _d.{k}")
        }
      })
      .collect();
    parts.push("_t._c_val = _d._c_val".to_owned());
    parts.join(" AND ")
  };
  let join_ref_u = {
    let mut parts: Vec<String> = view
      .key_col_li
      .iter()
      .map(|k| {
        let col = tbl.col(k).expect("validated key col");
        if null_distinct && !col.not_null {
          format!("_u.{k} IS NOT DISTINCT FROM _d.{k}")
        } else {
          format!("_u.{k} = _d.{k}")
        }
      })
      .collect();
    parts.push("_u._c_val = _d._c_val".to_owned());
    parts.join(" AND ")
  };
  let ref_sel = format!("{key_prefix}{distinct_col} AS _c_val");
  let ref_grp = format!("{key_prefix}{distinct_col}");

  // Refcount table `_cnt_ref_<view>`
  let _ = writeln!(out, "CREATE TABLE IF NOT EXISTS {rt} (");
  emit_key_cols_ddl(out, tbl, &view.key_col_li, null_distinct);
  let _ = writeln!(
    out,
    "  _c_val {d_ty} NOT NULL,\n  _c_n BIGINT NOT NULL DEFAULT 0,"
  );
  if null_distinct {
    let _ = writeln!(
      out,
      "  CONSTRAINT {rt}_uq UNIQUE NULLS NOT DISTINCT ({ref_cols})\n);"
    );
  } else {
    let _ = writeln!(out, "  PRIMARY KEY ({ref_cols})\n);");
  }

  // Distinct count summary table `_cnt_<view>`
  if is_global {
    let _ = writeln!(
      out,
      "CREATE TABLE IF NOT EXISTS {ct} (\n  \
         _c_k SMALLINT PRIMARY KEY DEFAULT 0,\n  \
         _c_n BIGINT NOT NULL DEFAULT 0\n\
       );\n\
       INSERT INTO {rt} (_c_val, _c_n)\n\
       SELECT {distinct_col}, count(*)::BIGINT FROM public.{tbl_name}{base_wh}\n\
       GROUP BY {distinct_col}\n\
       ON CONFLICT (_c_val) DO NOTHING;\n\
       INSERT INTO {ct} (_c_k, _c_n)\n\
       SELECT 0, (SELECT count(*)::BIGINT FROM {rt})\n\
       WHERE NOT EXISTS (SELECT 1 FROM {ct});"
    );
  } else {
    let key_csv = view.key_col_li.join(", ");
    let _ = writeln!(out, "CREATE TABLE IF NOT EXISTS {ct} (");
    emit_key_cols_ddl(out, tbl, &view.key_col_li, null_distinct);
    let _ = writeln!(out, "  _c_n BIGINT NOT NULL DEFAULT 0,");
    if null_distinct {
      let _ = writeln!(
        out,
        "  CONSTRAINT {ct}_uq UNIQUE NULLS NOT DISTINCT ({key_csv})\n);"
      );
    } else {
      let _ = writeln!(out, "  PRIMARY KEY ({key_csv})\n);");
    }
    let _ = writeln!(
      out,
      "INSERT INTO {rt} ({ref_cols}, _c_n)\n\
       SELECT {ref_sel}, count(*)::BIGINT FROM public.{tbl_name}{base_wh}\n\
       GROUP BY {ref_grp}\n\
       ON CONFLICT ({ref_cols}) DO NOTHING;\n\
       INSERT INTO {ct} ({key_csv}, _c_n)\n\
       SELECT {key_csv}, count(*)::BIGINT FROM {rt}\n\
       GROUP BY {key_csv}\n\
       ON CONFLICT ({key_csv}) DO NOTHING;"
    );
  }

  // Trigger functions
  let (ret_u_cols, u_t_cols, join_cnt) = if is_global {
    (String::new(), String::new(), String::new())
  } else {
    let u_cols = view
      .key_col_li
      .iter()
      .map(|k| format!("_u.{k}"))
      .collect::<Vec<_>>()
      .join(", ");
    let ut_cols = view
      .key_col_li
      .iter()
      .map(|k| format!("_t.{k}"))
      .collect::<Vec<_>>()
      .join(", ");
    let jc = format_key_join_eq(tbl, &view.key_col_li, "_t", "_d", null_distinct);
    (u_cols, ut_cols, jc)
  };

  let _ = writeln!(
    out,
    "CREATE OR REPLACE FUNCTION {fnp}_i() RETURNS TRIGGER LANGUAGE plpgsql AS $$\n\
     BEGIN\n  \
       WITH _d AS (\n    \
         SELECT {ref_sel}, count(*)::BIGINT AS _c FROM _n{n_wh} GROUP BY {ref_grp}\n  \
       ),\n  \
       _u AS (\n    \
         INSERT INTO {rt} ({ref_cols}, _c_n) SELECT {ref_cols}, _c FROM _d\n    \
         ON CONFLICT ({ref_cols}) DO UPDATE SET _c_n = {rt}._c_n + EXCLUDED._c_n\n    \
         RETURNING {ref_cols}, _c_n\n  \
       ),\n  \
       _inc AS (\n    \
         SELECT {}count(*)::BIGINT AS _add FROM _u JOIN _d ON {join_ref_u} WHERE _u._c_n = _d._c{}\n  \
       )\n  \
       {};\n  \
       RETURN NULL;\n\
     END;\n\
     $$;",
    if is_global {
      String::new()
    } else {
      format!("{ret_u_cols}, ")
    },
    if is_global {
      String::new()
    } else {
      format!(" GROUP BY {ret_u_cols}")
    },
    if is_global {
      format!(
        "UPDATE {ct} AS _t SET _c_n = _t._c_n + _inc._add FROM _inc WHERE _t._c_k = 0 AND _inc._add > 0"
      )
    } else {
      let key_csv = view.key_col_li.join(", ");
      format!(
        "INSERT INTO {ct} ({key_csv}, _c_n) SELECT {key_csv}, _add FROM _inc WHERE _add > 0\n  \
         ON CONFLICT ({key_csv}) DO UPDATE SET _c_n = {ct}._c_n + EXCLUDED._c_n"
      )
    }
  );

  let _ = writeln!(
    out,
    "CREATE OR REPLACE FUNCTION {fnp}_d() RETURNS TRIGGER LANGUAGE plpgsql AS $$\n\
     BEGIN\n  \
       WITH _d AS (\n    \
         SELECT {ref_sel}, count(*)::BIGINT AS _c FROM _o{o_wh} GROUP BY {ref_grp}\n  \
       ),\n  \
       _u AS (\n    \
         UPDATE {rt} AS _t SET _c_n = _t._c_n - _d._c FROM _d WHERE {join_ref}\n    \
         RETURNING {}_t._c_n\n  \
       ),\n  \
       _dec AS (\n    \
         SELECT {}count(*)::BIGINT AS _sub FROM _u WHERE _c_n <= 0{}\n  \
       )\n  \
       {};\n  \
       DELETE FROM {rt} AS _t USING (SELECT DISTINCT {ref_sel} FROM _o{o_wh}) AS _d\n  \
       WHERE _t._c_n <= 0 AND {join_ref};\n  \
       {}\
       RETURN NULL;\n\
     END;\n\
     $$;",
    if is_global {
      String::new()
    } else {
      format!("{u_t_cols}, ")
    },
    if is_global {
      String::new()
    } else {
      format!("{}, ", view.key_col_li.join(", "))
    },
    if is_global {
      String::new()
    } else {
      format!(" GROUP BY {}", view.key_col_li.join(", "))
    },
    if is_global {
      format!(
        "UPDATE {ct} AS _t SET _c_n = _t._c_n - _dec._sub FROM _dec WHERE _t._c_k = 0 AND _dec._sub > 0"
      )
    } else {
      format!("UPDATE {ct} AS _t SET _c_n = _t._c_n - _d._sub FROM _dec AS _d WHERE {join_cnt}")
    },
    if is_global {
      String::new()
    } else {
      let key_csv = view.key_col_li.join(", ");
      format!(
        "DELETE FROM {ct} AS _t USING (SELECT DISTINCT {key_csv} FROM _o{o_wh}) AS _d\n  \
         WHERE _t._c_n <= 0 AND {join_cnt};\n  "
      )
    }
  );

  let _ = writeln!(
    out,
    "CREATE OR REPLACE FUNCTION {fnp}_u() RETURNS TRIGGER LANGUAGE plpgsql AS $$\n\
     BEGIN\n  \
       WITH _d AS (\n    \
         SELECT {ref_cols}, sum(_delta)::BIGINT AS _c FROM (\n      \
           SELECT {ref_sel}, 1::BIGINT AS _delta FROM _n{n_wh}\n      \
           UNION ALL\n      \
           SELECT {ref_sel}, -1::BIGINT AS _delta FROM _o{o_wh}\n    \
         ) AS _src GROUP BY {ref_cols} HAVING sum(_delta)::BIGINT > 0\n  \
       ),\n  \
       _u AS (\n    \
         INSERT INTO {rt} ({ref_cols}, _c_n) SELECT {ref_cols}, _c FROM _d\n    \
         ON CONFLICT ({ref_cols}) DO UPDATE SET _c_n = {rt}._c_n + EXCLUDED._c_n\n    \
         RETURNING {ref_cols}, _c_n\n  \
       ),\n  \
       _inc AS (\n    \
         SELECT {}count(*)::BIGINT AS _add FROM _u JOIN _d ON {join_ref_u} WHERE _u._c_n = _d._c{}\n  \
       )\n  \
       {};\n  \
       WITH _d AS (\n    \
         SELECT {ref_cols}, (-sum(_delta))::BIGINT AS _c FROM (\n      \
           SELECT {ref_sel}, 1::BIGINT AS _delta FROM _n{n_wh}\n      \
           UNION ALL\n      \
           SELECT {ref_sel}, -1::BIGINT AS _delta FROM _o{o_wh}\n    \
         ) AS _src GROUP BY {ref_cols} HAVING sum(_delta)::BIGINT < 0\n  \
       ),\n  \
       _u AS (\n    \
         UPDATE {rt} AS _t SET _c_n = _t._c_n - _d._c FROM _d WHERE {join_ref}\n    \
         RETURNING {}_t._c_n\n  \
       ),\n  \
       _dec AS (\n    \
         SELECT {}count(*)::BIGINT AS _sub FROM _u WHERE _c_n <= 0{}\n  \
       )\n  \
       {};\n  \
       DELETE FROM {rt} AS _t USING (SELECT DISTINCT {ref_sel} FROM _o{o_wh}) AS _d\n  \
       WHERE _t._c_n <= 0 AND {join_ref};\n  \
       {}\
       RETURN NULL;\n\
     END;\n\
     $$;\n\
     CREATE OR REPLACE FUNCTION {fnp}_t() RETURNS TRIGGER LANGUAGE plpgsql AS $$\n\
     BEGIN\n  \
       TRUNCATE {rt};\n  \
       {};\n  \
       RETURN NULL;\n\
     END;\n\
     $$;",
    if is_global {
      String::new()
    } else {
      format!("{ret_u_cols}, ")
    },
    if is_global {
      String::new()
    } else {
      format!(" GROUP BY {ret_u_cols}")
    },
    if is_global {
      format!(
        "UPDATE {ct} AS _t SET _c_n = _t._c_n + _inc._add FROM _inc WHERE _t._c_k = 0 AND _inc._add > 0"
      )
    } else {
      let key_csv = view.key_col_li.join(", ");
      format!(
        "INSERT INTO {ct} ({key_csv}, _c_n) SELECT {key_csv}, _add FROM _inc WHERE _add > 0\n  \
         ON CONFLICT ({key_csv}) DO UPDATE SET _c_n = {ct}._c_n + EXCLUDED._c_n"
      )
    },
    if is_global {
      String::new()
    } else {
      format!("{u_t_cols}, ")
    },
    if is_global {
      String::new()
    } else {
      format!("{}, ", view.key_col_li.join(", "))
    },
    if is_global {
      String::new()
    } else {
      format!(" GROUP BY {}", view.key_col_li.join(", "))
    },
    if is_global {
      format!(
        "UPDATE {ct} AS _t SET _c_n = _t._c_n - _dec._sub FROM _dec WHERE _t._c_k = 0 AND _dec._sub > 0"
      )
    } else {
      format!("UPDATE {ct} AS _t SET _c_n = _t._c_n - _d._sub FROM _dec AS _d WHERE {join_cnt}")
    },
    if is_global {
      String::new()
    } else {
      let key_csv = view.key_col_li.join(", ");
      format!(
        "DELETE FROM {ct} AS _t USING (SELECT DISTINCT {key_csv} FROM _o{o_wh}) AS _d\n  \
         WHERE _t._c_n <= 0 AND {join_cnt};\n  "
      )
    },
    if is_global {
      format!("UPDATE {ct} SET _c_n = 0 WHERE _c_k = 0")
    } else {
      format!("TRUNCATE {ct}")
    }
  );
  emit_trigger_bind(out, tbl_name, &tg, &fnp, true);
  out.push('\n');
}

fn emit_view_ddl(out: &mut String, catalog: &Catalog, view: &CountViewDef) {
  let tbl = catalog.table(&view.table).expect("validated count table");
  match &view.kind {
    CountViewKind::TableTotal => emit_table_total_ddl(out, view),
    CountViewKind::GlobalFiltered => emit_global_filtered_ddl(out, tbl, view),
    CountViewKind::GroupHash => emit_group_hash_ddl(out, tbl, view),
    CountViewKind::Range { range_col } => {
      let rcol = tbl.col(range_col).expect("validated range col");
      match rcol.ty {
        SqlType::Text => emit_range_text_ddl(out, tbl, view, range_col),
        SqlType::U8 => emit_range_u8_ddl(out, tbl, view, range_col),
        ty => emit_range_int2_ddl(out, tbl, view, range_col, ty),
      }
    }
    CountViewKind::Distinct { distinct_col } => emit_distinct_ddl(out, tbl, view, distinct_col),
  }
}

struct RewriteCtx<'a> {
  catalog: &'a Catalog,
  param_map: &'a HashMap<&'a str, u32>,
  stmt_by_span: HashMap<Span, &'a SelectStmt>,
  bound_by_span: HashMap<Span, &'a BoundSelect>,
}

fn index_ast_stmt<'a>(stmt: &'a Stmt, out: &mut HashMap<Span, &'a SelectStmt>) {
  match stmt {
    Stmt::With { cte_li, main } => {
      for c in cte_li {
        index_ast_stmt(&c.stmt, out);
      }
      index_ast_stmt(main, out);
    }
    Stmt::Select(sel) => index_ast_select(sel, out),
    Stmt::Insert {
      source,
      on_conflict,
      returning_li,
      ..
    } => {
      match source {
        InsertSource::Values(v_li) => {
          for e in v_li {
            index_ast_expr(e, out);
          }
        }
        InsertSource::Select(sel) => index_ast_select(sel, out),
      }
      if let Some(oc) = on_conflict
        && let ConflictAction::Update { set_li, where_pred } = &oc.action
      {
        for a in set_li {
          index_ast_expr(&a.val, out);
        }
        if let Some(wp) = where_pred {
          index_ast_expr(wp, out);
        }
      }
      for r in returning_li {
        index_ast_expr(&r.expr, out);
      }
    }
    Stmt::Update {
      set_li,
      where_pred,
      returning_li,
      ..
    } => {
      for a in set_li {
        index_ast_expr(&a.val, out);
      }
      if let Some(wp) = where_pred {
        index_ast_expr(wp, out);
      }
      for r in returning_li {
        index_ast_expr(&r.expr, out);
      }
    }
    Stmt::Delete {
      where_pred,
      returning_li,
      ..
    } => {
      if let Some(wp) = where_pred {
        index_ast_expr(wp, out);
      }
      for r in returning_li {
        index_ast_expr(&r.expr, out);
      }
    }
  }
}

fn index_ast_select<'a>(sel: &'a SelectStmt, out: &mut HashMap<Span, &'a SelectStmt>) {
  out.insert(sel.span, sel);
  for p in &sel.proj_li {
    index_ast_expr(&p.expr, out);
  }
  for fr in &sel.from_li {
    if let Some(on) = &fr.join_on {
      index_ast_expr(on, out);
    }
  }
  if let Some(wp) = &sel.where_pred {
    index_ast_expr(wp, out);
  }
  for g in &sel.group_by_li {
    index_ast_expr(g, out);
  }
  for o in &sel.order_li {
    index_ast_expr(&o.expr, out);
  }
  if let Some(l) = &sel.limit {
    index_ast_expr(l, out);
  }
  if let Some(off) = &sel.offset {
    index_ast_expr(off, out);
  }
}

fn index_ast_expr<'a>(expr: &'a Expr, out: &mut HashMap<Span, &'a SelectStmt>) {
  match expr {
    Expr::Neg(e)
    | Expr::Not(e)
    | Expr::CountDistinct(e)
    | Expr::Cast { expr: e, .. }
    | Expr::IsNull { expr: e, .. } => {
      index_ast_expr(e, out);
    }
    Expr::Binary { lhs, rhs, .. } => {
      index_ast_expr(lhs, out);
      index_ast_expr(rhs, out);
    }
    Expr::In { expr: e, list, .. } => {
      index_ast_expr(e, out);
      for item in list {
        index_ast_expr(item, out);
      }
    }
    Expr::Call { arg_li, .. } | Expr::Tuple(arg_li) => {
      for item in arg_li {
        index_ast_expr(item, out);
      }
    }
    Expr::Subquery(s) | Expr::Exists(s) => index_ast_stmt(s, out),
    _ => {}
  }
}

fn index_bound_stmt<'a>(stmt: &'a BoundStmt, out: &mut HashMap<Span, &'a BoundSelect>) {
  match stmt {
    BoundStmt::With { cte_li, main } => {
      for c in cte_li {
        index_bound_stmt(&c.stmt, out);
      }
      index_bound_stmt(main, out);
    }
    BoundStmt::Select(sel) => index_bound_select(sel, out),
    BoundStmt::Insert(ins) => {
      match &ins.source {
        BoundInsertSource::Values(v_li) => {
          for e in v_li {
            index_bound_expr(e, out);
          }
        }
        BoundInsertSource::CteSelect { proj_li, .. } => {
          for e in proj_li {
            index_bound_expr(e, out);
          }
        }
      }
      if let Some(c) = &ins.conflict
        && let BoundConflictAction::Update { set_li, where_pred } = &c.action
      {
        for a in set_li {
          index_bound_expr(&a.val, out);
        }
        if let Some(wp) = where_pred {
          index_bound_expr(wp, out);
        }
      }
      for r in &ins.returning_li {
        index_bound_expr(&r.expr, out);
      }
    }
    BoundStmt::Update(upd) => index_bound_update(upd, out),
    BoundStmt::Delete(del) => index_bound_delete(del, out),
  }
}

fn index_bound_update<'a>(upd: &'a BoundUpdate, out: &mut HashMap<Span, &'a BoundSelect>) {
  for (_, e) in &upd.set_li {
    index_bound_expr(e, out);
  }
  for step in &upd.step_li {
    index_step_exprs(step, out);
  }
}

fn index_bound_delete<'a>(del: &'a BoundDelete, out: &mut HashMap<Span, &'a BoundSelect>) {
  for step in &del.step_li {
    index_step_exprs(step, out);
  }
  if let Some(l) = &del.limit {
    index_bound_expr(l, out);
  }
}

fn index_step_exprs<'a>(step: &'a TableStep, out: &mut HashMap<Span, &'a BoundSelect>) {
  use crate::kv::plan::TableAccess;
  match &step.access {
    TableAccess::PkGet { key_expr } => index_bound_expr(key_expr, out),
    TableAccess::PkIn { key_expr_li }
    | TableAccess::UniqueGet { key_expr_li, .. }
    | TableAccess::UniqueIn { key_expr_li, .. } => {
      for e in key_expr_li {
        index_bound_expr(e, out);
      }
    }
    TableAccess::IndexScan {
      eq_expr_li, range, ..
    } => {
      for e in eq_expr_li {
        index_bound_expr(e, out);
      }
      if let Some(r) = range {
        for e in r.iter() {
          index_bound_expr(e, out);
        }
      }
    }
    TableAccess::IndexIn {
      eq_expr_li,
      in_expr_li,
      ..
    } => {
      for e in eq_expr_li.iter().chain(in_expr_li.iter()) {
        index_bound_expr(e, out);
      }
    }
    TableAccess::PartitionUnion { eq_expr_li, .. } => {
      for e in eq_expr_li {
        index_bound_expr(e, out);
      }
    }
    TableAccess::AdaptiveScan { cand_li } => {
      for c in cand_li {
        for e in &c.eq_expr_li {
          index_bound_expr(e, out);
        }
        if let Some(r) = &c.range {
          for e in r.iter() {
            index_bound_expr(e, out);
          }
        }
        for e in &c.post_filter_li {
          index_bound_expr(e, out);
        }
      }
    }
    TableAccess::Union { branch_li } => {
      for b in branch_li {
        index_step_exprs(b, out);
      }
    }
    TableAccess::PkScan { .. } => {}
  }
  for p in &step.post_filter_li {
    index_bound_expr(p, out);
  }
}

fn index_bound_select<'a>(sel: &'a BoundSelect, out: &mut HashMap<Span, &'a BoundSelect>) {
  out.insert(sel.span, sel);
  for p in &sel.proj_li {
    index_bound_expr(&p.expr, out);
  }
  for cf in &sel.const_filter_li {
    index_bound_expr(cf, out);
  }
  for step in &sel.step_li {
    index_step_exprs(step, out);
  }
  for g in &sel.group_by_li {
    index_bound_expr(g, out);
  }
  for o in &sel.order_li {
    index_bound_expr(&o.expr, out);
  }
  if let Some(l) = &sel.limit {
    index_bound_expr(l, out);
  }
  if let Some(off) = &sel.offset {
    index_bound_expr(off, out);
  }
  if let Some(cp) = &sel.count_plan {
    match cp.as_ref() {
      CountQueryPlan::Scalar { expr, .. } => index_combine_exprs(expr, out),
      CountQueryPlan::Grouped { eq_bind_li, .. } => {
        for (_, e) in eq_bind_li {
          index_bound_expr(e, out);
        }
      }
    }
  }
}

fn index_combine_exprs<'a>(c: &'a CountCombine, out: &mut HashMap<Span, &'a BoundSelect>) {
  match c {
    CountCombine::Zero => {}
    CountCombine::Single(lk) => index_lookup_exprs(lk, out),
    CountCombine::Sum(li) => {
      for lk in li {
        index_lookup_exprs(lk, out);
      }
    }
    CountCombine::InclExcl { a, b, ab } => {
      index_lookup_exprs(a, out);
      index_lookup_exprs(b, out);
      index_lookup_exprs(ab, out);
    }
  }
}

fn index_lookup_exprs<'a>(lk: &'a CountLookup, out: &mut HashMap<Span, &'a BoundSelect>) {
  for g in &lk.guard_li {
    index_bound_expr(g, out);
  }
  match &lk.kind {
    CountLookupKind::Total | CountLookupKind::Global => {}
    CountLookupKind::Eq(li) => {
      for (_, e) in li {
        index_bound_expr(e, out);
      }
    }
    CountLookupKind::In {
      eq_li, in_expr_li, ..
    } => {
      for (_, e) in eq_li {
        index_bound_expr(e, out);
      }
      for e in in_expr_li {
        index_bound_expr(e, out);
      }
    }
    CountLookupKind::Range {
      eq_li,
      lower,
      upper,
      ..
    } => {
      for (_, e) in eq_li {
        index_bound_expr(e, out);
      }
      if let Some(b) = lower {
        index_bound_expr(&b.expr, out);
      }
      if let Some(b) = upper {
        index_bound_expr(&b.expr, out);
      }
    }
  }
}

fn index_bound_expr<'a>(expr: &'a BoundExpr<BoundStmt>, out: &mut HashMap<Span, &'a BoundSelect>) {
  match expr {
    Expr::Neg(e)
    | Expr::Not(e)
    | Expr::CountDistinct(e)
    | Expr::Cast { expr: e, .. }
    | Expr::IsNull { expr: e, .. } => {
      index_bound_expr(e, out);
    }
    Expr::Binary { lhs, rhs, .. } => {
      index_bound_expr(lhs, out);
      index_bound_expr(rhs, out);
    }
    Expr::In { expr: e, list, .. } => {
      index_bound_expr(e, out);
      for item in list {
        index_bound_expr(item, out);
      }
    }
    Expr::Call { arg_li, .. } | Expr::Tuple(arg_li) => {
      for item in arg_li {
        index_bound_expr(item, out);
      }
    }
    Expr::Subquery(s) | Expr::Exists(s) => index_bound_stmt(s, out),
    _ => {}
  }
}

fn render_bound_expr(out: &mut String, ctx: &RewriteCtx<'_>, expr: &BoundExpr<BoundStmt>) {
  let mut ibuf = ItoaBuf::new();
  match expr {
    Expr::Param(idx) => {
      out.push('$');
      out.push_str(ibuf.format(*idx));
    }
    Expr::Col { qualifier, name } => {
      if let Some(q) = qualifier {
        out.push_str(q);
        out.push('.');
      }
      out.push_str(name);
    }
    Expr::Int(v) => out.push_str(ibuf.format(*v)),
    Expr::Str(s) => push_pg_str_lit(out, s),
    Expr::Bool(b) => out.push_str(if *b { "TRUE" } else { "FALSE" }),
    Expr::Null => out.push_str("NULL"),
    Expr::Neg(inner) => {
      out.push('-');
      render_bound_atom(out, ctx, inner);
    }
    Expr::Not(inner) => {
      out.push_str("NOT ");
      render_bound_atom(out, ctx, inner);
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
      render_bound_atom(out, ctx, expr);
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
        render_bound_expr(out, ctx, a);
      }
      out.push(')');
    }
    Expr::CountDistinct(arg) => {
      out.push_str("count(DISTINCT ");
      render_bound_expr(out, ctx, arg);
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
      render_bound_expr(out, ctx, lhs);
      if wrap_lhs {
        out.push(')');
      }
      out.push(' ');
      out.push_str(bin_op_sql(*op));
      out.push(' ');
      if wrap_rhs {
        out.push('(');
      }
      render_bound_expr(out, ctx, rhs);
      if wrap_rhs {
        out.push(')');
      }
    }
    Expr::IsNull { expr, negated } => {
      render_bound_atom(out, ctx, expr);
      out.push_str(if *negated { " IS NOT NULL" } else { " IS NULL" });
    }
    Expr::In {
      expr,
      list,
      negated,
    } => {
      render_bound_atom(out, ctx, expr);
      out.push_str(if *negated { " NOT IN (" } else { " IN (" });
      for (i, item) in list.iter().enumerate() {
        if i > 0 {
          out.push_str(", ");
        }
        render_bound_expr(out, ctx, item);
      }
      out.push(')');
    }
    Expr::Tuple(li) => {
      out.push('(');
      for (i, item) in li.iter().enumerate() {
        if i > 0 {
          out.push_str(", ");
        }
        render_bound_expr(out, ctx, item);
      }
      out.push(')');
    }
    Expr::Subquery(sub) => {
      out.push('(');
      render_bound_stmt_with_ast(out, ctx, sub);
      out.push(')');
    }
    Expr::Exists(sub) => {
      out.push_str("EXISTS (");
      render_bound_stmt_with_ast(out, ctx, sub);
      out.push(')');
    }
    Expr::NowEpoch => out.push_str("FLOOR(EXTRACT(EPOCH FROM now()))::BIGINT"),
  }
}

fn render_bound_atom(out: &mut String, ctx: &RewriteCtx<'_>, expr: &BoundExpr<BoundStmt>) {
  let paren = matches!(
    expr,
    Expr::Binary { .. } | Expr::IsNull { .. } | Expr::In { .. }
  );
  if paren {
    out.push('(');
  }
  render_bound_expr(out, ctx, expr);
  if paren {
    out.push(')');
  }
}

fn render_bound_stmt_with_ast(out: &mut String, ctx: &RewriteCtx<'_>, stmt: &BoundStmt) {
  match stmt {
    BoundStmt::Select(bs) => {
      if let Some(cp) = &bs.count_plan {
        render_count_select(out, ctx, bs, cp);
      } else if let Some(ast_sel) = ctx.stmt_by_span.get(&bs.span) {
        render_rewritten_select(out, ctx, ast_sel);
      } else {
        unreachable!("missing AST select for span");
      }
    }
    BoundStmt::With { .. } | BoundStmt::Insert(_) | BoundStmt::Update(_) | BoundStmt::Delete(_) => {
      unreachable!("unexpected non-SELECT inside expression subquery")
    }
  }
}

fn render_lookup_sql(out: &mut String, ctx: &RewriteCtx<'_>, lk: &CountLookup) {
  let view = &ctx.catalog.count_view_li[lk.view_idx];
  let core = {
    let mut s = String::new();
    match &lk.kind {
      CountLookupKind::Total => {
        let ct = cnt_table_name(view);
        let _ = write!(s, "(SELECT COALESCE(sum(_c_n), 0)::BIGINT FROM {ct})");
      }
      CountLookupKind::Global => {
        let ct = cnt_table_name(view);
        let _ = write!(
          s,
          "(SELECT COALESCE(_c_n, 0::BIGINT) FROM {ct} WHERE _c_k = 0)"
        );
      }
      CountLookupKind::Eq(eq_li) => {
        let ct = cnt_table_name(view);
        let mut conds = Vec::with_capacity(eq_li.len());
        for (c, ex) in eq_li {
          let mut e = String::new();
          render_bound_expr(&mut e, ctx, ex);
          conds.push(format!("{c} = {e}"));
        }
        let _ = write!(
          s,
          "COALESCE((SELECT _c_n FROM {ct} WHERE {}), 0::BIGINT)",
          conds.join(" AND ")
        );
      }
      CountLookupKind::In {
        eq_li,
        in_col,
        in_expr_li,
      } => {
        let ct = cnt_table_name(view);
        let mut conds = Vec::with_capacity(eq_li.len() + 1);
        for (c, ex) in eq_li {
          let mut e = String::new();
          render_bound_expr(&mut e, ctx, ex);
          conds.push(format!("{c} = {e}"));
        }
        let items: Vec<String> = in_expr_li
          .iter()
          .map(|ex| {
            let mut e = String::new();
            render_bound_expr(&mut e, ctx, ex);
            e
          })
          .collect();
        conds.push(format!("{in_col} IN ({})", items.join(", ")));
        let _ = write!(
          s,
          "(SELECT COALESCE(sum(_c_n), 0)::BIGINT FROM {ct} WHERE {})",
          conds.join(" AND ")
        );
      }
      CountLookupKind::Range {
        eq_li,
        range_col,
        lower,
        upper,
      } => {
        let tbl = ctx.catalog.table(&view.table).expect("validated table");
        let r_ty = tbl.col(range_col).expect("validated range col").ty;
        let pg_rty = pg_type_name(r_ty);
        let fn_get = cnt_rng_fn_name(view);
        let eq_map: HashMap<&str, &BoundExpr<BoundStmt>> =
          eq_li.iter().map(|(c, e)| (c.as_str(), e)).collect();
        let mut args: Vec<String> = Vec::with_capacity(view.key_col_li.len() + 6);
        for k in &view.key_col_li {
          let mut e = String::new();
          render_bound_expr(&mut e, ctx, eq_map[k.as_str()]);
          args.push(e);
        }
        let push_bound = |args: &mut Vec<String>, b: Option<&RangeBound>| {
          if let Some(rb) = b {
            args.push("TRUE".to_owned());
            let mut e = String::new();
            render_bound_expr(&mut e, ctx, &rb.expr);
            args.push(e);
            args.push(if rb.inclusive { "TRUE" } else { "FALSE" }.to_owned());
          } else {
            args.push("FALSE".to_owned());
            args.push(format!("NULL::{pg_rty}"));
            args.push("FALSE".to_owned());
          }
        };
        push_bound(&mut args, lower.as_ref());
        push_bound(&mut args, upper.as_ref());
        let _ = write!(s, "{fn_get}({})", args.join(", "));
      }
    }
    s
  };

  if lk.guard_li.is_empty() {
    out.push_str(&core);
  } else {
    let guards: Vec<String> = lk
      .guard_li
      .iter()
      .map(|g| {
        let mut s = String::new();
        render_bound_expr(&mut s, ctx, g);
        s
      })
      .collect();
    let _ = write!(
      out,
      "CASE WHEN {} THEN {core} ELSE 0::BIGINT END",
      guards.join(" AND ")
    );
  }
}

fn render_group_proj_expr(
  out: &mut String,
  p: &CountGroupProj,
  sub_idx_map: &HashMap<usize, usize>,
) {
  let cast_sfx = |cty: Option<SqlType>| match cty {
    Some(ty) => format!("::{}", pg_type_name(ty)),
    None => String::new(),
  };
  match p {
    CountGroupProj::KeyCol { col, .. } => {
      let _ = write!(out, "_g.{col}");
    }
    CountGroupProj::CountAll { cast_ty } => {
      let _ = write!(out, "_g._c_n{}", cast_sfx(*cast_ty));
    }
    CountGroupProj::CountZero { cast_ty } => {
      let ty_s = match cast_ty {
        Some(ty) => pg_type_name(*ty),
        None => "BIGINT",
      };
      let _ = write!(out, "0::{ty_s}");
    }
    CountGroupProj::CountSubView {
      cast_ty, view_idx, ..
    } => {
      let s_id = sub_idx_map[view_idx];
      let _ = write!(
        out,
        "COALESCE(_s{s_id}._c_n, 0::BIGINT){}",
        cast_sfx(*cast_ty)
      );
    }
  }
}

fn render_count_select(
  out: &mut String,
  ctx: &RewriteCtx<'_>,
  bs: &BoundSelect,
  cp: &CountQueryPlan,
) {
  match cp {
    CountQueryPlan::Scalar { cast_ty, expr } => {
      let mut num = String::new();
      match expr.as_ref() {
        CountCombine::Zero => num.push_str("0::BIGINT"),
        CountCombine::Single(lk) => render_lookup_sql(&mut num, ctx, lk),
        CountCombine::Sum(li) => {
          num.push('(');
          for (i, lk) in li.iter().enumerate() {
            if i > 0 {
              num.push_str(" + ");
            }
            render_lookup_sql(&mut num, ctx, lk);
          }
          num.push(')');
        }
        CountCombine::InclExcl { a, b, ab } => {
          num.push('(');
          render_lookup_sql(&mut num, ctx, a);
          num.push_str(" + ");
          render_lookup_sql(&mut num, ctx, b);
          num.push_str(" - ");
          render_lookup_sql(&mut num, ctx, ab);
          num.push(')');
        }
      }
      let guarded = if bs.const_filter_li.is_empty() {
        num
      } else {
        let cfs: Vec<String> = bs
          .const_filter_li
          .iter()
          .map(|cf| {
            let mut s = String::new();
            render_bound_expr(&mut s, ctx, cf);
            s
          })
          .collect();
        format!(
          "CASE WHEN {} THEN {num} ELSE 0::BIGINT END",
          cfs.join(" AND ")
        )
      };
      out.push_str("SELECT ");
      if let Some(ty) = cast_ty {
        let _ = write!(out, "({guarded})::{}", pg_type_name(*ty));
      } else {
        out.push_str(&guarded);
      }
      if let Some(lim) = &bs.limit {
        out.push_str(" LIMIT ");
        render_bound_expr(out, ctx, lim);
      }
      if let Some(off) = &bs.offset {
        out.push_str(" OFFSET ");
        render_bound_expr(out, ctx, off);
      }
    }
    CountQueryPlan::Grouped {
      view_idx,
      eq_bind_li,
      proj_li,
      order_li,
      ..
    } => {
      let view = &ctx.catalog.count_view_li[*view_idx];
      let tbl = ctx.catalog.table(&view.table).expect("validated table");
      let outer_ct = cnt_table_name(view);
      let null_distinct = view_uses_null_distinct_keys(tbl, view);

      let mut sub_views: Vec<usize> = Vec::new();
      let mut sub_idx_map: HashMap<usize, usize> = HashMap::new();
      for p in proj_li {
        if let CountGroupProj::CountSubView {
          view_idx: sub_vidx, ..
        } = p
          && !sub_idx_map.contains_key(sub_vidx)
        {
          let id = sub_views.len();
          sub_idx_map.insert(*sub_vidx, id);
          sub_views.push(*sub_vidx);
        }
      }

      out.push_str("SELECT ");
      for (i, p) in proj_li.iter().enumerate() {
        if i > 0 {
          out.push_str(", ");
        }
        render_group_proj_expr(out, p, &sub_idx_map);
      }
      let _ = write!(out, " FROM {outer_ct} AS _g");

      for (s_id, &sub_vidx) in sub_views.iter().enumerate() {
        let sub_view = &ctx.catalog.count_view_li[sub_vidx];
        let sub_ct = cnt_table_name(sub_view);
        let join_cond = format_key_join_eq(
          tbl,
          &view.key_col_li,
          "_g",
          &format!("_s{s_id}"),
          null_distinct,
        );
        let _ = write!(out, " LEFT JOIN {sub_ct} AS _s{s_id} ON {join_cond}");
      }

      let mut wheres = Vec::with_capacity(bs.const_filter_li.len() + eq_bind_li.len());
      for cf in &bs.const_filter_li {
        let mut s = String::new();
        render_bound_expr(&mut s, ctx, cf);
        wheres.push(s);
      }
      for (c, ex) in eq_bind_li {
        let mut e = String::new();
        render_bound_expr(&mut e, ctx, ex);
        wheres.push(format!("_g.{c} = {e}"));
      }
      if !wheres.is_empty() {
        out.push_str(" WHERE ");
        out.push_str(&wheres.join(" AND "));
      }

      if !order_li.is_empty() {
        out.push_str(" ORDER BY ");
        for (i, ord) in order_li.iter().enumerate() {
          if i > 0 {
            out.push_str(", ");
          }
          match ord.target {
            GroupOrderTarget::KeyCol { key_pos } => {
              let _ = write!(out, "_g.{}", view.key_col_li[key_pos]);
            }
            GroupOrderTarget::ProjCount { proj_idx } => {
              render_group_proj_expr(out, &proj_li[proj_idx], &sub_idx_map);
            }
          }
          out.push_str(if ord.asc { " ASC" } else { " DESC" });
          if ord.nulls_first != !ord.asc {
            out.push_str(if ord.nulls_first {
              " NULLS FIRST"
            } else {
              " NULLS LAST"
            });
          }
        }
      }

      if let Some(lim) = &bs.limit {
        out.push_str(" LIMIT ");
        render_bound_expr(out, ctx, lim);
      }
      if let Some(off) = &bs.offset {
        out.push_str(" OFFSET ");
        render_bound_expr(out, ctx, off);
      }
    }
  }
}

fn render_rewritten_select(out: &mut String, ctx: &RewriteCtx<'_>, sel: &SelectStmt) {
  if let Some(bs) = ctx.bound_by_span.get(&sel.span)
    && let Some(cp) = &bs.count_plan
  {
    render_count_select(out, ctx, bs, cp);
    return;
  }

  out.push_str("SELECT ");
  if sel.distinct {
    out.push_str("DISTINCT ");
  }
  for (i, item) in sel.proj_li.iter().enumerate() {
    if i > 0 {
      out.push_str(", ");
    }
    render_rewritten_select_item(out, ctx, item);
  }
  if !sel.from_li.is_empty() {
    out.push_str(" FROM ");
    render_from_li(out, &sel.from_li, ctx.param_map);
  }
  if let Some(wp) = &sel.where_pred {
    out.push_str(" WHERE ");
    render_rewritten_ast_expr(out, ctx, wp);
  }
  if !sel.group_by_li.is_empty() {
    out.push_str(" GROUP BY ");
    for (i, g) in sel.group_by_li.iter().enumerate() {
      if i > 0 {
        out.push_str(", ");
      }
      render_rewritten_ast_expr(out, ctx, g);
    }
  }
  if !sel.order_li.is_empty() {
    out.push_str(" ORDER BY ");
    for (i, ord) in sel.order_li.iter().enumerate() {
      if i > 0 {
        out.push_str(", ");
      }
      render_order_item(out, ord, ctx.param_map);
    }
  }
  if let Some(lim) = &sel.limit {
    out.push_str(" LIMIT ");
    render_rewritten_ast_expr(out, ctx, lim);
  }
  if let Some(off) = &sel.offset {
    out.push_str(" OFFSET ");
    render_rewritten_ast_expr(out, ctx, off);
  }
}

fn render_rewritten_select_item(out: &mut String, ctx: &RewriteCtx<'_>, item: &SelectItem) {
  render_rewritten_ast_expr(out, ctx, &item.expr);
  if let Some(alias) = &item.alias {
    out.push_str(" AS ");
    out.push_str(alias);
  }
}

fn render_rewritten_ast_expr(out: &mut String, ctx: &RewriteCtx<'_>, expr: &Expr) {
  match expr {
    Expr::Subquery(sub) => {
      out.push('(');
      render_rewritten_stmt(out, ctx, sub);
      out.push(')');
    }
    Expr::Exists(sub) => {
      out.push_str("EXISTS (");
      render_rewritten_stmt(out, ctx, sub);
      out.push(')');
    }
    Expr::Neg(inner) => {
      out.push('-');
      render_rewritten_ast_atom(out, ctx, inner);
    }
    Expr::Not(inner) => {
      out.push_str("NOT ");
      render_rewritten_ast_atom(out, ctx, inner);
    }
    Expr::Cast { expr: inner, ty } => {
      if ty.integer()
        && let Expr::Int(_) | Expr::Neg(_) = inner.as_ref()
      {
        render_ast_expr(out, expr, ctx.param_map);
        return;
      }
      render_rewritten_ast_atom(out, ctx, inner);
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
        render_rewritten_ast_expr(out, ctx, a);
      }
      out.push(')');
    }
    Expr::CountDistinct(arg) => {
      out.push_str("count(DISTINCT ");
      render_rewritten_ast_expr(out, ctx, arg);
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
      render_rewritten_ast_expr(out, ctx, lhs);
      if wrap_lhs {
        out.push(')');
      }
      out.push(' ');
      out.push_str(bin_op_sql(*op));
      out.push(' ');
      if wrap_rhs {
        out.push('(');
      }
      render_rewritten_ast_expr(out, ctx, rhs);
      if wrap_rhs {
        out.push(')');
      }
    }
    Expr::IsNull {
      expr: inner,
      negated,
    } => {
      render_rewritten_ast_atom(out, ctx, inner);
      out.push_str(if *negated { " IS NOT NULL" } else { " IS NULL" });
    }
    Expr::In {
      expr: inner,
      list,
      negated,
    } => {
      render_rewritten_ast_atom(out, ctx, inner);
      out.push_str(if *negated { " NOT IN (" } else { " IN (" });
      for (i, item) in list.iter().enumerate() {
        if i > 0 {
          out.push_str(", ");
        }
        render_rewritten_ast_expr(out, ctx, item);
      }
      out.push(')');
    }
    Expr::Tuple(li) => {
      out.push('(');
      for (i, item) in li.iter().enumerate() {
        if i > 0 {
          out.push_str(", ");
        }
        render_rewritten_ast_expr(out, ctx, item);
      }
      out.push(')');
    }
    _ => render_ast_expr(out, expr, ctx.param_map),
  }
}

fn render_rewritten_ast_atom(out: &mut String, ctx: &RewriteCtx<'_>, expr: &Expr) {
  let paren = matches!(
    expr,
    Expr::Binary { .. } | Expr::IsNull { .. } | Expr::In { .. }
  );
  if paren {
    out.push('(');
  }
  render_rewritten_ast_expr(out, ctx, expr);
  if paren {
    out.push(')');
  }
}

fn render_rewritten_stmt(out: &mut String, ctx: &RewriteCtx<'_>, stmt: &Stmt) {
  match stmt {
    Stmt::With { cte_li, main } => {
      out.push_str("WITH ");
      for (i, cte) in cte_li.iter().enumerate() {
        if i > 0 {
          out.push_str(", ");
        }
        out.push_str(&cte.name);
        out.push_str(" AS (");
        render_rewritten_stmt(out, ctx, &cte.stmt);
        out.push(')');
      }
      out.push(' ');
      render_rewritten_stmt(out, ctx, main);
    }
    Stmt::Select(sel) => render_rewritten_select(out, ctx, sel),
    Stmt::Insert {
      table,
      col_li,
      source,
      on_conflict,
      returning_li,
      ..
    } => {
      let _ = write!(out, "INSERT INTO public.{table} ({})", col_li.join(", "));
      match source {
        InsertSource::Values(v_li) => {
          out.push_str(" VALUES (");
          for (i, v) in v_li.iter().enumerate() {
            if i > 0 {
              out.push_str(", ");
            }
            render_rewritten_ast_expr(out, ctx, v);
          }
          out.push(')');
        }
        InsertSource::Select(sel) => {
          out.push(' ');
          render_rewritten_select(out, ctx, sel);
        }
      }
      if let Some(oc) = on_conflict {
        if oc.target_col_li.is_empty() {
          out.push_str(" ON CONFLICT");
        } else {
          let _ = write!(out, " ON CONFLICT ({})", oc.target_col_li.join(", "));
        }
        match &oc.action {
          ConflictAction::Nothing => out.push_str(" DO NOTHING"),
          ConflictAction::Select => out.push_str(" DO SELECT"),
          ConflictAction::Update { set_li, where_pred } => {
            out.push_str(" DO UPDATE SET ");
            for (i, a) in set_li.iter().enumerate() {
              if i > 0 {
                out.push_str(", ");
              }
              out.push_str(&a.col);
              out.push_str(" = ");
              render_rewritten_ast_expr(out, ctx, &a.val);
            }
            if let Some(wp) = where_pred {
              out.push_str(" WHERE ");
              render_rewritten_ast_expr(out, ctx, wp);
            }
          }
        }
      }
      if !returning_li.is_empty() {
        out.push_str(" RETURNING ");
        for (i, r) in returning_li.iter().enumerate() {
          if i > 0 {
            out.push_str(", ");
          }
          render_rewritten_select_item(out, ctx, r);
        }
      }
    }
    Stmt::Update {
      table,
      alias,
      set_li,
      from_li,
      where_pred,
      returning_li,
      ..
    } => {
      let _ = write!(out, "UPDATE public.{table}");
      if let Some(a) = alias {
        let _ = write!(out, " AS {a}");
      }
      out.push_str(" SET ");
      for (i, a) in set_li.iter().enumerate() {
        if i > 0 {
          out.push_str(", ");
        }
        out.push_str(&a.col);
        out.push_str(" = ");
        render_rewritten_ast_expr(out, ctx, &a.val);
      }
      if !from_li.is_empty() {
        out.push_str(" FROM ");
        render_from_li(out, from_li, ctx.param_map);
      }
      if let Some(wp) = where_pred {
        out.push_str(" WHERE ");
        render_rewritten_ast_expr(out, ctx, wp);
      }
      if !returning_li.is_empty() {
        out.push_str(" RETURNING ");
        for (i, r) in returning_li.iter().enumerate() {
          if i > 0 {
            out.push_str(", ");
          }
          render_rewritten_select_item(out, ctx, r);
        }
      }
    }
    Stmt::Delete {
      table,
      alias,
      using_li,
      where_pred,
      returning_li,
      ..
    } => {
      let _ = write!(out, "DELETE FROM public.{table}");
      if let Some(a) = alias {
        let _ = write!(out, " AS {a}");
      }
      if !using_li.is_empty() {
        out.push_str(" USING ");
        render_from_li(out, using_li, ctx.param_map);
      }
      if let Some(wp) = where_pred {
        out.push_str(" WHERE ");
        render_rewritten_ast_expr(out, ctx, wp);
      }
      if !returning_li.is_empty() {
        out.push_str(" RETURNING ");
        for (i, r) in returning_li.iter().enumerate() {
          if i > 0 {
            out.push_str(", ");
          }
          render_rewritten_select_item(out, ctx, r);
        }
      }
    }
  }
}

fn emit_rewritten_fn(out: &mut String, catalog: &Catalog, decl: &FnDecl, body: &BoundStmt) -> bool {
  let mut bound_by_span = HashMap::new();
  index_bound_stmt(body, &mut bound_by_span);
  if !bound_by_span.values().any(|bs| bs.count_plan.is_some()) {
    return false;
  }

  let mut stmt_by_span = HashMap::new();
  index_ast_stmt(&decl.body, &mut stmt_by_span);

  let mut param_map = HashMap::with_capacity(decl.param_li.len());
  for (i, p) in decl.param_li.iter().enumerate() {
    param_map.insert(p.name.as_str(), (i as u32) + 1);
  }
  let ctx = RewriteCtx {
    catalog,
    param_map: &param_map,
    stmt_by_span,
    bound_by_span,
  };

  let params: Vec<String> = decl
    .param_li
    .iter()
    .map(|p| format!("{} {}", p.name, pg_type_name(p.ty)))
    .collect();
  let ret_sql = match &decl.ret {
    FnRet::Void => "VOID".to_owned(),
    FnRet::Scalar(ty) => pg_type_name(*ty).to_owned(),
    FnRet::SetOf(ty) => format!("SETOF {}", pg_type_name(*ty)),
    FnRet::Table(col_li) => {
      let cols: Vec<String> = col_li
        .iter()
        .map(|c| format!("{} {}", c.name, pg_type_name(c.ty)))
        .collect();
      format!("TABLE({})", cols.join(", "))
    }
  };
  let vol_sql = match decl.volatility {
    Volatility::Volatile => "",
    Volatility::Stable => "\nSTABLE",
    Volatility::Immutable => "\nIMMUTABLE",
  };
  let strict_sql = if decl.strict { "\nSTRICT" } else { "" };

  let mut sql_body = String::with_capacity(256);
  render_rewritten_stmt(&mut sql_body, &ctx, &decl.body);

  let _ = writeln!(
    out,
    "CREATE OR REPLACE FUNCTION {}({})\n\
     RETURNS {ret_sql}\n\
     LANGUAGE sql{vol_sql}{strict_sql}\n\
     AS $$\n  \
       {sql_body};\n\
     $$;\n",
    decl.name,
    params.join(", "),
  );
  true
}

/// Emit PostgreSQL materialized `_cnt_*` DDL/triggers and rewritten count-query functions.
pub(crate) fn emit_pg_cnt_sql(
  catalog: &Catalog,
  entry_li: &[PlanEntry<'_>],
  skip_views: &HashSet<CountViewSpec>,
) -> PgCntSql {
  let mut ddl = String::from(CNT_HEADER);
  let mut fn_sql = String::from(CNT_HEADER);
  ddl.push('\n');
  fn_sql.push('\n');

  for view in &catalog.count_view_li {
    if !skip_views.contains(&view.spec()) {
      emit_view_ddl(&mut ddl, catalog, view);
    }
  }

  for entry in entry_li {
    emit_rewritten_fn(&mut fn_sql, catalog, entry.decl, &entry.plan.body);
  }

  PgCntSql { ddl, fn_sql }
}
