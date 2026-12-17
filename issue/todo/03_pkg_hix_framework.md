# 跨平台 hix 框架

在 `pkg/hix/` 实现基于 Web Standard `Request` / `Response` 的类 Hono 轻量服务端框架，原生支持 Cloudflare Workers、Bun 与 Node.js，完整兼容 `hix` 线路协议与 WebC 前端。

## 范围与目标

- 路由与洋葱中间件：提供常规 HTTP 路由（`GET`/`POST`/`PUT` 等，用于健康检查、取题与文件回调）和 `hix` 批处理挂载入口，中间件按函数注册顺序组合。
- `hix` 批处理与流式协议：解码前端 `PUT` 提交的 `icode` `CallLi`（`id_li`、`func_li`、`arg_li`、`extra_li`），并发执行各调用并按完成顺序写出 `[uvarint call_id][u8 state][uvarint len][payload]` 响应帧；支持普通一元调用与 AI 流式逐项推送（客户端断开或取消时及时中止上游）。
- 写头屏障：若批内存在设置 Cookie 或响应头的调用，暂存响应帧至有界队列，待所有写头调用释放或触发阈值后统一发出响应头。
- 按需惰性提取与批内复用：解析 `gen/` 生成的函数保留参数元数据，仅当批内存在需要 `device_id`、`uid` 或 `uid_or_0` 的函数时，才按请求 Cookie 中的 32 字节 `device_token` 查询一次数据库，并将结果挂在上下文供同批所有并发调用复用；缺失 `uid` 且接口要求登录时直接返回 `State::NeedSignin`。
- 验证码中间件：遵循 `hix` 验证协议，对声明 `captcha_token` 的接口检查 `ExtraKind::CaptchaAnswer` 或验证令牌，原子查删 `captcha_token` 表后放行，失败则返回 `State::Captcha` 与新题目。
- 真实 IP 与跨域：按可信代理开关依次解析 `CF-Connecting-IP`、`X-Real-IP`、`X-Forwarded-For` 与连接对端地址，支持带凭证的跨域配置。

## 验收标准

- 通过与 `@i18n.site/icode` 及 WebC `hix` 客户端的联调测试，覆盖并发合批、流式中断、写头屏障、批内 `uid` 单次查库复用与验证码重试。
- 通过 `workerd` 摇树打包检查，无 Node 专属内置模块泄漏。
