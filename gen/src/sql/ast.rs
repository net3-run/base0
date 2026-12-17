use crate::{span::Span, trigger::Trigger};

/// Supported PostgreSQL / `anydb_pgext` column and parameter types.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SqlType {
  U8,
  U32,
  U64,
  U128,
  I64,
  I128,
  Bool,
  Text,
  Bytea,
  Inet,
}

impl SqlType {
  /// Parse a normalized lowercase SQL type name.
  pub fn parse_name(name: &str) -> Option<Self> {
    match name {
      "u8" => Some(Self::U8),
      "u32" => Some(Self::U32),
      "u64" => Some(Self::U64),
      "i128" => Some(Self::I128),
      "u128" => Some(Self::U128),
      "text" | "varchar" => Some(Self::Text),
      "bytea" => Some(Self::Bytea),
      "inet" => Some(Self::Inet),
      _ => None,
    }
  }

  pub const fn integer(self) -> bool {
    matches!(
      self,
      Self::U8 | Self::U32 | Self::U64 | Self::U128 | Self::I64 | Self::I128
    )
  }

  pub const fn signed(self) -> bool {
    matches!(self, Self::I64 | Self::I128)
  }

  /// Fixed byte width for non-null fixed-size columns (`None` for variable-length or `INET`).
  #[inline]
  pub const fn fixed_size(self) -> Option<usize> {
    match self {
      Self::U8 | Self::Bool => Some(1),
      Self::U32 => Some(4),
      Self::U64 | Self::I64 => Some(8),
      Self::U128 | Self::I128 => Some(16),
      Self::Text | Self::Bytea | Self::Inet => None,
    }
  }
}

/// Top-level parsed SQL unit.
#[derive(Debug, Clone)]
pub enum Unit {
  Table(TableDecl),
  Sequence(SeqDecl),
  Index(IndexDecl),
  Fn(FnDecl),
  Skip,
}

/// `CREATE SEQUENCE ...` declaration.
#[derive(Debug, Clone)]
pub struct SeqDecl {
  pub name: String,
  pub file: String,
  pub span: Span,
}

/// Column inside `CREATE TABLE`.
#[derive(Debug, Clone)]
pub struct ColDecl {
  pub name: String,
  pub ty: SqlType,
  pub not_null: bool,
  pub primary_key: bool,
  pub default: Option<Expr>,
  pub span: Span,
}

/// `CREATE TABLE ...` declaration.
#[derive(Debug, Clone)]
pub struct TableDecl {
  pub permanent: bool,
  pub name: String,
  pub col_li: Vec<ColDecl>,
  pub file: String,
  pub span: Span,
}

/// Column inside an index key list with explicit sort order.
#[derive(Debug, Clone)]
pub struct IndexCol {
  pub name: String,
  pub asc: bool,
  pub nulls_first: bool,
}

/// `CREATE [UNIQUE] INDEX ...` declaration.
#[derive(Debug, Clone)]
pub struct IndexDecl {
  pub name: String,
  pub table: String,
  pub unique: bool,
  pub key_li: Vec<IndexCol>,
  pub include_li: Vec<String>,
  pub where_pred: Option<Expr>,
  pub file: String,
  pub span: Span,
}

/// PostgreSQL function volatility classification.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Volatility {
  Volatile,
  Stable,
  Immutable,
}

/// Named typed parameter or `RETURNS TABLE` column.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct FnParam {
  pub name: String,
  pub ty: SqlType,
}

/// PostgreSQL function return signature.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum FnRet {
  Void,
  Scalar(SqlType),
  SetOf(SqlType),
  Table(Vec<FnParam>),
}

/// Compiler annotations parsed from leading `-- @...` comments above a function.
#[derive(Debug, Default, Clone, PartialEq, Eq)]
pub struct FnDirective {
  pub bounded: bool,
  pub stream: bool,
  pub max_limit: Option<u32>,
}

/// `CREATE [OR REPLACE] FUNCTION ...` declaration.
#[derive(Debug, Clone)]
pub struct FnDecl {
  pub(crate) trigger: Option<Trigger>,
  pub name: String,
  pub param_li: Vec<FnParam>,
  pub ret: FnRet,
  pub volatility: Volatility,
  pub strict: bool,
  pub directive: FnDirective,
  pub body: Box<Stmt>,
  pub file: String,
  pub span: Span,
}

/// Binary comparison or arithmetic operator.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum BinOp {
  Eq,
  Ne,
  Lt,
  Le,
  Gt,
  Ge,
  Add,
  Sub,
  Concat,
  And,
  Or,
}

/// SQL expression AST node parameterized by subquery statement type `S`.
#[derive(Debug, Clone)]
pub enum Expr<S = Stmt> {
  Param(u32),
  Col {
    qualifier: Option<String>,
    name: String,
  },
  Int(u128),
  Str(String),
  Bool(bool),
  Null,
  Neg(Box<Expr<S>>),
  Not(Box<Expr<S>>),
  Cast {
    expr: Box<Expr<S>>,
    ty: SqlType,
  },
  Call {
    name: String,
    arg_li: Vec<Expr<S>>,
  },
  CountDistinct(Box<Expr<S>>),
  Binary {
    op: BinOp,
    lhs: Box<Expr<S>>,
    rhs: Box<Expr<S>>,
  },
  IsNull {
    expr: Box<Expr<S>>,
    negated: bool,
  },
  In {
    expr: Box<Expr<S>>,
    list: Vec<Expr<S>>,
    negated: bool,
  },
  Tuple(Vec<Expr<S>>),
  Subquery(Box<S>),
  Exists(Box<S>),
  NowEpoch,
}

impl<S> Expr<S> {
  /// Return `true` when the expression is an integer literal `0` (possibly wrapped in casts).
  #[inline]
  pub fn is_zero(&self) -> bool {
    match self {
      Self::Int(0) => true,
      Self::Neg(inner) | Self::Cast { expr: inner, .. } => inner.is_zero(),
      _ => false,
    }
  }

  /// Return `true` when the expression is an integer literal `1` (possibly wrapped in casts).
  #[inline]
  pub fn is_one(&self) -> bool {
    match self {
      Self::Int(1) => true,
      Self::Cast { expr, .. } => expr.is_one(),
      _ => false,
    }
  }
}

/// `SELECT` item expression with optional alias.
#[derive(Debug, Clone)]
pub struct SelectItem<S = Stmt> {
  pub expr: Expr<S>,
  pub alias: Option<String>,
}

/// `ORDER BY` term.
#[derive(Debug, Clone)]
pub struct OrderItem<S = Stmt> {
  pub expr: Expr<S>,
  pub asc: bool,
  pub nulls_first: bool,
}

/// Table reference in `FROM` / `JOIN` / `USING`.
#[derive(Debug, Clone)]
pub struct TableRef {
  pub name: String,
  pub alias: Option<String>,
  pub join_on: Option<Expr>,
}

/// `ON CONFLICT` clause action.
#[derive(Debug, Clone)]
pub enum ConflictAction<S = Stmt> {
  Nothing,
  Select,
  Update {
    set_li: Vec<Assign<S>>,
    where_pred: Option<Expr<S>>,
  },
}

/// `ON CONFLICT (...)` clause.
#[derive(Debug, Clone)]
pub struct OnConflict {
  pub target_col_li: Vec<String>,
  pub action: ConflictAction,
}

/// Column assignment `col = expr`.
#[derive(Debug, Clone)]
pub struct Assign<S = Stmt> {
  pub col: String,
  pub val: Expr<S>,
}

/// Common Table Expression (`cte_name AS (stmt)`).
#[derive(Debug, Clone)]
pub struct Cte {
  pub name: String,
  pub stmt: Box<Stmt>,
}

/// `INSERT` row source (`VALUES (...)` or `SELECT ...`).
#[derive(Debug, Clone)]
pub enum InsertSource {
  Values(Vec<Expr>),
  Select(Box<SelectStmt>),
}

/// `SELECT` statement AST.
#[derive(Debug, Clone)]
pub struct SelectStmt {
  pub distinct: bool,
  pub proj_li: Vec<SelectItem>,
  pub from_li: Vec<TableRef>,
  pub where_pred: Option<Expr>,
  pub group_by_li: Vec<Expr>,
  pub order_li: Vec<OrderItem>,
  pub limit: Option<Expr>,
  pub offset: Option<Expr>,
  pub span: Span,
}

/// Supported OLTP SQL statement AST.
#[derive(Debug, Clone)]
pub enum Stmt {
  With {
    cte_li: Vec<Cte>,
    main: Box<Stmt>,
  },
  Select(SelectStmt),
  Insert {
    table: String,
    col_li: Vec<String>,
    source: InsertSource,
    on_conflict: Option<OnConflict>,
    returning_li: Vec<SelectItem>,
    span: Span,
  },
  Update {
    table: String,
    alias: Option<String>,
    set_li: Vec<Assign>,
    from_li: Vec<TableRef>,
    where_pred: Option<Expr>,
    returning_li: Vec<SelectItem>,
    span: Span,
  },
  Delete {
    table: String,
    alias: Option<String>,
    using_li: Vec<TableRef>,
    where_pred: Option<Expr>,
    returning_li: Vec<SelectItem>,
    span: Span,
  },
}
