# 06：`base0` 控制面拆分（`base0_pg` + `base0_kv` + `base0`）

## 目标

保持「控制站 `site$0` 与业务站 `site$<id>` 完全同构」模型不变，把控制面管理 `base0` 拆分为 `base0_pg`、`base0_kv` 与 `base0` 门面，并在 KV 模式下基于 Valkey 9 `SELECT <site_id>` + `db=<site_id>` ACL 对等实现多业务站点隔离与角色权限吊销。

## 核心映射设计（PG 19 ↔ Valkey 9 / Kvrocks）

- 控制库：`base0_pg` 用 `site$0`（含 4 张控制面表 + 11 张业务表）；`base0_kv` 用 `DB 0`（同构存放控制面结构与站点 0 业务数据）。
- 站点库：`base0_pg` 用 `site$<id>`（克隆自 `site_tpl`）；`base0_kv` 用 `SELECT <id>` 对应编号数据库（按需分配/复用站点 ID）。
- `site.add`：`base0_pg` 插入 `public.site`、克隆 `site_tpl`、建角色并写 `Owner`；`base0_kv` 在 `DB 0` 注册 `site` 记录与 `Owner`、初始化 `DB <id>` 序列与主用户 `ACL SETUSER`。
- `site.rm`：`base0_pg` 执行 `DROP DATABASE WITH (FORCE)` 并删主/子角色与控制面记录；`base0_kv` 执行 `CLIENT KILL` 断该库在线会话、`ACL DELUSER` 删主/子账号、`SELECT <id> FLUSHDB` 并清理 `DB 0` 记录。
- `role.add`（读写）：双端均校验 `site_user` RBAC；`base0_pg` 执行 `CREATE ROLE ... INHERIT` + `SET ROLE`，`base0_kv` 执行 `ACL SETUSER site$<id>$<name> on ><pw> db=<id> ~* +@all -@dangerous`。
- `role.add`（只读）：双端均校验 `site_user` RBAC；`base0_pg` 执行 `CREATE ROLE ... IN ROLE site$<id>$ro`，`base0_kv` 执行 `ACL SETUSER site$<id>$<name> on ><pw> db=<id> ~* +@read +select +fcall_ro`。
- `member.set(Viewer)`：`base0_pg` 自动设 `NOLOGIN`、`pg_terminate_backend` 强杀连接并删个人读写子角色；`base0_kv` 自动检索 `site_role` 个人读写子账号，执行 `CLIENT KILL USER` 强杀旧连接 + `ACL DELUSER` 删除。
- `up().run` / `latest`：`base0_pg` 按 `mig` 版本事务升级 `site$0`、`site_tpl`、`site$1..N`；`base0_kv` 装载并升级集群全局版本化 Redis Function 库（`FUNCTION LOAD REPLACE`），按需执行存量库结构补丁脚本并回填 `site.ver`。

## 细节处理要点

- 禁止默认访问 DB 0 越权：在 `base0_kv::init` / 建库阶段对所有普通站点 ACL 用户显式限定 `db=<id>`（不带 `0`，且禁止 `alldbs`），防止站点子账号连接默认落在 DB 0 后误读写控制库；连接后需先 `SELECT <id>` 才能操作键空间。
- 保留共享 SQL 真相源：`base0/sql/{ddl,op,up}` 继续由 `base0` crate 统一托管，供 `sql2kv` 读取并生成 `kv/src/kv_gen.rs` 与控制面 Lua Function。

## 验收标准

- `base0_kv` 在本地 Valkey 9 上实测验证：
  - `site$1` 账号试图访问 `DB 0` 或 `SELECT 2` 被 Valkey `NOPERM` 拒绝；
  - `Viewer` 只读子账号允许 `FCALL_RO`、拒绝写入函数与写入命令；
  - `member().set(site_id, uid, op, MemberRole::Viewer)` 后，旧活跃连接立刻断开且无法重连。
- `base0::Conf`、`Base0::bootstrap` / `init` / `site()` / `member()` / `role()` / `up()` API 保持一致。
