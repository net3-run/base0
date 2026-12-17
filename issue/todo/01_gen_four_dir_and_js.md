# SQL 编译器四目录与 JS 生成

重构 `gen/` 编译器，彻底移除多站点控制站 `site0` 与 Rust 接口代码生成，改为支持四目录 SQL 模块并直接生成 PostgreSQL 脚本、Valkey Lua 函数、JS 调用封装、`icode` 编解码模式与 `pkg/hix` 路由元数据。

## 范围与目标

- 目录约定支持：扫描模块下 `ddl/`、`op/`、`trg/`、`api/` 目录；保留 `permanent` 防物理删表校验、`writes` 跨模块写声明校验与 `op/` 之外禁止绕过审计写库校验。
- 自动审计生成：为 `op/` 中的业务写入函数生成 PostgreSQL 审计命令视图与 `INSTEAD OF INSERT` 触发器（统一写入 `audit_log` 的 `uid`、`op_id`、`device_id`、`action_id`、`ip`、`val`），并在 Valkey 侧内联为单次原子 Lua 函数。
- 返回基数识别：标量 `RETURNS T` 映射为标量；`OUT` 参数与经静态分析确认至多一行的 `RETURNS TABLE(...)`（顶层 `LIMIT 1`、主键/唯一键点查、无分组聚合）映射为可空单条；其余映射为列表；`-- @stream` 生成分页游标调用。
- 保留参数元数据：提取 `api/` 函数参数中的保留名（`uid`、`uid_or_0`、`device_id`、`op_id`、`ip`、`captcha_token`），生成对应中间件绑定标识，其余业务参数生成 `icode` 编解码与类型声明。
- JS 产物输出：为每套模块或业务包输出 `@3-/pg` 参数化调用封装与 `@3-/valkey` `fcall`/`fcallRo` 二进制编解码调用封装，统一抹平 `u8`、`u32`、`u64`、`u128` 与 `bytea` 传输。

## 验收标准

- `./sh/clippy.sh` 零警告，编译器单测覆盖四目录解析、审计视图生成、基数识别、保留参数剥离与 Valkey Lua 生成。
- 生成的 `icode` 模式通过 `@i18n.site/icode` 双向编解码与 `tsc` 严格类型校验。
