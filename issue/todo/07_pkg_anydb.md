# AnyDB 平台管理 JS 包

在 `pkg/anydb/` 实现平台侧管理适配器，使用 `@3-/valkey` 直连 AnyDB 系统管理端口，为上层应用或平台运营提供租户组织开通、建库、停用恢复、计算组与用量采集能力。

## 范围与目标

- 组织与开库管理：基于 `@3-/valkey` 封装 AnyDB 管理协议的 `ensure_org`、`get_org`、`create_db`、`get_db`、`stop_org`、`resume_org`，支持按来源、命名空间、本地组织号与幂等票号重试核验回执。
- 引擎鉴权校验串生成：使用 Web Crypto 实现与 AnyDB 兼容的 Valkey 校验串与 PostgreSQL SCRAM-SHA-256 校验串生成，兼容 Cloudflare Workers、Bun 与 Node.js。
- 计算组与用量同步：封装计算组授权（`set_group`、`grant_group`、`revoke_group` 等）与组织只读凭据配置，实现按账期分页拉取整库与用户明细用量并对接 `pkg/bill` 同步接口。

## 验收标准

- 在独立测试环境连接 AnyDB 管理端口或模拟服务端，验证幂等开库回执核验、停用组织后连接终止、计算组权限与按月分页拉取用量一致性。
- 确认 `pkg/base` 与 `pkg/bill` 不依赖 `pkg/anydb`，独立应用与租户部署零引入平台管理代码。
