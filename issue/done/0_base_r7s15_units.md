# r7s15 计量单位与对账

[Workers](https://developers.cloudflare.com/workers/platform/pricing/) 按百万 CPU 毫秒报价。[D1](https://developers.cloudflare.com/d1/platform/pricing/) 和 [KV](https://developers.cloudflare.com/kv/platform/pricing/) 按 GB·月报价。[R2](https://developers.cloudflare.com/r2/pricing/) 采用 30 天每日峰值的平均值。公开报价没有说明底层计数器类型。本站计量实际占用时长，30 天只用作报价换算。

|对象|账本字段|控制台|报价|
|---|---|---|---|
|CPU|cpu_us，u128|毫秒|每百万毫秒为 10 亿微秒|
|当前容量|live_byte，u64|MB|不单独收费|
|存储积分|byte_day，u128|MB·天|每 GB·月为 300 亿字节·天|
|应收|amount_minor，u128|币种与小数位|单价为最小货币单位，u64|

1 MB 等于 100 万字节。1 GB 占用 12 小时产生 500 MB·天，即报价的 1/60。网络等待不计入 CPU，等待期间仍占用的存储继续计费。单次执行时限沿用计算组的毫秒配置，独立于累计量。

## 已实现

- 发布入口 Usage::from_cumulative 接收当月累计读数，源端保留高精度累计值。发布时只取完整微秒和字节·天。每个独立计数器每月尾差小于 1 微秒和 1 字节·天。禁止按请求或轮询差额逐条截断。
- 共享库先转换各用户读数，包含未归属项，再由 Usage::from_shares 检查同一时点、非空和溢出后相加。调用方负责提供完整且去重的清单。只收整库一次。
- [计价](../../site_db/src/bill/price.rs)先分离商和余数，再乘单价。CPU 和存储余数合并后按最小货币单位取最近整数，正好一半取偶数。整数溢出返回错误。展示浮点数不得用于结算。
- 原型重建布局。旧读数、单价和余额不能直接按新单位解释。

## 后续工作

归档范围是计量单位、发布接口与计价规则。引擎的持久采集和月界切段由 AnyDB 的 r7a4、r7a5、r7a6 跟踪。站点侧的[断流与跨月核对](../todo/0_base_r7s3_customer_usage.md)和[分时趋势](../todo/0_base_r7s7_reports.md)仍待接通。
