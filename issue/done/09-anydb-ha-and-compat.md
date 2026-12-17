# 09：AnyDB 无状态多对等节点高可用与兼容性接入

## 目标

使 `base0`（含 `base0_pg`、`base0_kv`、`site_db`、`site_router`）原生支持自研分布式超大集合数据库 AnyDB 的无状态多对等节点高可用拓扑，并补齐 AnyDB 对 `base0` 实际使用的 PostgreSQL 19 与 Valkey 9 协议及系统语义的兼容。

## 已完成实现与验证范围

### base0 侧高可用与多节点特性适配

- 特性透传开关：在 `site_db_kv`、`base0_kv`、`site_db_pg`、`base0_pg`、`site_db`、`base0`、`site_router` 透传 `peer`、`tls`、`uri`、`dns`（原 `kv_rt` 已下沉清理，`site_db_kv` / `base0_kv` 直接基于 `hivk`）。
- PG 无状态对等路由与控制面：通过 `hipg::Conn` 统一分发 `hipg::Client` 与 `hipg::PeerClient`（替换本地 `PgConn` / `RouterPgConn`），提供 `PeerSiteRouter`、`Base0::bootstrap_pg_peer`、`Base0::connect_pg_peer` 与 `SiteDb::pg_peer`；遇到瞬态异常时优先原地 `reconnect` / `try_reconnect` 切换健康节点以保留冷却状态。
- KV 多对等节点与稀疏无限库：`base0_pg::Conf::from_pg`（支持 `.ssl_mode(...)` 覆盖模板 TLS 策略）与 `base0_kv::Conf::from_vk` 保留多节点权重负载均衡、冷却与 TLS 配置模板；`base0_kv::Conf::unlimited_db()` 将 `max_db` 设为 `0` 对接 AnyDB 稀疏无限逻辑库，并通过 `hivk::FuncClient` 自动切换对等节点与重载丢失的 Lua 函数库。

### AnyDB 后端兼容性与无状态 HA 实现（联动 `/Users/z/rs/any/issue/todo/`）

- PostgreSQL 端：补齐 `定宽整数扩展`、`u64_minmax_ops` BRIN、`CREATE DATABASE ... TEMPLATE` 中的 `LANGUAGE sql` 与 `plpgsql` 过滤、`SequenceSpecSig` 序列选择性重载、CDC `AutoId` `commit_ts` 水位围栏与 `DatabaseDropped` 区分防自回显清除、同节点多核咨询锁隔离与跨核 `DROP DATABASE ... FORCE` 会话终止、`PlanNode::Scan` 系统列宽度与 `UPDATE ... FROM` / `DELETE ... USING` 带 `RETURNING` 求值、`local_abort_hook` 本机终止直达以及会话开库实时角色检查。
- Valkey 端：补齐稀疏无限逻辑库、角色 ACL（含 `db=` 规则）、跨节点 `resolve_login_synced` 全角色 ACL 同步、`FCALL` / `FCALL_RO` / `FUNCTION` 子命令触发 `sync_functions_if_stale` 跨节点 Lua 注册表同步，并新增双对等 TCP 节点 HA 集成测试（`db/valkey/server/tests/stateless_peer_ha_test.rs` 与 `app/embed/tests/base0_pg_compat_test.rs`）。
- 远程深度审查追踪卡片：`/Users/z/rs/any/issue/todo/1_pg_07f3e_base0_pg_stateless_ha_review.md` 与 `/Users/z/rs/any/issue/todo/3_valkey_13d2f_base0_valkey_stateless_ha_review.md`，后续由远程 AI 审查收敛至零 P0 / P1 / P2。

## 验收进展

- `base0` 单元测试、`peer`/`tls`/`uri`/`dns` 全特性矩阵检查、双对等故障切换及针对 `anydbd` 的 live E2E（`base0_pg`、`base0_kv`、`site_db --features full` 差分、与 `base0 --features full` 控制面差分）均已通过（对应 AnyDB 侧修复已同步合入 `5810ab25`）。
- 多语言文档已同步更新中文源文件、英文译文及各 crate `README.md`。
