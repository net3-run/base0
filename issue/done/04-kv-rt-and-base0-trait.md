# 04：`kv_rt` 运行时与 `base0_trait` 共享抽象层

## 目标

建立 KV 后端的底层公共运行时（`kv_rt`）与 PG/KV 双后端共享的零依赖模型和异步接口契约（`base0_trait`）。

## 1. `kv_rt` Crate — 已落地

- 极简无损二进制编解码（`codec.rs`）：
  - `U8` / `U32` / `U64` / `U128`（与 `hipg::pgext` 同名，大端定长透传规避 Lua 53 位浮点截断）、`Ip(Option<IpAddr>)`（IPv4 5B / IPv6 17B / None 空串）、`Bin(Vec<u8>)`。
- Function 库管理与调用引擎（`func.rs`）：
  - `Lib::new(name, code)` + `Func::ro(name)` / `Func::rw(name)` / `Func::new(name, ro)`；自动感知 `NOSCRIPT` / 函数缺失并幂等执行 `FUNCTION LOAD REPLACE`，`ro = true` 自动走 `FCALL_RO`。
  - 直接透传 `hivk::{Error, Result}`，不增加多余包装层。
- 多库上下文守卫（`db.rs`）：
  - `Kv` 包装 `hivk::Client` 与 `Lib`，提供 `use_db(db)` 仅在库号变化时执行 `SELECT <db>`、`load()`、`call()` 与 `close()`。

## 2. `base0_trait` Crate — 已落地

- 已完成 `base0_trait` crate（零驱动依赖，仅依赖 `thiserror` 与 `strum`）并接入 `base0_sql`、`base0`、`site_db` 与 `site_router`：

- 零驱动依赖：不依赖 `hipg` 也不依赖 `hivk`（仅 `thiserror` 与标准库类型 `IpAddr`）。
- 统一数据模型与枚举（从现有 `base0` / `site_db` / `site_router` 抽提复用）：
  - `base0` 模型：`MemberRole`、`MemberItem`、`SiteInfo`、`SiteItem`、`RoleAdd`、`RoleInfo`、`RoleItem`、`Mig`、`UpReport`、`UpErr`。
  - `site_db` 模型：`UidItem`、`AdminRole`、`AdminItem`、`DeviceInfo`、`DeviceItem`、`MailItem`、`SignedItem`、`SignedDevice`、`LogCursor`、`LogAdd`、`LogItem`。
  - `site_router` 模型：`Route<D>`、`RouterStat` 等。
- 统一语义错误：
  - 抽象双后端共享错误枚举与底层驱动透明错误包裹，保证上层业务逻辑（如 `Error::MailTaken`、`Error::NotMember`、`Error::ViewerReadOnly`、`Error::ProtectedSite`）在 PG 与 KV 下返回完全一致的错误变体。
- 异步存储 Trait（`impl Future`，禁止 `dyn`）：
  - 遵循 `skill/rust.md`，使用 Rust 2024 原生 trait `fn foo(&self, ...) -> impl Future<Output = Result<...>>`（零堆分配 `Box<dyn Future>`）；
  - 拆分控制面 trait（`SiteStore`、`MemberStore`、`RoleStore`、`UpStore`）、数据面 trait（`UidStore`、`AdminStore`、`AgentStore`、`DeviceStore`、`MailStore`、`SignedStore`、`LogStore`）与路由 trait（`SiteRouterStore`）。

## 验收标准

- `cargo check -p base0_trait` 依赖树中完全不出现 `hipg`、`hivk`、`bfmt` 或运行时。
- `kv_rt` 通过本地 `docker/vk/` 验证 `Lib` 加载、DB 隔离与 `FCALL`/`FCALL_RO` 调用往返无误。
