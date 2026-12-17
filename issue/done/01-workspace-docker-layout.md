# 01：Workspace 与 Docker 目录重组

## 目标

将现有单后端目录结构调整为支持 PG 19 与 Valkey 9 并行测试、多 crate 特性按需编译的清晰布局。

## 任务清单

### 1. Docker 目录拆分（`docker/`）— 已完成

- `docker/pg/`：已迁入 `up.js`、`down.js`、`up/`、`conf/`、`pgext` 与运行数据，路径适配已完成。
- `docker/vk/`：已新增 `up.js`、`down.js`、`conf/valkey.conf`（`valkey/valkey:9-alpine` + `databases 1024`）。
- 线上 `kvrocks`：协议层面兼容 Redis Function 与多库 `SELECT` 接口；`docker/vk/` 只用于本地测试，`kv_rt` 不对单集合大小做人工分片。

### 2. 测试脚本拆分（根目录）— 已完成

- `./test.sh`：运行全 workspace 离线单测（包含 `base0_gen` 状态机词法/语法/代码生成校验、SQL 覆盖校验与无驱动单测）。
- `./test.pg.sh`：已由原 `test.sql.sh` 更名升级，拉起 `docker/pg/up.js`，双遍导入 `site$0` 与 `site_tpl` DDL/FN 并校验 `pg_proc`，设置 `BASE0_TEST_PG=1` 运行 `pg` 后端实库测试及示例。
- `./test.vk.sh`：已升级，拉起 `docker/vk/up.js`，用 `base0_gen kv` 编译 `sql/ddl/site` + `sql/fn/site` 并装载到 Valkey 9 验证 `FCALL`/`FCALL_RO`、`SELECT <site_id>` 数据隔离、`db=<site_id>` ACL 及 `CLIENT KILL USER`，并运行 `kv_rt`、`site_db_kv` 与 `site_db --features kv` 实库测试及示例。
- `./test.diff.sh`：已落地，同时拉起 `docker/pg` 与 `docker/vk` 并启用 `--features full` 运行 PG vs Valkey 双后端差分一致性测试。

### 3. Workspace Crate 骨架搭建

- 已完成 `sql`（`base0_sql`）、`base0_gen`（合并原 `sql2kv` 与 `gen/*.js`）、`base0_trait`、`kv_rt`、`site_db_pg`、`site_db_kv`、`site_db`、`base0_pg`、`base0_kv` 与 `base0` 门面；剩余按 `./sh/new.sh` + `cargo add` 创建并接入：

1. `site_router_pg`、`site_router_kv`

### 4. `hivk` 与 `hipg` 依赖打通

- 已全部切换至 crates.io 线上最新版本（`hivk = "0.1.0"` 启用 `standalone,acl`，`hipg = "0.2.1"` 启用 `pgext`），移除所有本地路径依赖。

## 验收标准

- `./docker/pg/up.js --no-open` 与 `./docker/vk/up.js --no-open` 可同时运行且端口互不冲突（PG `5432`、pgAdmin `5050`、Valkey `6379`）。
- `cargo check --workspace --no-default-features --features pg` 与 `--features kv` 及 `--features full` 均可独立编译，且 `--features kv` 编译产物依赖树中不含 `hipg`。
