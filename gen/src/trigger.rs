//! Bind typed SQL commands to transient audit inputs. Never persist command arguments.
use std::fmt::Write;

use crate::{
  Error, Result,
  kv::{plan::selects_exists, schema::Catalog},
  module::check_ident,
  pg::stream_sql::pg_type_name,
  sql::ast::{
    ConflictAction, FnDecl, FnParam, FnRet, InsertSource, OnConflict, SqlType, Stmt, TableDecl,
  },
};

#[derive(Debug, Clone, Copy, Default)]
enum Field {
  #[default]
  Zero,
  Param(usize),
  Output,
  Column(usize),
}

#[derive(Debug, Clone, Copy)]
pub(crate) struct Trigger {
  uid: Field,
  op: Field,
  device: Field,
  site: Field,
  org: Field,
  project: Field,
  count: bool,
}

// Code emitted for both site scopes depends on the audit module's fixed row layout.
pub(crate) fn check_layout(catalog: &Catalog) -> Result<()> {
  let invalid = || Error::Check("incompatible audit module for command triggers".into());
  let log = catalog.table("audit_log").ok_or_else(invalid)?;
  let action = catalog.table("audit_action").ok_or_else(invalid)?;
  if log.pk_col != "id"
    || action.pk_col != "id"
    || !action.index_li.iter().any(|i| {
      i.name == "audit_action_val_uidx"
        && i.unique
        && matches!(i.key_li.as_slice(),[k] if k.name=="val")
    })
    || action.col("val").is_none_or(|c| c.ty != SqlType::Text)
  {
    return Err(invalid());
  }
  for (name, ty) in [
    ("uid", SqlType::U64),
    ("op_id", SqlType::U64),
    ("action_id", SqlType::U64),
    ("device_id", SqlType::U64),
    ("site_id", SqlType::U64),
    ("org_id", SqlType::U64),
    ("project_id", SqlType::U64),
    ("ts", SqlType::U64),
    ("dispatch", SqlType::U8),
    ("val", SqlType::Bytea),
    ("ip", SqlType::Inet),
  ] {
    if log
      .col(name)
      .is_none_or(|c| c.ty != ty || c.not_null == (ty == SqlType::Inet))
    {
      return Err(invalid());
    }
  }
  Ok(())
}

impl Trigger {
  pub fn bind(decl: &mut FnDecl, src: &str) -> Result<Self> {
    let invalid = || Error::Check(format!("invalid audit handler in {}", decl.file));
    let name = decl.name.strip_suffix("_apply").ok_or_else(invalid)?;
    if name.len() + "_trigger".len() > 63
      || decl.param_li.is_empty()
      || decl.strict
      || decl.directive.stream
    {
      return Err(invalid());
    }
    let path = decl.file.as_ref();
    check_ident(name, "audit command", path)?;
    let mut count = false;
    let mut uid = Field::Zero;
    let mut op = Field::Zero;
    let mut device = Field::Zero;
    let mut actor = Field::Zero;
    let mut site = Field::Zero;
    let mut org = Field::Zero;
    let mut project = Field::Zero;
    for (i, p) in decl.param_li.iter().enumerate() {
      check_ident(&p.name, "audit parameter", path)?;
      if !p.name.starts_with("p_") {
        return Err(invalid());
      }
      let slot = match p.name.as_str() {
        "p_uid" => &mut uid,
        "p_actor" => &mut actor,
        "p_site_id" => &mut site,
        "p_org_id" => &mut org,
        "p_project_id" => &mut project,
        "p_device_id" => &mut device,
        "p_op_id" => &mut op,
        _ => continue,
      };
      if p.ty != SqlType::U64 {
        return Err(invalid());
      }
      *slot = Field::Param(i);
    }
    if matches!(uid, Field::Zero) {
      uid = actor;
    } else if matches!(op, Field::Zero) {
      op = actor;
    }
    if let Some(rule) = src.lines().next().and_then(|s| s.strip_prefix("-- audit ")) {
      if decl.ret != FnRet::Scalar(SqlType::U64) {
        return Err(invalid());
      }
      match rule.trim() {
        "uid=result" => uid = Field::Output,
        "device_id=result" => device = Field::Output,
        "count" => count = true,
        "project_id=result" => project = Field::Output,
        "site_id=result" => site = Field::Output,
        _ => return Err(invalid()),
      }
    }
    let (cte_li, main) = match decl.body.as_ref() {
      Stmt::With { cte_li, main } => (cte_li.as_slice(), main.as_ref()),
      stmt => (&[][..], stmt),
    };
    match &decl.ret {
      // A void result cannot distinguish a missing target from a successful write.
      FnRet::Void
        if matches!(
          main,
          Stmt::Insert {
            source: InsertSource::Values(_),
            on_conflict: None
              | Some(OnConflict {
                action: ConflictAction::Update {
                  where_pred: None,
                  ..
                },
                ..
              }),
            ..
          }
        ) => {}
      FnRet::Scalar(SqlType::U64) if matches!(main, Stmt::Insert { .. }) || count => {}
      FnRet::Table(col_li) if matches!(main, Stmt::Insert { .. }) => {
        for (i, col) in col_li.iter().enumerate() {
          check_ident(&col.name, "output column", path)?;
          if col.ty == SqlType::U64 {
            match col.name.as_str() {
              "org_id" => org = Field::Column(i),
              "project_id" => project = Field::Column(i),
              _ => {}
            }
          }
        }
      }
      FnRet::Scalar(SqlType::Bool) => {
        let last = cte_li.last().ok_or_else(invalid)?;
        if !matches!(
          last.stmt.as_ref(),
          Stmt::Update { .. } | Stmt::Delete { .. } | Stmt::Insert { .. }
        ) || !selects_exists(main, &last.name)
        {
          return Err(invalid());
        }
      }
      _ => return Err(invalid()),
    }
    decl.name = name.to_owned();
    Ok(Self {
      uid,
      op,
      device,
      site,
      org,
      project,
      count,
    })
  }

  // The view has no rows. NEW carries typed arguments and results for this call only.
  pub fn emit_pg(self, out: &mut String, decl: &FnDecl) {
    let cmd = &decl.name;
    let mut view = Vec::new();
    let mut param = Vec::new();
    let mut arg = Vec::new();
    let mut input = Vec::new();
    let mut pos = Vec::new();
    let mut ty = Vec::new();
    for (i, p) in decl.param_li.iter().enumerate() {
      let n = &p.name;
      let t = pg_type_name(p.ty);
      view.push(format!("NULL::{t} AS {n}"));
      param.push(format!("{n} {t}"));
      arg.push(format!("NEW.{n}"));
      input.push(n.as_str());
      pos.push(format!("${}", i + 1));
      ty.push(t);
    }
    let call = format!("public.{cmd}_apply({})", arg.join(", "));
    let mut returning = String::new();
    let (ret, apply) = match &decl.ret {
      FnRet::Void => ("void".to_owned(), format!("PERFORM {call};")),
      FnRet::Scalar(t) => {
        let ty = pg_type_name(*t);
        view.push(format!("NULL::{ty} AS result"));
        returning.push_str(" RETURNING result");
        let skip = if *t == SqlType::Bool {
          "NEW.result IS NOT TRUE"
        } else if self.count {
          "NEW.result IS NULL OR NEW.result = 0::u64"
        } else {
          "NEW.result IS NULL"
        };
        (
          ty.to_owned(),
          format!("NEW.result := {call};\n  IF {skip} THEN RETURN NEW; END IF;"),
        )
      }
      FnRet::Table(col_li) => {
        let mut col = Vec::new();
        let mut target = Vec::new();
        let mut result = Vec::new();
        for (i, c) in col_li.iter().enumerate() {
          let t = pg_type_name(c.ty);
          view.push(format!("NULL::{t} AS out_{i}"));
          col.push(format!("{} {t}", c.name));
          target.push(format!("NEW.out_{i}"));
          result.push(format!("out_{i}"));
        }
        let _ = write!(returning, " RETURNING {}", result.join(", "));
        (
          format!("TABLE({})", col.join(", ")),
          format!(
            "SELECT * INTO {} FROM {call};\n  IF NOT FOUND THEN RETURN NULL; END IF;",
            target.join(", ")
          ),
        )
      }
      FnRet::SetOf(_) => unreachable!("validated command result"),
    };
    let field = |f| match f {
      Field::Zero => "0::u64".to_owned(),
      Field::Output => "NEW.result".to_owned(),
      Field::Column(i) => format!("NEW.out_{i}"),
      Field::Param(i) => arg[i].clone(),
    };
    let _ = writeln!(
      out,
      r#"
REVOKE ALL ON FUNCTION public.{cmd}_apply({}) FROM PUBLIC;
CREATE OR REPLACE VIEW public.{cmd}_audit AS SELECT {} WHERE false;
REVOKE ALL ON public.{cmd}_audit FROM PUBLIC;
CREATE OR REPLACE FUNCTION public.{cmd}_trigger() RETURNS trigger
LANGUAGE plpgsql AS $$
DECLARE
  event_id u64 := nextval('public.audit_log_id_seq')::u64;
  action u64 := COALESCE((SELECT id FROM public.audit_action WHERE val = '{cmd}'), public.audit_log_action_id('{cmd}'));
BEGIN
  {apply}
  INSERT INTO public.audit_log (id, uid, op_id, device_id, org_id, project_id, site_id, action_id, dispatch)
  VALUES (event_id, {}, {}, {}, {}, {}, {}, action, 1::u8);
  RETURN NEW;
END;
$$;
CREATE OR REPLACE TRIGGER {cmd}_trigger INSTEAD OF INSERT ON public.{cmd}_audit
FOR EACH ROW EXECUTE FUNCTION public.{cmd}_trigger();
CREATE OR REPLACE FUNCTION public.{cmd}({}) RETURNS {ret}
LANGUAGE sql AS $$
  INSERT INTO public.{cmd}_audit ({}) VALUES ({}){returning};
$$;"#,
      ty.join(", "),
      view.join(", "),
      field(self.uid),
      field(self.op),
      field(self.device),
      field(self.org),
      field(self.project),
      field(self.site),
      param.join(", "),
      input.join(", "),
      pos.join(", ")
    );
  }

  pub fn emit_lua(self, out: &mut String, cmd: &str, ret: &FnRet, param_li: &[FnParam]) {
    let mut invalid = format!("#args ~= {}", param_li.len());
    for (i, p) in param_li.iter().enumerate() {
      if let Some(width) = p.ty.fixed_size() {
        let _ = write!(invalid, " or #args[{}] ~= {width}", i + 1);
      }
    }
    let field = |f| match f {
      Field::Zero => "ZERO8".to_owned(),
      Field::Output => "result".to_owned(),
      Field::Column(i) => format!("result[1][{}]", i + 1),
      Field::Param(i) => format!("args[{}]", i + 1),
    };
    let skip = match ret {
      FnRet::Void => "",
      FnRet::Table(_) => "  if #result == 0 then return result end\n",
      _ if self.count => "  if not result or result == ZERO8 then return result end\n",
      _ => "  if not result then return result end\n",
    };
    let _ = writeln!(
      out,
      "reg_rw('{cmd}', function(keys, args)
  if {invalid} then error('invalid command arguments') end
  local event = T_audit_log.reserve('{cmd}')
  local result = T_audit_log.{cmd}_apply(keys, args)
  if type(result) == 'table' and result.err then return result end
{skip}  event.uid, event.op_id, event.device_id = {}, {}, {}
  event.org_id, event.project_id, event.site_id = {}, {}, {}
  row_ins(T_audit_log, event)
  return result
end)\n",
      field(self.uid),
      field(self.op),
      field(self.device),
      field(self.org),
      field(self.project),
      field(self.site)
    );
  }
}

pub(crate) const RESERVE: &str = r#"function T_audit_log.reserve(cmd)
  local id = next_pk(T_audit_log.s)
  if row_exists(T_audit_log, id) then error('duplicate audit key') end
  local action = row_intern_pk(T_audit_action, 'u:audit_action_val_uidx', T_audit_action.uk_audit_action_val_uidx, { val = cmd })
  return { id = id, action_id = action, dispatch = '\001', ts = now_be8(), val = '' }
end

"#;

pub(crate) fn protect(out: &mut String, tbl: &TableDecl) -> Result<()> {
  let name = &tbl.name;
  let pk = tbl
    .col_li
    .iter()
    .find(|c| c.primary_key)
    .ok_or_else(|| Error::Check(format!("permanent table {name} requires a primary key")))?;
  let col = &pk.name;
  let _ = writeln!(
    out,
    r#"CREATE OR REPLACE FUNCTION public.{name}_protect() RETURNS trigger
LANGUAGE plpgsql AS $$
BEGIN
  RAISE EXCEPTION 'permanent identity in {name}';
END;
$$;
CREATE OR REPLACE TRIGGER {name}_protect BEFORE DELETE OR TRUNCATE OR UPDATE OF {col} ON public.{name}
FOR EACH STATEMENT EXECUTE FUNCTION public.{name}_protect();
"#
  );
  Ok(())
}
