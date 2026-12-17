# 重构待办与任务拆分

本轮彻底清理旧 Rust 服务端，将运行期整体迁移至 JS + WASM（支持 Cloudflare Workers、Bun 与 Node.js），Rust 仅保留 `gen/` SQL 编译器与 `wasm/captcha` 验证模块，数据库统一支持 PostgreSQL（含 `anydb_pgext`）与 Valkey + Lua。

## 依赖拓扑

- 底层基础并行启动：[SQL 编译器四目录与 JS 生成](01_gen_four_dir_and_js.md)、[验证码 WASM 封装](02_wasm_captcha.md)、[跨平台 hix 框架](03_pkg_hix_framework.md)。
- 底座 SQL 与业务包：[底座模块 SQL 重构](04_mod_base_sql.md) 依赖编译器四目录能力，完成后进入 [底座 JS 业务包](05_pkg_base.md)（同时依赖 `wasm/captcha` 与 `pkg/hix`）。
- 计费与平台能力：[计费模块 SQL 与 JS 包](06_mod_and_pkg_bill.md) 依赖底座模块与编译器；[AnyDB 平台管理 JS 包](07_pkg_anydb.md) 独立基于 `@3-/valkey` 与计费绑定契约开发。
- 全链路集成验收：[前端演示与双端联调验收](08_web_demo_and_e2e.md) 汇聚底座、计费、WASM 验证码与 S3 直传流程。

## 任务列表

- [01 SQL 编译器四目录与 JS 生成](01_gen_four_dir_and_js.md)
- [02 验证码 WASM 封装](02_wasm_captcha.md)
- [03 跨平台 hix 框架](03_pkg_hix_framework.md)
- [04 底座模块 SQL 重构](04_mod_base_sql.md)
- [05 底座 JS 业务包](05_pkg_base.md)
- [06 计费模块 SQL 与 JS 包](06_mod_and_pkg_bill.md)
- [07 AnyDB 平台管理 JS 包](07_pkg_anydb.md)
- [08 前端演示与双端联调验收](08_web_demo_and_e2e.md)
