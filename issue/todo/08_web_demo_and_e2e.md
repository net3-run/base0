# 前端演示与双端联调验收

在 `web/` 构建演示站点并在 Cloudflare Workers（`wrangler dev`）、Bun 与本地 Docker PostgreSQL / Valkey 环境中完成全链路端到端验证。

## 范围与目标

- 前端演示工程：在 `web/` 接入 WebC `hix` 与 `Captcha.hix`，对接 `gen/` 生成的 JS 接口与类型声明，演示账户登录、多账号切换、组织项目管理、AI 流式响应、验证码弹窗重试与浏览器原生 base64url S3 图片直传。
- Cloudflare Workers 验证：编写 Worker 入口将 `pkg/hix` + `pkg/base` + `wasm/captcha` 打包验证，覆盖 `workerd` 条件下分别连接 PostgreSQL 与 Valkey 的请求处理、设备 Cookie 签发与环境留痕。
- 持续集成门禁：建立根目录全量脚本，串联 Rust 编译器测试、JS 包单测、类型检查、`workerd` 摇树校验与双端集成测试。

## 验收标准

- `wrangler dev` 本地 Worker 环境与 Bun 环境均跑通登录、验证码、文件 S3 直传、批处理合批与 AI 流式返回。
- 全部文档翻译与 `mdt` 生成检查无误。
