# 02：`sql2kv` SQL 状态机词法、语法解析与 Schema 绑定

## 目标

编写零正则表达式的纯 Rust 编译期前端，将 `sql/ddl/` 与各类 PostgreSQL 函数定义（`sql/fn/<scope>/<domain>/<op>.sql`）编译为经过强类型校验、带精确索引执行计划的中间表示（IR），统一作为 PG 19 与 KV 双后端的唯一数据源。

## 设计要点

### 1. 零正则 DFA 词法分析器（`sql2kv/src/lex.rs`）

- 单遍字节状态机扫描，追踪 `(line, col)`，遇到非法词法或不支持语法立刻返回精确位置错误。
- 支持字面量与标识符：
  - 关键字大小写不敏感匹配（推荐 PHF 编译期完美散列或字节切片小写比对）。
  - 占位符参数：`$1`, `$2`, ...（记入最大参数序号）。
  - 类型强转后缀：`::u64`, `::u32`, `::u128`, `::u8`, `::bigint`, `::bytea`, `::inet`, `::text`。
  - 标识符（含可选 `public.` 表前缀）与数字/单引号字符串字面量、`''::bytea`、`--` 单行注释。
  - 不支持的输入（如 `bfmt` 模板 `$[...]` 语法）：识别为 DDL 管理 SQL，供控制面模板豁免或跳过 KV SQL 编译。

### 2. 严格 OLTP 子集递归下降语法器（`sql2kv/src/ast.rs`, `parse.rs`）

基于仓库当前全量 SQL（`sql/ddl/` + `sql/fn/site/` + `sql/op/site0/` 数据面语句）定义收敛且无歧义的语法子集：

- DDL 解析：
  - `CREATE SEQUENCE IF NOT EXISTS <name> AS BIGINT;`
  - `CREATE TABLE IF NOT EXISTS <table> ( <col_def>, ... );`（提取列名、原生类型 `u8`/`u32`/`u64`/`u128`/`TEXT`/`BYTEA`/`INET`、是否 `NOT NULL`、`DEFAULT` 表达式、序列绑定 `nextval(...)`、`PRIMARY KEY`）
  - `CREATE [UNIQUE] INDEX IF NOT EXISTS <idx> ON <table> [USING btree|brin] (<col> [ASC|DESC], ...) [INCLUDE (<col>, ...)] [WHERE <pred>];`
- 函数解析（PG Function Single Source of Truth，一函数一文件）：
  - 按 `fn/<domain>/<op>.sql` 拆分为一函数一文件，统一使用 `CREATE [OR REPLACE] FUNCTION <name> (<param> <type>, ...) RETURNS <scalar | void | SETOF <type> | TABLE(...)> LANGUAGE sql [STABLE|IMMUTABLE|VOLATILE] AS $$ <stmt> $$;`。
  - 生成的 Rust 代码通过 `FN_SQL_LI` 直接 `include_str!` 引入每份独立 `.sql` 文件供 PG 部署导入；`sql2kv` 自动提取函数名、强类型入参列表、返回结构与易变性（`STABLE`/`IMMUTABLE` 自动映射 Redis Function `no-writes` 走 `FCALL_RO`）。
- DML / 查询解析（既可嵌套在 `FUNCTION` 体中，也兼容独立 `.sql` 语句）：
  - `WITH cte AS (...), ... <main_stmt>`（支持多段共享 CTE 链，如 `mail/bind.sql` 中的 `h` + `m` + `next_ts`）
  - `INSERT INTO <table> (...) VALUES (...) | SELECT ... [ON CONFLICT (...) DO SELECT | DO UPDATE SET ... [WHERE ...]] [RETURNING ...]`
  - `SELECT ... FROM <table> [JOIN ...] WHERE <cond> [ORDER BY ...] [LIMIT $n]`（含标量子查询 `col = (SELECT ...)`、`COALESCE(MAX(col), 0)`）
  - `UPDATE <table> SET ... [FROM ...] WHERE <cond>`
  - `DELETE FROM <table> [USING ...] WHERE <cond>`

### 3. Schema 绑定与索引强制校验（`sql2kv/src/plan.rs`）

- 把解析出的 SQL 绑定到 DDL 内存目录：校验表名、列名、参数类型与索引存在性。
- 零全表扫描红线：
  - 所有 `SELECT` / `UPDATE` / `DELETE` 的 `WHERE` 前导条件 + `ORDER BY` 顺序，必须精确匹配主键 `id` 或某条已建索引的左前缀，且部分索引 `WHERE` 谓词须被查询谓词蕴含（如 `signed_active_device_idx` 要求 `ts > 0`）。
  - 无法匹配任何索引的查询（或出现 `OR`、跨列全表扫描、未支持聚合/窗口函数），编译器在编译期直接拒绝并输出 `file:line:col` 诊断信息，杜绝线上 Valkey/Kvrocks 慢查询。
- 自动标注语句读写属性：`read_only = true` 仅含纯 `SELECT`（后续标记 Redis Function `no-writes` 走 `FCALL_RO`）。

## 验收标准

- 能无报错完整解析当前仓库 `sql/ddl/**/*.sql` 与 `sql/fn/site/*/*.sql`（38 个站点函数）。
- 构造 10+ 负例测试：缺失表/列、类型不匹配、无索引扫描、缺部分索引谓词（如漏写 `ts > 0`）、`ORDER BY` 方向与索引相反，均在编译期准确报错并携带行列号。
