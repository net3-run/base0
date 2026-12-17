# base0 重构设计方案

本文档整理 base0 从旧版 Rust 服务端全面重构为 JS + WASM 架构的设计决策与模块边界。

## 重构目标与技术栈

- 运行时迁移：彻底清理旧版基于 hix 的 Rust 服务端代码，采用 JS + WASM 实现服务端与站点，原生支持部署到 Cloudflare Workers、Bun 与 Node.js。
- Rust 保留范围：Rust 侧仅保留 PostgreSQL 到 Valkey + Lua 与 JS 的编译器 `gen/`，以及验证码生成与校验模块 `wasm/captcha`。
- 双后端数据库：业务存储同时支持 PostgreSQL（统一通过 `anydb_pgext` 提供定宽整数 `u8`、`u32`、`u64`、`u128`）和由编译器转译生成的 Valkey + Lua。
- 数据库 JS 驱动：使用 `~/i18n/rs` 下的 `@3-/pg`（支持 `typeLoad`、`errMeta`、`query` 与 `exec`）与 `@3-/valkey`（默认启用自动管道合批 `autopipe`，支持单往返 `DB` 握手、`fnLoad` 与 `fcallBin`/`fcallRoBin`）。
- 前端与编解码：网站采用 JS + WASM，兼容 WebC 与 `@i18n.site/icode` 二进制列式编解码。

## 目录规划与三包拆分

顶层目录全部收敛在当前仓库内，通过 Bun workspace 与 Cargo workspace 管理：

- `gen/`：Rust 实现的 SQL 编译器，扫描四目录 SQL 模块并生成 PostgreSQL 脚本、Valkey Lua 函数、JS 调用封装、`icode` 编解码模式与路由元数据。
- `wasm/`：跨平台 WASM 模块目录，首期封装 `/Users/z/i18n/rs/captcha_verify`。
- `mod/`：按业务拆分的 SQL 模块目录，包含 `audit`、`iam`、`org`、`captcha`、`file`、`mig`、`bill`、`fx`、`report`。
- `pkg/`：工作区 JS 包，各自保留独立 `package.json`：
  - `pkg/hix`：基于 Web Standard `Request` / `Response` 的类 Hono 跨平台批处理框架。
  - `pkg/base`：底座业务包，封装 `iam`、`audit`、`org`、`captcha`、`file`，支持单库独立部署及 AnyDB 租户管理终端用户。
  - `pkg/bill`：计费分账包，封装 `bill`、`fx`、`report`，按需在底座之上挂载。
  - `pkg/anydb`：AnyDB 平台管理包，仅平台后台引入，通过 `@3-/valkey` 连接 AnyDB 管理端口操作组织开库、停用恢复、计算组与用量采集。
- `sql/`：扩展定义 `sql/ddl/ext.sql`、编译产物与结构快照。
- `web/`：站点前端与演示应用。
- `docker/`：本地容器编排与通过 `docker/pg/pgext` 软链接引用的 `anydb_pgext`。

系统取消多站点控制站与按域名动态切库路由，每个部署实例直接面向单个 PostgreSQL 或 Valkey 实例，支持三种运行形态：

- 独立应用：直接使用 `pkg/base`（按需加 `pkg/bill`）运行在自有 PostgreSQL 或 Valkey 上。
- AnyDB 租户后台：租户在 AnyDB 开通数据库后，运行同一套 `pkg/base` 管理自己的用户与业务。
- AnyDB 平台运营：平台运行 `pkg/base` 与 `pkg/bill`，并挂载 `pkg/anydb` 管理租户资源与同步计费。

## SQL 四目录分层与操作留痕

每个业务模块内部按职责拆分为四个目录，保持短命名与单一职责：

- `ddl/`：表结构、序列与索引定义，一张表对应一份文件。
- `op/`：不检查权限的纯操作 SQL 函数，供触发器或内部组合调用。
- `trg/`：表级触发器定义，只做轻量条件判断并调用 `op/` 函数，不检查权限。
- `api/`：对外暴露的接口函数，负责权限校验、只读查询与触发写入入口。

写入链路由操作留痕驱动：

- 开发者手写 `ddl/`、`op/`、`api/` 与少量表级 `trg/`，每个写操作对应的审计命令视图与 `INSTEAD OF INSERT` 触发器由 `gen/` 根据 `op/` 自动生成。
- PostgreSQL 侧由 `api/` 校验权限后插入审计入口，触发器调用 `op/` 写业务表并追加 `audit_log`，同事务提交。
- Valkey 侧由 `gen/` 将权限校验、`op/` 逻辑与 `audit_log` 写入及索引维护内联为单次原子 Lua 函数。
- `audit_log` 记录目标用户 `uid`、操作员 `op_id`（用户本人操作默认 0）、设备 `device_id`、动作编号 `action_id`、客户端 `ip` 与参数字节 `val`。

## PG 到 JS 与 icode 自动生成规则

编译器直接解析最新的 PostgreSQL 函数签名与查询体，生成 JS 调用器与 `icode` 模式：

- 标量返回：`RETURNS T` 映射为对应 JS 标量（`u8`/`u32` 为 `number`，`u64`/`u128` 为 `bigint`，`bytea` 为 `Uint8Array`）。
- 单行多列：优先采用 `OUT` 参数声明，PostgreSQL 原生限定至多返回一行。
- 表集返回：使用 `RETURNS TABLE(...)` 时，编译器静态分析顶层查询是否包含 `LIMIT 1`、主键/唯一键点查或无分组聚合，自动识别为至多一条或返回数组，持续增长列表用 `-- @stream` 标记生成游标分页。
- 保留参数自动注入中间件且禁止前端传入：
  - `uid`：要求已登录，未登录直接拒绝。
  - `uid_or_0`：允许登录或访客访问，未登录传入 0。
  - `device_id`：由设备 Cookie 中间件解析或创建后注入。
  - `op_id`：默认注入 0，代办场景注入操作员编号。
  - `ip`：解析客户端真实 IP 注入。
  - `captcha_token`：声明此参数时自动挂载验证码校验中间件，经前端或扩展校验并原子消费令牌后再调用数据库（从前端业务入参中剥离，若 SQL 签名声明则由服务端透传或剥离）。
- 其余参数按声明顺序经 `icode` 解码后直接传入数据库接口，无需手写胶水转换。

## 类 Hono 跨平台 hix 框架与身份复用

服务端框架 `pkg/hix` 基于 Web Standard `Request` / `Response`，参考 `/Users/z/rs/io/hix` 的协议与提取器设计：

- 路由与协议：提供常规 HTTP 路由及 `hix` 二进制 `PUT` 批处理入口（解码 `CallLi` 的 `id_li`、`func_li`、`arg_li`、`extra_li`），支持单请求并发执行多个接口，按完成顺序写出二进制帧，支持 AI 服务端流式返回与写头屏障。
- 按需查库与批内复用：请求 Cookie 保存 32 字节随机 `device_token`。仅当本批次调用的函数中存在需要 `uid`、`uid_or_0` 或 `device_id` 的接口时，框架才查询一次数据库解析 `(device_id, uid)`，并挂载到请求上下文供同批全部并发调用复用；不跨请求缓存 `uid`，确保登出与封禁实时生效。

## 设备环境变更留痕

- User-Agent 单独建表，仅存储 UA 文本与对应的 hash，设备主表与环境留痕表仅保存 `ua_hash` 引用。
- 每次按需提取设备信息时，基于当前 IP、时区、语言与 `ua_hash` 计算聚合 `env_hash`。
- 仅当计算结果与设备主表记录的 `env_hash` 不一致时，向独立留痕表 `iam_device_env` 追加一条变更记录并更新设备主表快照，避免无效重复写入。

## 验证码流程

- 挑战生成与坐标比对基于封装为 WASM 的 `captcha_verify`，沿用 `/Users/z/rs/io/hix` 的验证交互协议（`POST /captcha` 取题、`State::Captcha` 触发验证、`ExtraKind::CaptchaAnswer` 提交答案）。
- 独立 `captcha_token` 表保存 32 字节随机令牌，接口校验时查询该令牌是否存在并在验证后原子删除，防止重放。

## 图片与文件直传流程

- 采用标准 S3 预签名直传协议：前端先提交文件二进制 hash 与字节大小，服务端校验权限与配额后生成直传令牌，S3 对象键采用文件 hash 的 base64url 编码（前端直接使用浏览器原生 base64url API，无需手写编码）。
- 数据库拆分独立文件表，仅记录文件 hash 二进制与字节大小，并通过表级 `trg/` 触发器在新增或删除文件记录时自动累加或扣减用户已使用的文件总大小。

## 相关文档与后续待办

- [架构设计与开发流程](i18n/zh/arch.md)
- [SQL 模块与代码生成约定](i18n/zh/module.md)
- [重构待办与任务拆分](issue/todo/README.md)
