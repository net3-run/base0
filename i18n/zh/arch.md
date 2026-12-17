# 架构设计与开发流程

base0 面向 Cloudflare Workers、Bun 与 Node.js，让独立应用、AnyDB 租户和 AnyDB 平台共用同一套账户、组织、项目、文件、验证码与计费模型。开发者用 PostgreSQL 表结构与 SQL 函数定义业务，由 Rust 编译器 `gen/` 生成 PostgreSQL 调用、Valkey Lua 函数、JS 数据库接口、编解码描述与接口路由，服务端与前端运行在 JS 与 WASM 之上。

## 运行形态与 JS 包划分

系统不再维护多站点控制站与域名切库路由，每个部署实例直接面向单个 PostgreSQL 或 Valkey 实例，将 JS 业务能力拆为三套显式接口包：

- 底座包 `pkg/base`：提供用户、设备留痕、会话、组织、验证码与文件上传入口，单独运行在 PostgreSQL 或 Valkey 上即可使用，也供 AnyDB 租户管理终端用户。
- 计费包 `pkg/bill`：提供项目用量、多币种、汇率、汇率损耗、扣费授权与账单摘要，按需在底座之上挂载。
- 引擎管理包 `pkg/anydb`：仅平台后台引入，通过 `@3-/valkey` 连接 AnyDB 管理端口，执行 `ensure_org`、`create_db`、`stop_org`、`resume_org`、计算组授权与用量读取。

[三种运行形态与多层服务](saas.md) · [组织与项目权限](org.md) · [多币种与扣费授权](money.md)

## 目录分工

- `gen/`：Rust 实现的 SQL 编译器，扫描各业务模块，输出 PostgreSQL 触发器/视图/脚本、Valkey Lua 函数库、JS 调用封装、`icode` 编解码描述与路由清单。
- `wasm/captcha/`：基于 `captcha_verify` 封装的跨平台 WASM 模块，生成多轮点击验证图与服务端坐标校验。
- `mod/`：SQL 业务模块目录，包含 `audit`、`iam`、`org`、`captcha`、`file`、`mig`、`bill`、`fx`、`report` 等模块。
- `pkg/`：工作区 JS 包，含类 Hono 批处理框架 `pkg/hix`、底座包 `pkg/base`、计费包 `pkg/bill` 与平台管理包 `pkg/anydb`。
- `sql/`：基础扩展脚本 `sql/ddl/ext.sql`、生成产物与结构快照。
- `web/`：站点前端与演示工程，接入 WebC `hix` 与 `Captcha.hix`。
- `docker/`：本地容器编排与通过 `docker/pg/pgext` 链接的 `anydb_pgext` 扩展源码。

## 服务端框架与双端驱动

服务端框架 `pkg/hix` 基于 Web Standard 的 `Request` 与 `Response`，以类 Hono 的链式路由与中间件运行在 Cloudflare Workers、Bun 与 Node.js。

- 协议与合批：兼容 `hix` 线路协议，浏览器通过 `PUT` 提交 `icode` 编码的 `CallLi` 批次，服务端并发执行各子调用，按完成顺序写出二进制响应帧，支持普通一元调用与 AI 服务端流式返回，同时保留常规 HTTP 路由。
- 中间件自动装配：框架根据 `gen/` 导出的函数签名元数据，在调用前自动注入登录校验、设备提取、环境留痕、验证码核验与写头屏障，并将前端 `icode` 参数转为数据库接口所需类型。
- 数据库驱动：PostgreSQL 驱动使用 `@3-/pg`（配合 `typeLoad` 注册 `anydb_pgext` 的 `u8`、`u32`、`u64`、`u128` 解码器，动态参数化查询走 `query`，脚本走 `exec`）；Valkey 驱动使用默认开启自动管道合批的 `@3-/valkey`，将 `HELLO 3` 与 `SELECT` 在单次往返内完成握手。

## 核心链路设计

### 操作留痕与四目录约定

所有业务写入均通过审计入口驱动，不直接向业务表裸写。每个模块按[模块约定](module.md)拆分 `ddl/`、`op/`、`trg/`、`api/` 目录：

- PostgreSQL 侧由 `api/` 完成权限校验后写入审计视图或审计表，触发器调用 `op/` 函数完成业务变更并追加 `audit_log`，记录 `uid`、操作员 `op_id`（用户本人操作为 0）与 `device_id`，业务与日志在同一事务内提交。
- Valkey 侧由编译器将权限校验、业务操作函数与 `audit_log` 索引维护编译为单次原子 Lua 函数；运行时错误不会自动回滚已完成写入，变更前须完成前置检查。

### 身份复用与设备环境留痕

- 会话提取：浏览器通过长期 `HttpOnly` Cookie 持有 32 字节随机 `device_token`。仅当请求批次内存在声明了 `uid`、`uid_or_0` 或 `device_id` 的接口时，中间件才按需查询一次数据库获取 `device_id` 与当前 `uid`，并挂在请求上下文中供同批并发调用复用，不跨请求缓存 `uid`，确保登出与踢人实时生效。
- 环境变更留痕：User-Agent 单独建表并仅存 hash；服务端对当前客户端 IP、时区、语言与 User-Agent hash 计算 `env_hash`，与设备表记录比对，仅在 `env_hash` 发生变化时追加设备环境留痕表并更新设备表当前快照。

### 验证码与图片直传

- 验证码：沿用 `hix` 验证流程，接口参数声明 `captcha_token` 时自动触发验证中间件。挑战生成与坐标比对由 `wasm/captcha` 完成；独立 `captcha_token` 表保存 32 字节随机令牌，校验时原子查询并删除。
- 图片与文件直传：采用标准 S3 预签名直传协议。用户先提交文件 hash 与大小，服务端校验权限并签发直传令牌，对象键由浏览器原生 base64url 编码生成；独立文件表仅保存 hash 二进制与字节大小，并通过触发器自动累加用户已使用的文件总大小。

## 开发流程

1. 阅读 `./skill/rust.md` 与 `i18n/zh/module.md`，理解或定位代码优先使用 `./search.sh`。
2. 在 `mod/<模块>/` 的 `ddl/`、`op/`、`trg/`、`api/` 下编写表结构、无权操作、表级触发器与权检接口，相关待办见 [重构任务清单](../../issue/todo/README.md)。
3. 运行 `gen/` 检查结构快照差异、生成 PostgreSQL 脚本、Valkey Lua 函数、JS 接口与 `icode` 类型定义。
4. 运行 `./sh/clippy.sh`、`./test.sh` 与 JS 包测试验证双端语义与接口契约。
5. 由子代理对照代码规范审查并优化，再依据 `./skill/doc.md` 更新中文文档。
