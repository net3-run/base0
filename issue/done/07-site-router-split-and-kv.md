# 07：`site_router` 拆分（`site_router_pg` + `site_router_kv` + `site_router`）

## 目标

将按域名路由与连接复用层拆分为 `site_router_pg`、`site_router_kv` 与 `site_router` 门面，使 Web/API 服务按 `Host` 请求头拿到 `Route { site_id, db: SiteDb }` 时彻底与底层存储解耦。

## 实现对比

1. `site_router_pg`：
   - 迁移现有 `site_router` 对 `hipg` 的多库独立连接与 O(1) `ConnLru`（因为 PostgreSQL 单条连接无法跨库 `USE db`，必须按 `site_id` 建连并 LRU 淘汰冷站）。
2. `site_router_kv`：
   - `DB 0` 存放 `site_host` 与 `host` 字典；路由查询通过 `FCALL_RO`（`route(host)`）配合共享有界 TTL `HostCache`（正负缓存）把域名解析为 `site_id`。
   - 连接模型极简化：当以超级管理员/服务凭证连接 Valkey 9 / Kvrocks 时，同一条单核多路复用 `hivk::Client`（或按服务角色配置的只读/读写模板连接）通过 `SELECT <site_id>` 即可直接操作任意站点，不再需要像 PG 那样为每个站点维护独立 TCP 连接与频繁淘汰重连；若配置为按 `site$<id>` 独立凭证，则同样复用 `ConnLru`。
   - 保留 `invalidate_host`、`invalidate_site`、`clear_host_cache`、`root()`、`resolve()`、`by_id()`、`by_host()` 与缓存失效重试逻辑。
3. 共享抽提：
   - 将 `HostCache` 与 `normalize_host`（零拷贝 `Cow<'_, str>`）、`site_db_name` 抽入 `site_router` 或 `base0_trait` / 内部共享，避免 PG 与 KV 两边重复实现域名 TTL 缓存。

## 验收标准

- `site_router` 在 `pg` 与 `kv` 特性下对外暴露完全一致的 `RouterConf`、`SiteRouter`、`Route` 接口。
- 在 `test.vk.sh` 下完成：域名绑定、大小写规范化路由、`site$0` 路由、正负缓存命中与失效、站点删除后缓存自愈，以及多站切换（DB 0 ↔ DB 1 ↔ DB 2）零跨站串库验证。
