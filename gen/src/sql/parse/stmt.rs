use crate::{
  Result,
  sql::{
    ast::{
      Assign, ConflictAction, Cte, InsertSource, OnConflict, OrderItem, SelectItem, SelectStmt,
      Stmt, TableRef,
    },
    lex::{Kw, TokKind},
    parse::{Cursor, expr},
  },
};

pub(crate) fn parse_stmt(cur: &mut Cursor<'_>) -> Result<Stmt> {
  if cur.eat_kw(Kw::With) {
    let mut cte_li = Vec::new();
    loop {
      let name = cur.ident("expected CTE name")?;
      cur.expect_kw(Kw::As, "expected AS after CTE name")?;
      cur.expect(TokKind::LParen, "expected '(' before CTE body")?;
      let stmt = parse_stmt(cur)?;
      cur.expect(TokKind::RParen, "expected ')' after CTE body")?;
      cte_li.push(Cte {
        name,
        stmt: Box::new(stmt),
      });
      if !cur.eat(TokKind::Comma) {
        break;
      }
    }
    let main = parse_core_stmt(cur)?;
    return Ok(Stmt::With {
      cte_li,
      main: Box::new(main),
    });
  }
  parse_core_stmt(cur)
}

fn parse_core_stmt(cur: &mut Cursor<'_>) -> Result<Stmt> {
  if cur.at_kw(Kw::Select) {
    return Ok(Stmt::Select(parse_select(cur)?));
  }
  if cur.at_kw(Kw::Insert) {
    return parse_insert(cur);
  }
  if cur.at_kw(Kw::Update) {
    return parse_update(cur);
  }
  if cur.at_kw(Kw::Delete) {
    return parse_delete(cur);
  }
  Err(cur.err("expected SELECT, INSERT, UPDATE, or DELETE"))
}

pub(crate) fn parse_nulls_order(cur: &mut Cursor<'_>, asc: bool) -> Result<bool> {
  if cur.eat_kw(Kw::Nulls) {
    if cur.eat_kw(Kw::First) {
      return Ok(true);
    }
    cur.expect_kw(Kw::Last, "expected FIRST or LAST after NULLS")?;
    return Ok(false);
  }
  Ok(!asc)
}

pub(crate) fn parse_select(cur: &mut Cursor<'_>) -> Result<SelectStmt> {
  let span = cur.span();
  cur.expect_kw(Kw::Select, "expected SELECT")?;
  let distinct = cur.eat_kw(Kw::Distinct);
  let proj_li = parse_proj_li(cur)?;

  let mut from_li = Vec::new();
  if cur.eat_kw(Kw::From) {
    from_li = parse_table_ref_li(cur)?;
  }

  let where_pred = if cur.eat_kw(Kw::Where) {
    Some(expr::parse_expr(cur)?)
  } else {
    None
  };

  let mut group_by_li = Vec::new();
  if cur.eat_kw(Kw::Group) {
    cur.expect_kw(Kw::By, "expected BY after GROUP")?;
    group_by_li = cur.comma_li(expr::parse_expr)?;
  }

  let mut order_li = Vec::new();
  if cur.eat_kw(Kw::Order) {
    cur.expect_kw(Kw::By, "expected BY after ORDER")?;
    loop {
      let ex = expr::parse_expr(cur)?;
      let asc = if cur.eat_kw(Kw::Desc) {
        false
      } else {
        let _ = cur.eat_kw(Kw::Asc);
        true
      };
      let nulls_first = parse_nulls_order(cur, asc)?;
      order_li.push(OrderItem {
        expr: ex,
        asc,
        nulls_first,
      });
      if !cur.eat(TokKind::Comma) {
        break;
      }
    }
  }

  let mut limit = None;
  let mut offset = None;
  loop {
    if limit.is_none() && cur.eat_kw(Kw::Limit) {
      limit = Some(expr::parse_expr(cur)?);
    } else if offset.is_none() && cur.eat_kw(Kw::Offset) {
      offset = Some(expr::parse_expr(cur)?);
    } else {
      break;
    }
  }

  Ok(SelectStmt {
    distinct,
    proj_li,
    from_li,
    where_pred,
    group_by_li,
    order_li,
    limit,
    offset,
    span,
  })
}

fn parse_insert(cur: &mut Cursor<'_>) -> Result<Stmt> {
  let span = cur.span();
  cur.expect_kw(Kw::Insert, "expected INSERT")?;
  cur.expect_kw(Kw::Into, "expected INTO after INSERT")?;
  let table = cur.table_name("expected target table name")?;

  let mut col_li = Vec::new();
  if cur.eat(TokKind::LParen) {
    col_li = cur.ident_li("expected column name", "expected ')' after column list")?;
  }

  let source = if cur.eat_kw(Kw::Values) {
    cur.expect(TokKind::LParen, "expected '(' after VALUES")?;
    let val_li = cur.comma_li(expr::parse_expr)?;
    cur.expect(TokKind::RParen, "expected ')' after VALUES tuple")?;
    InsertSource::Values(val_li)
  } else if cur.at_kw(Kw::Select) {
    InsertSource::Select(Box::new(parse_select(cur)?))
  } else {
    return Err(cur.err("expected VALUES or SELECT in INSERT"));
  };

  let on_conflict = if cur.eat_kw(Kw::On) {
    cur.expect_kw(Kw::Conflict, "expected CONFLICT after ON")?;
    cur.expect(TokKind::LParen, "expected '(' for ON CONFLICT columns")?;
    let target_col_li = cur.ident_li(
      "expected conflict column",
      "expected ')' after conflict columns",
    )?;
    cur.expect_kw(Kw::Do, "expected DO after ON CONFLICT (...)")?;

    let action = if cur.eat_kw(Kw::Nothing) {
      ConflictAction::Nothing
    } else if cur.eat_kw(Kw::Select) {
      ConflictAction::Select
    } else if cur.eat_kw(Kw::Update) {
      cur.expect_kw(Kw::Set, "expected SET after DO UPDATE")?;
      let set_li = parse_assign_li(cur)?;
      let where_pred = if cur.eat_kw(Kw::Where) {
        Some(expr::parse_expr(cur)?)
      } else {
        None
      };
      ConflictAction::Update { set_li, where_pred }
    } else {
      return Err(cur.err("expected NOTHING, SELECT, or UPDATE after DO"));
    };

    Some(OnConflict {
      target_col_li,
      action,
    })
  } else {
    None
  };

  let returning_li = parse_returning(cur)?;

  Ok(Stmt::Insert {
    table,
    col_li,
    source,
    on_conflict,
    returning_li,
    span,
  })
}

fn parse_update(cur: &mut Cursor<'_>) -> Result<Stmt> {
  let span = cur.span();
  cur.expect_kw(Kw::Update, "expected UPDATE")?;
  let table = cur.table_name("expected table name in UPDATE")?;
  let alias = parse_opt_alias(cur)?;
  cur.expect_kw(Kw::Set, "expected SET in UPDATE")?;
  let set_li = parse_assign_li(cur)?;

  let from_li = if cur.eat_kw(Kw::From) {
    parse_table_ref_li(cur)?
  } else {
    Vec::new()
  };

  let where_pred = if cur.eat_kw(Kw::Where) {
    Some(expr::parse_expr(cur)?)
  } else {
    None
  };

  let returning_li = parse_returning(cur)?;

  Ok(Stmt::Update {
    table,
    alias,
    set_li,
    from_li,
    where_pred,
    returning_li,
    span,
  })
}

fn parse_delete(cur: &mut Cursor<'_>) -> Result<Stmt> {
  let span = cur.span();
  cur.expect_kw(Kw::Delete, "expected DELETE")?;
  cur.expect_kw(Kw::From, "expected FROM after DELETE")?;
  let table = cur.table_name("expected table name in DELETE")?;
  let alias = parse_opt_alias(cur)?;

  let using_li = if cur.eat_kw(Kw::Using) {
    parse_table_ref_li(cur)?
  } else {
    Vec::new()
  };

  let where_pred = if cur.eat_kw(Kw::Where) {
    Some(expr::parse_expr(cur)?)
  } else {
    None
  };

  let returning_li = parse_returning(cur)?;

  Ok(Stmt::Delete {
    table,
    alias,
    using_li,
    where_pred,
    returning_li,
    span,
  })
}

fn parse_proj_li(cur: &mut Cursor<'_>) -> Result<Vec<SelectItem>> {
  cur.comma_li(|c| {
    let expr = expr::parse_expr(c)?;
    let alias = parse_opt_alias(c)?;
    Ok(SelectItem { expr, alias })
  })
}

fn parse_returning(cur: &mut Cursor<'_>) -> Result<Vec<SelectItem>> {
  if cur.eat_kw(Kw::Returning) {
    parse_proj_li(cur)
  } else {
    Ok(Vec::new())
  }
}

fn parse_assign_li(cur: &mut Cursor<'_>) -> Result<Vec<Assign>> {
  let mut li = Vec::new();
  loop {
    let col = cur.ident("expected column name in SET")?;
    cur.expect(TokKind::Eq, "expected '=' in SET assignment")?;
    let val = expr::parse_expr(cur)?;
    li.push(Assign { col, val });
    if !cur.eat(TokKind::Comma) {
      break;
    }
  }
  Ok(li)
}

fn parse_table_ref_li(cur: &mut Cursor<'_>) -> Result<Vec<TableRef>> {
  let mut li = Vec::new();
  loop {
    let name = cur.table_name("expected table or CTE name")?;
    let alias = parse_opt_alias(cur)?;
    li.push(TableRef {
      name,
      alias,
      join_on: None,
    });
    if cur.eat(TokKind::Comma) {
      continue;
    }
    while cur.eat_kw(Kw::Join) {
      let jname = cur.table_name("expected joined table name")?;
      let jalias = parse_opt_alias(cur)?;
      cur.expect_kw(Kw::On, "expected ON after JOIN table")?;
      let on = expr::parse_expr(cur)?;
      li.push(TableRef {
        name: jname,
        alias: jalias,
        join_on: Some(on),
      });
    }
    break;
  }
  Ok(li)
}

fn parse_opt_alias(cur: &mut Cursor<'_>) -> Result<Option<String>> {
  if cur.eat_kw(Kw::As) {
    return Ok(Some(cur.ident("expected table alias after AS")?));
  }
  if matches!(cur.peek().map(|t| &t.kind), Some(TokKind::Ident(_))) {
    return Ok(Some(cur.ident("expected table alias")?));
  }
  Ok(None)
}
