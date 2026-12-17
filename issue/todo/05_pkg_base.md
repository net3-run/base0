# 底座 JS 业务包

在 `pkg/base/` 实现独立运行与租户共用的核心 JS 业务包，统一封装 PostgreSQL（`@3-/pg`）与 Valkey（`@3-/valkey`）双后端、设备环境留痕、WASM 验证码与标准 S3 预签名直传。

## 范围与目标

- 双驱动统一装配：根据配置连接 PostgreSQL（自动执行 `typeLoad(sql, PGEXT)` 注册定宽类型解码）或 Valkey（默认开启自动管道合批），对上层暴露一致的数据库执行上下文。
- 设备与环境留痕：对接 `pkg/hix` 设备提取钩子，读取请求 IP、时区、语言与 User-Agent，计算 `ua_hash` 与 `env_hash`，仅当 `env_hash` 与设备当前记录不同时异步更新 UA 表、`iam_device` 与 `iam_device_env`。
- 验证码接入：集成 `wasm/captcha` 挂载 `POST /captcha` 取题路由，并接入 `mod/captcha` 32 字节 `captcha_token` 写入与一次性查删校验。
- 标准 S3 直传：提供预签名直传申请接口，接收前端提交的文件二进制 hash 与字节大小，校验登录与配额后生成标准 S3 签名直传 URL 与令牌（对象键由 hash 经浏览器/标准 base64url 编码生成），直传确认后写文件表并触发更新用户已用空间。
- 业务路由导出：装配 `iam`、`org`、`audit`、`file`、`captcha` 生成接口到 `pkg/hix` 路由，并支持以任意调用方扩展业务路由。

## 验收标准

- 同一套业务接口分别连接 PostgreSQL 与 Valkey 通过完整单元测试与集成测试。
- 验证浏览器原生 `Uint8Array.prototype.toBase64({ alphabet: 'base64url', omitPadding: true })` 与服务端 S3 对象键一致并成功完成预签名直传闭环。
