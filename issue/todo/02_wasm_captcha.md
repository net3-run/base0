# 验证码 WASM 封装

在 `wasm/captcha/` 下基于 `/Users/z/i18n/rs/captcha_verify` 构建纯 Rust 到 WASM 的绑定包，供 Cloudflare Workers、Bun 与 Node.js 生成 WebP 验证图并校验点击坐标。

## 范围与目标

- 接口封装：暴露初始化盐值与配置的构造入口、挑战生成函数（输出 `seed`、宽高及各轮 WebP 图像与 SVG 提示字节）和无状态坐标校验函数（根据盐值、`seed` 与提交坐标推导并比对）。
- 零浏览器/文件系统依赖：确保编译产物目标兼容 `wasm32-unknown-unknown` 与 Cloudflare Workers `WebAssembly.Module` 静态导入规范，同时提供 Bun/Node 统一加载入口。
- 编码对接：优先采用 `icode` 字节流在 JS 与 WASM 线性内存间传递挑战结构与提示数据，减少跨界序列化开销。

## 验收标准

- 在 Bun 与模拟 Worker 环境中验证图标点击与轨迹点击两类题型的生成、渲染 WebP 字节校验与正误坐标核验。
- 产物体积与加载耗时满足 Cloudflare Workers 单请求执行限制。
