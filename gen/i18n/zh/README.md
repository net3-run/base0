# base0_gen

站点模块可在 `mod.nt` 配置 `rust.generate` 独立生成接口库。详见[模块配置与编译](../../../i18n/zh/module.md)。

统一的 PostgreSQL / Valkey SQL 与 KV 代码生成器：一次词法与 AST 解析 `sql/`，同步产出 PG SQL 常量及物化计数脚本（[sql/src/lib.rs](https://atomgit.com/net3/base0/blob/main/sql/src/lib.rs)、`sql/gen/*_cnt*.sql`）、架构快照与双端迁移脚本（`sql/lock/{site,site0}.lock.nt`、`sql/up/`）、数据面原始 trait 与双端实现 [site_db/src/raw_gen.rs](https://atomgit.com/net3/base0/blob/main/site_db/src/raw_gen.rs)、控制面原语 [trait/src/site0_raw_gen.rs](https://atomgit.com/net3/base0/blob/main/trait/src/site0_raw_gen.rs) 与 [pg/src/raw_gen.rs](https://atomgit.com/net3/base0/blob/main/pg/src/raw_gen.rs)，以及 AOT 编译的 Valkey / Kvrocks 独立 Lua Function 运行库、迁移库与 `hivk` Rust 绑定（[site_db/src/kv_gen.lua](https://atomgit.com/net3/base0/blob/main/site_db/src/kv_gen.lua)、[site_db/src/kv_mig.lua](https://atomgit.com/net3/base0/blob/main/site_db/src/kv_mig.lua)、[kv/src/kv_gen.lua](https://atomgit.com/net3/base0/blob/main/kv/src/kv_gen.lua)、[kv/src/kv_mig.lua](https://atomgit.com/net3/base0/blob/main/kv/src/kv_mig.lua) 与 [kv/src/kv_gen.rs](https://atomgit.com/net3/base0/blob/main/kv/src/kv_gen.rs)）。

## 带条件的写入

编译器支持用首个查询检查权限或目标是否存在，后续每次插入都从上一步取值，最后以 `SELECT EXISTS(SELECT 1 FROM written)` 判断末次插入是否返回行。前置检查失败或最后一次插入因冲突跳过时返回 `false`。若存在独立写入，编译器拒绝提前退出。临时查询名称须唯一，且不能与实体表重名。

[项目授权](../../../mod/org/trigger/org_project/set_role.sql)使用这一模式。[模块触发器](../../../i18n/zh/module.md#用审计事件驱动写入)只接受受支持的 SQL 处理函数，由生成器输出 PostgreSQL 触发器和私有 Lua 调用。任意过程语言脚本不在编译范围内。

完整唯一键只检查存在性时，生成的 Lua 使用 `HEXISTS`。需要读取主键时才使用 `HGET`。插入遇到冲突直接跳过时，也只检查索引是否存在。

分页投影中的关联子查询可按页预取。例如[账期清单](../../../mod/bill/fn/bill/inventory.sql)通过票号读取库名。外层已读取主表行，内层按外层列直接查询主键时，生成器合并同页的键并调用 `HMGET`。空键跳过，未命中的行沿用原查询的空值处理。

`FLOOR(EXTRACT(EPOCH FROM clock_timestamp()))` 读取数据库当前的整秒时间。PostgreSQL 可在获取事务锁后检查账期，Valkey 在函数内读取 `TIME`。应用只依赖秒级精度。

## 生成审计入口

模块把查询和维护函数放在 `fn/<领域>/`，把业务写入放在 `trigger/<领域>/<操作>.sql`。每个写入文件只定义一个以 `_apply` 结尾的 SQL 函数。[生成器](../../src/trigger.rs)校验签名、依赖和日志字段，从处理函数推导公开命令。客户端无需先记日志再调用业务函数。Lua 处理函数返回错误时直接传回错误，跳过成功日志。

[生成测试](../../tests/main/plan.rs)遍历两个站点范围的写命令，检查生成的 PostgreSQL 触发器和 Lua 内部调用。新增业务写入时，补充成功与拒绝路径的双端测试。[写入检查](../../src/module.rs)覆盖业务站、控制站及其加载的外部模块。普通函数写表时，只有日志维护、初始化和迁移可以按模块、函数名和目标表豁免。未加载审计表的独立编译仍可用于通用 SQL 模块。

## 使用与接口

完整演示见 [examples/basic.rs](https://atomgit.com/net3/base0/blob/main/gen/examples/basic.rs)。

```rust
use std::path::Path;

use base0_gen::{Module, ModuleScope, Opt, Result};

fn main() -> Result<()> {
  let root = Path::new(env!("CARGO_MANIFEST_DIR"));
  let site = Module::scan(&root.join("../mod"))?;

  // 从独立 DDL 与单函数 .sql 文件目录编译生成 Lua 函数库与 hivk Rust 绑定
  let out = site.compile_scope(ModuleScope::Site, &Opt::new("site_db", 1))?;

  println!(
    "compiled {} tables and {} functions -> lua {} bytes, rust {} bytes",
    out.table_cnt,
    out.fn_cnt,
    out.lua.len(),
    out.rust.len()
  );
  // 打印生成的 Lua Function 库与 Rust 绑定头部片段
  println!(
    "--- lua head ---\n{}",
    out.lua.lines().take(20).collect::<Vec<_>>().join("\n")
  );
  println!(
    "--- rust head ---\n{}",
    out.rust.lines().take(20).collect::<Vec<_>>().join("\n")
  );
  Ok(())
}
```

### 命令行工具

默认无参运行直接完成双端代码生成，完整演进与升级方案见 [表结构演进与平滑升级设计](https://atomgit.com/net3/base0/blob/main/i18n/zh/upgrade.md)：

```bash
# 默认：读取 base0_gen.nt（若存在）或默认上限，按需更新产物（未变更不写盘）
cargo run -q -p base0_gen

# 覆盖查询上限与无界多行检查策略
cargo run -q -p base0_gen -- --max-limit 1000 --unbounded error

# 比对当前 schema 与 sql/lock/*.lock.nt 快照差异
cargo run -q -p base0_gen -- diff [--rename table.old=new]

# 生成 PG (.sql) 与 Valkey (.kv.nt) 迁移文件并更新 lockfile
cargo run -q -p base0_gen -- mig <name> [--scope site|site0|all] [--rename table.old=new] [--force]

# 仅生成 PG SQL 常量
cargo run -q -p base0_gen -- pg [--root .]

# 为单个插件模块生成零驱动 Rust 原始 trait
cargo run -q -p base0_gen -- plugin mod/fx --dep mod/audit --out target/tmp/fx_raw.rs

# 独立编译指定模块或 DDL 与函数目录（同时指定 --lua 与 --rs 时，--rs 自动通过 include_str! 引用 --lua）
cargo run -q -p base0_gen -- kv \
  --module mod/audit --module mod/fx \
  --scope site \
  --lib site_db \
  --ver 1 \
  --lua target/tmp/site_db.lua \
  --rs target/tmp/kv_gen.rs
```

配置文件 `base0_gen.nt` 示例（置于工作区根目录，全部字段可选）：

```nestedtext
query:
  max_limit: 1000
  unbounded: error
modules:
  - mod/*
out:
  sql: sql
  site_db: site_db
  base0_trait: trait
  base0_pg: pg
  base0_kv: kv
```

- `query.max_limit`：默认允许的最大 `LIMIT` 值（默认 `1000`），静态常量与动态参数在编译期及双端运行时校验，函数体上方可用 `-- @max_limit N` 覆盖单条查询；`OFFSET` 通过 `ZRANK` / `ZREVRANK` 加排名 `ZRANGE` 实现 O(log N + M) 跳转，不设上限，仅校验非负整数范围。
- `query.unbounded`：无 `LIMIT` 的多行查询检查策略（`error` / `warn` / `allow`，默认 `error`）；确定有限的小列表可标注 `-- @bounded`，有序分页游标遍历应标注 `-- @stream`。
- `modules`：模块目录或通配路径列表（默认 `mod/*`），支持引用工作区外的插件目录。
- `out`：自定义各生成产物 crate 相对路径。

### 编程接口

- `gen_all(root) -> Result<GenReport>`：单次扫描并解析 [站点和控制站模块](../../../i18n/zh/module.md)，校验依赖拓扑、严格模块前缀、写表白名单、`<domain>/<op>.sql` 与函数名一致及快照 `layout_hash` 无未迁移漂移，生成 `sql/src/lib.rs`、`sql/gen/*`、`sql/lock/{site,site0}.lock.nt`、`site_db/src/raw_gen.rs`、`site_db/src/kv_{gen,mig}.lua`、`trait/src/site0_raw_gen.rs`、`pg/src/raw_gen.rs` 与 `kv/src/kv_{gen,mig}.lua`、`kv/src/kv_gen.rs`。
- `diff_workspace(root, rename_li) -> Result<Vec<SchemaDiff>>`：比对当前 `mod/*` 编译结果与 `sql/lock/{site,site0}.lock.nt` 快照差异。
- `mig_workspace(root, name, scope, renames, force) -> Result<Vec<MigFileReport>>`：原子生成 PG `.sql`（经 `PgMigCtx` 处理跨作用域表上下文与视图移交）、Valkey `.kv.nt` 迁移计划并刷新 `sql/lock/*.lock.nt`。
- `gen_pg(root) -> Result<bool>`：仅生成 `sql/src/lib.rs` 与 `sql/gen/*`。
- `Module::compile_plugin_trait(target_dir, dep_li, opt) -> Result<String>`：为单个插件模块生成依赖 `base0_trait::RawErr` 的独立零驱动 `*Raw` trait 文件。
- `Opt::new(lib, ver).with_lua_include(path)`：令生成的 Rust 绑定通过 `include_str!(path)` 引用外部 `.lua` 文件；未设置时内联为原始字符串字面量。
- `compile_kv_dir(ddl_dir_li, fn_dir_li, &Opt::new(lib, ver)) -> Result<Out>`：扫描目录并编译产出 Lua 与 `hivk::{Func, FuncLib}` 绑定。
- `compile_kv_str(ddl_src, fn_src, &Opt::new(lib, ver)) -> Result<Out>`：从内存 SQL 字符串编译。

### 编译与校验规则

- 纯字节状态机词法与递归下降解析器精确追踪 `(file, line, col)`，不依赖正则表达式。
- 严格校验每条查询是否命中主键、唯一索引或组合/部分索引前导列（含部分索引 `WHERE` 谓词蕴含检查）；无索引全表扫描、不匹配的部分索引谓词与修改主键列的更新在编译期直接报错拒绝。
- 纯 RESP3 协议执行与返回：每个生成的函数入口调用 `redis.setresp(3)`；区分函数 `STRICT` 与非 `STRICT` 参数空值语义，布尔与 CTE 布尔列统一编码并在投影时还原为原生 `true` / `false`，谓词与 `IN` / `NOT IN` 严格遵循 SQL 三值逻辑，空返回对应 `nil`，多列与单列表行内 `NULL` 映射为 `cjson.null`，`count(inet)` 忽略空串占位，变长遍历与 `HMGET` 严格按请求区间迭代以保留中间空槽 `nil`。
- 紧凑二进制序列化与索引：行头按定长非空列顺序大端打包（定宽整数按字拆分，`inv4`/`inv8` 采用字节级取反，64/128 位运算走展开定长快路径并检查溢出），`BIGINT` 与 `i128` 通过 `signed_ord` / `sord*_at` 翻转符号位维持字节序；变长列采用 1 字节 / 5 字节长度前缀编码；可空定长列携带存在标记字节，标记缺失、长度前缀不完整或数据短于声明长度时报告错误；`UNIQUE` 索引遵循 `NULLS DISTINCT` 并按需内联非空定长覆盖列；有序 `ZSet` 索引支持 `ASC`/`DESC` 与 `NULLS FIRST`/`NULLS LAST`。
- 只读函数生成 `Func::ro(...)`（`FCALL_RO` 与 `'no-writes'` 标记），写入函数生成 `Func::rw(...)`。

### 索引与范围查询

- 主表 `t:<表名>` 用主键定位二进制行；唯一索引 `u:<索引名>` 映射编码列值到主键并按需附加内联覆盖列以消除点查回表。
- 有序索引 `i:<索引名>` 用同分值的有序集合保存复合键，结合编译期常量折叠、等价传播与 `PartitionUnion` 互斥部分索引改写合并冗余全量索引。对组合索引区间同时合并双边上下界并下推合法 `LIMIT` 与 `OFFSET`；`OFFSET > 0` 时在 `pk_scan` 与 `zscan` 内使用 `ZRANK` / `ZREVRANK` 加排名 `ZRANGE` 与 `ztrim` 二分裁剪实现 O(log N + M) 跳页。
- 单表 `OR` 条件拆分为多索引分支 `Union` 并保留主键去重；`IN` 条件按主键、唯一键或索引前缀批量查找；多候选索引含剩余过滤时可生成 `AdaptiveScan` 在运行时按扫描成本选择路径；带 `LIMIT` 的非下推循环及多分支探测统一通过 `stop_var` 与编号局部计数器提前退出。
- 部分索引仅蕴含自身条件，未消费的过滤与作用域外字段保留作行过滤并在写路径按静态三值分析跳过恒假/恒真索引维护。
- 查询所需列可从索引成员头尾截取时走全覆盖路径，全覆盖多行更新与删除直接复用成员字节切片并合批写入；可按固定偏移直接切片的非覆盖扫描使用 `hmget_raw` 压缩空洞并免行表解码，单变长列直连采用 `hmget_raw_map`，多对一联接缓存非空覆盖外键并按无空洞去重切片分批 `HMGET`；单行主键、唯一键及单列 CTE 表查询统一构造标准返回形态。
- 规划器按等值列裁剪后决定正扫、反扫或额外排序（`ORDER BY` 含布尔表达式时先行编码再比较）。带 `DISTINCT` 查询先以无碰撞嵌套表去重再排序分页；有界 `ORDER BY` 采用前导键快速拒入与延迟回表的最大堆保留前 K 行。无过滤全表 `count(*)` 直读 `HLEN`，精准区间计数使用 `ZLEXCOUNT`，`SUM` 无损累加定宽整数并在空集或越界 `OFFSET` 时返回空。
- 编译器依据全库读写访问静态裁剪表元信息与运行时辅助函数；索引维护与批量删除利用滑动窗口公用子表达式复用共享编码键与拼接后缀，并在守卫内省略重复判空、对双参 `COALESCE` 与非空标量 CTE 消除冗余包装；修改表结构、内联覆盖列或部分索引合并条件后须重建 Valkey 数据并同步加载新脚本。
- 写入前先完成非空、溢出、约束与批内唯一键冲突校验（含部分唯一索引键移出释放），再按批更新索引与主表；Valkey 脚本无跨写 CTE 回滚，新增写路径需验证失败后的一致性。

### 开发验证

在仓库根目录运行 `./sh/clippy.sh`、`cargo run -q -p base0_gen` 和 `./test.sh`。用隔离的测试库运行 `./test.pg.sh`、`./test.vk.sh`、`./test.diff.sh` 与平滑升级测试 `./test.up.sh`。

宽整数和复合索引差分测试需要已安装 `anydb_pgext` 的 PostgreSQL 19 测试库，以及本机空白、可销毁的 Valkey 实例。用 libpq 的 `PGHOST`、`PGPORT`、`PGUSER`、`PGPASSWORD`、`PGDATABASE` 和 `VALKEY_PORT`、`VALKEY_PASSWORD` 指定连接。脚本回滚 PostgreSQL 测试事务，Valkey 会保留测试数据与函数。

```bash
uv run gen/tests/wide.py
```

对比生成的站点函数库时，先在改动前保存基线。脚本通过 Docker 创建临时 Valkey，交替运行两份函数库，逐行输出服务端耗时、命令数和会话相关键的内存用量。

```bash
uv run gen/bench/valkey.py /path/to/before.lua site_db/src/kv_gen.lua > result.jsonl
```

## 分页查询与命令审计

生成 PostgreSQL 分页查询时保留逗号分隔的多表来源，显式连接保留原有条件，避免出现缺少连接条件的语句。可用[历史账单](../../../mod/bill/fn/bill/history.sql)与 [双端用例](../../../check/tests/bill_live/month.rs)核对币种、小数位、月份游标和角色限制。

`trigger/` 中的处理函数由生成器展开为命令入口。日志通过数字动作号查名称，dispatch 为 1 表示模块命令，0 表示普通日志。切勿给普通日志写入者开放内部处理函数。PostgreSQL 事务失败可回滚，Valkey 函数发生运行时错误不会撤销之前的写入，必须在首次写入前完成可预见的参数和权限检查。
