# 底座模块 SQL 重构

将现有核心基础模块迁移至 `ddl/`、`op/`、`trg/`、`api/` 四目录结构，并补充 32 字节验证码令牌、设备环境变更留痕、独立 UA hash 表与文件直传存储表。

## 范围与目标

- `mod/audit`：保留操作日志表 `audit_log`（含 `uid`、`op_id`、`device_id`、`action_id`、`ip`、`val`、`ts`）与动作字典 `audit_action`，只读查询按 `uid`、`op_id`、`device_id`、`ip` 分页。
- `mod/iam`：
  - 将 `iam_device.token` 统一为 32 字节随机二进制 `device_token`，并保存当前环境聚合哈希 `env_hash`。
  - User-Agent 单独建表，仅存储 UA 文本与对应内容 hash，设备表与留痕表仅存 `ua_hash` 引用。
  - 新增设备环境变更留痕表 `iam_device_env`，记录变化后的 `device_id`、`ip`、`tz`、`lang`、`ua_hash`、`env_hash`、`ts`，仅在 `env_hash` 变更时通过 `op/` 写入。
  - 会话表 `iam_signed`、`iam_uid`、`iam_host`、`iam_mail`、`iam_admin` 按四目录拆分为 `ddl/`、`op/`、`trg/`、`api/`。
- `mod/captcha`：新增独立 `captcha_token` 表，主键或唯一键为 32 字节随机 `token`（带 `device_id`、`expire_ts`），提供原子查询并删除接口与过期清理接口。
- `mod/file`：新增独立文件表（记录 `hash` 二进制与文件字节大小、上传用户 `uid` 与状态）及用户存储配额汇总字段/表，通过 `trg/` 触发器在新增或删除文件记录时自动累加或扣减用户已使用的文件总大小。
- `mod/org` 与 `mod/mig`：将组织、成员、项目、数据库绑定与迁移版本记录迁至四目录规范。

## 验收标准

- 所有模块通过 `gen/` 编译为 PostgreSQL 脚本与 Valkey Lua 函数库，无绕过审计的裸写报错。
- 在 PostgreSQL 与 Valkey 隔离实例上验证双端返回一致，文件表写入/删除触发器准确维护用户总字节数，`captcha_token` 查删具备一次性原子语义。
