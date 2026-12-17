# 05：`site_db` 拆分（`site_db_pg` + `site_db_kv` + `site_db`）

## 目标

将现有单后端 `site_db` 拆分为互不耦合的两个实现 crate 与一个轻量门面 crate，使 `uid`、`admin`、`agent`、`device`、`mail`、`signed`、`log` 七大业务模块可在 PG 19 与 Valkey 9/Kvrocks 之间无感切换。

## 模块拆分（已完成）

1. `site_db_pg`：
   - 将站内 7 大业务模块迁入独立 `site_db_pg`，通过 `base0_sql::site::*` 调用 PostgreSQL 19 函数并实现 `base0_trait::site` 异步 trait。
2. `site_db_kv`：
   - 使用 `base0_gen` 从同一套 DDL + PG Functions 编译生成 `src/kv_gen.rs`（`LIB` 与 38 个 `Func::ro`/`Func::rw` 常量）。
   - 复用 `base0_trait::site` 的输入校验与规范化（`AGENT_MAX_LEN = 1024` UTF-8 截断 + `ihash::hash128`、`TOKEN_LEN = 32` + `getrandom`、单次扫描 `split_mail`、`check_nonzero`、`normalize_non_empty`）。
   - 将 `uid` / `admin` / `agent` / `device` / `mail` / `signed` / `log` 全部分发给 `kv_rt::Kv` 执行对应的 Redis Function（只读操作走 `FCALL_RO`）。
3. `site_db` 门面 crate：
   - `Cargo.toml` 定义：`default = ["pg"]`、`pg = ["dep:site_db_pg", "dep:hipg"]`、`kv = ["dep:site_db_kv", "dep:hivk"]`、`full = ["pg", "kv"]`。
   - 通过零 `dyn` 特性门控枚举 `SiteDb` + 7 大领域句柄枚举与 `dispatch!` 分发，实现 `base0_trait::site::SiteDbStore`；单特性编译零冗余依赖，`full` 特性下由 `diff.rs` + `./test.diff.sh` 执行 PG vs Valkey 同构差分验证。

## 验收标准

- `--no-default-features --features pg` 与 `--no-default-features --features kv` 均编译零警告，且 `kv` 模式下不链接 `hipg`。
- 现有 `site_db` 全量业务逻辑（含 `MailTaken` 冲突、`>1024B` UTF-8 UA 截断、`signed` 同秒多账号切换、`user_log` 5 种维度游标分页与 `purge_before`）在 `site_db_kv` 全部通过验证。
