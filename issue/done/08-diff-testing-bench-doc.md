# 08：双后端差分一致性测试、性能对比评测与文档

## 目标

验证 `--features full` 下 PostgreSQL 19 与 Valkey 9 两个后端的严格行为等价性，量化线上 KV 方案的性能收益，并完成全量代码审查与双语文档。

## 任务清单

### 1. 双后端差分测试套件（`./test.diff.sh`）

- 同时连接 `docker/pg`（PG 19）与 `docker/vk`（Valkey 9），创建同步执行器分别驱动 `pg` 与 `kv` 后端。
- 对完全相同的操作序列并行执行并逐一断言返回值、错误变体、排序与分页游标等价：
  - `base0`：站点开通 → 域名绑定/换绑/解绑 → 3 级成员权限变更 → 降级强杀 RW 账号 → 保留 RO/服务账号 → 删除站点与级联清理；
  - `site_db`：用户 CRUD → 管理员升降级 → 超长 UTF-8 User-Agent 截断去重 → 32B 设备令牌签发与校验 → 多账号同秒登录/切换/历史列表/全设备踢出 → 邮箱大小写拆分/占用冲突 `MailTaken`/同秒切换主邮箱 → `user_log` 五维键集游标分页与 `purge_before`；
  - `site_router`：多站域名切换、负缓存与失效后路由更新。

### 2. 性能对比评测（`bench/`）

- 对核心高频热路径进行同机器对照基准测试（PG 19 via `hipg` vs Valkey 9 via `hivk` Function）：
  - `signed.cur_uid`（认证热路径）
  - `signed.sign_in`（同秒切换写路径）
  - `mail.bind` / `mail.uid_by_addr`
  - `user_log.add` 与 `user_log.by_uid` 游标分页
  - `site_router.by_host`
- 产出评测 SVG 图表与 Markdown 片段，遵循 `skill/bench.md` 与 `skill/doc.md` 规范接入文档。

### 3. 全量代码审查与文档更新

- 运行 `./sh/clippy.sh`（`-D warnings -W clippy::absolute_paths`）、`RUSTDOCFLAGS="-D warnings" cargo doc`、`./test.sh`、`./test.pg.sh`、`./test.vk.sh`、`./test.diff.sh`。
- 对全部新 crate 执行子代理审查，检查是否存在不必要 `pub`、复数命名、冗余分配或遗漏测试。
- 为新增 crate 生成 `examples/basic.rs` 与 `i18n/zh/README.md`，并在审阅通过后运行 `i18n-site` 与 `bun x mdt` 生成完整 README。

## 验收标准

- `./test.diff.sh` 全量差分用例 100% 通过且返回值/错误语义一致。
- 全 workspace `clippy` 与 `cargo doc` 零警告。
