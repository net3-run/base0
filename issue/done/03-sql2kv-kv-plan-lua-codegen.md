# 03：`sql2kv` 物理存储布局、Lua Function 生成与 Rust 对接

## 目标

把校验通过的 `sql2kv` 执行计划离线编译为两份产物：
1. 自包含的版本化 Redis Function Lua 脚本（`*.lua`），通过极少次数原子操纵 KV 数据结构与二级索引；
2. 零样板、强类型的 Rust KV 后端胶水文件（`kv_gen.rs`，首行 `// DON'T EDIT , GEN BY sql2kv`），并接入 Git `pre-commit`。

## Valkey 9 / 极大集合 Kvrocks 物理存储设计

基于「`SELECT <site_id>` + 极简键结构 + 极大集合无分片上限」前提，每站数据库内部采用统一 KeySpace：

- `s:<table>`（String）：`INCR` 自增主键序列（等价 `nextval('<table>_id_seq')`）。
- `t:<table>`（Hash）：`field = id (8B big-endian)`，按固定 `u128 -> u64 -> u32 -> u8 -> INET/TEXT/BYTEA` 二进制行布局存储，零 JSON 序列化开销。
- `u:<idx>`（Hash）：所有单列/多列 `UNIQUE` 索引映射，`field = encoded_key_bytes -> val = id (8B) [|| include_cols...]`，实现单次 `HGET`/`HSET` 点查或 `ON CONFLICT DO SELECT`。
- `i:<idx>`（ZSet）：所有非唯一索引与部分索引（如 `signed_active_device_idx`、`user_log_uid_ts_idx`、`admin_role_uid_idx`），全部成员 `score = 0`。

### `score = 0` ZSet 字典序复合索引编码（避免 53 位精度丢失）

- Valkey/Kvrocks 中当所有成员 `score = 0` 时，按 member 二进制字典序严格排序，`ZRANGE ... BYLEX` / `ZREVRANGE ... BYLEX` 为 O(log N + K)。
- 定长整数按大端字节序写入：
  - `ASC` 列：原样大端字节；
  - `DESC` 列：大端字节按位取反（`!bytes`），保证正序 `ZRANGE` 即可从大到小扫描或直接按字典序范围分页；
  - 变长 `TEXT` / `BYTEA` 列：前缀字节 + 转义终结符 `\x00\x00`；
  - 唯一追平后缀：非唯一索引末尾固定附带主键值 `id`（若 `id DESC` 同样按位取反），最后附加覆盖索引的 `INCLUDE` 列，实现与 PG 19 `Index-Only Scan` 完全一致的效果。
- 部分索引（如 `WHERE ts > 0`、`WHERE op_id > 0`、`WHERE ip IS NOT NULL`）在 Lua 写路径通过静态生成 `if ... then ZADD ... else ZREM ... end` 精确维护，无冗余脏索引条目。

## 编译器后端代码生成

### 1. Lua Redis Function 生成（`sql2kv/src/codegen/lua.rs`）

- 每个数据面 crate（`site_db_kv`、`base0_kv`、`site_router_kv`）生成一个独立库，头声明 `#!lua name=<crate>_v<ver>`。
- 每条 `.sql` 编译为一个已注册函数 `redis.register_function{ function_name = ..., callback = ..., flags = { ... } }`：
  - `read_only` 语句自动打标 `'no-writes'`，Rust 侧调用 `FCALL_RO`（兼容只读从节点）；
  - 写入操作在单个 Function 内原子完成：递增序列 `s:<table>` → 查重/处理 `ON CONFLICT` → 写 `t:<table>` → 删除旧索引项 → 写入新 `u:<idx>` / `i:<idx>`；
  - 时间戳 `FLOOR(EXTRACT(EPOCH FROM now()))` 直接调用 `redis.call('TIME')[1]`；
  - 多条件游标分页 `(l.ts, l.id) < ($2, $3)` 编译为 `ZRANGEBYLEX` 带最大编码开区间与 `LIMIT 0 count`，并通过 `t:<table>` 批量 `HMGET` 补齐未含在索引中的行字段及外键字典 JOIN（如 `action.val` / `mail` + `host`）。

### 2. Rust `kv_gen.rs` 生成（`sql2kv/src/codegen/rust.rs`）

- 顶部固定写入 `// DON'T EDIT , GEN BY sql2kv`。
- 自动推导数据结构：从 `CREATE TABLE` 生成 `<Table>Row` 结构体，从 `FUNCTION ... RETURNS TABLE(...)` 生成返回结构体 `<Fn>Row` 与对应二进制行编解码器。
- 双后端调用胶水：生成 PG 函数调用常量（`SELECT * FROM <fn>($1, ...)`）、编译期 KV 库名/版本号常量 `LIB_NAME` / `LIB_LUA` 以及各函数的 KV 调用参数编码与返回解码封装，使 Rust 实现仅是一层轻薄的 PG 函数 / KV `FCALL` 分发。

### 3. 提交前自动化接入（`.husky/pre-commit`）

- 当 `*/sql/*` 或 `sql2kv/*` 有暂存改动时，钩子自动执行 `cargo run -p sql2kv` 重生成所有 `*.lua` 与 `*/src/kv_gen.rs` 并 `git add` 暂存。

## 验收标准

- 编译 `site_db/sql/` 与 `site_router/sql/` 输出合法 Lua 7+ Function 脚本并通过本地 `valkey-cli FUNCTION LOAD` 语法校验。
- 行编解码往返无损：`u8`/`u32`/`u64`（含 `u64::MAX` 与 `0`）/ `u128`（无符号 128 位边界）/ `Option<IpAddr>`（IPv4/IPv6/NULL）/ `TEXT` / `BYTEA`。
- `ZSet` 复合索引（含 `DESC` 与 `(ts, id)` 多列游标）排序结果与 PostgreSQL 19 逐行完全一致。
