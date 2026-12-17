# r7s12 从用户操作核对表结构与查询

以下链接固定到本次审查的源码版本。身份服务和支付服务分别按调研时的 GitHub 星数排序。

- [Keycloak](https://github.com/keycloak/keycloak/blob/04f2453ff44ddd2fc3b6246e041301cb14af77d4/model/jpa/src/main/java/org/keycloak/models/jpa/entities/OrganizationEntity.java)（38,382 星）与[查询或归因代码](https://github.com/keycloak/keycloak/blob/04f2453ff44ddd2fc3b6246e041301cb14af77d4/model/jpa/src/main/java/org/keycloak/organization/jpa/JpaOrganizationProvider.java)。按域定位组织，再筛选成员。本站按站点隔离，成员关系使用独立编号，重新加入不能恢复旧授权。
- [Better Auth](https://github.com/better-auth/better-auth/blob/3c1bb70cfcf74694aa0c6f9efacb805f297cfcff/packages/better-auth/src/plugins/organization/schema.ts)（31,102 星）与[查询或归因代码](https://github.com/better-auth/better-auth/blob/3c1bb70cfcf74694aa0c6f9efacb805f297cfcff/packages/better-auth/src/plugins/organization/adapter.ts)。邀请与成员分表，成员查询限制组织。邀请页按状态和截止时间查，接受时才创建成员，重复接受返回原结果。
- [Logto](https://github.com/logto-io/logto/blob/7d0db86d9dac3e2ffe3cc5e0e9dcb2421ca40619/packages/schemas/tables/organization_user_relations.sql)（15,058 星）与[查询或归因代码](https://github.com/logto-io/logto/blob/7d0db86d9dac3e2ffe3cc5e0e9dcb2421ca40619/packages/core/src/queries/organization/user-relations.ts)。组织找用户、用户找组织走两个方向的索引。首页沿当前用户的组织列表分页，避免先读取整站成员。
- [Hyperswitch](https://github.com/juspay/hyperswitch/blob/4c82c70747678186ea472e2b7cddac4f00d5987c/crates/diesel_models/src/payment_intent.rs)（46,893 星）与[查询或归因代码](https://github.com/juspay/hyperswitch/blob/4c82c70747678186ea472e2b7cddac4f00d5987c/crates/diesel_models/src/query/payment_attempt.rs)。支付意图与尝试分离。一个应收单有多次尝试，按组织和订单查。明确失败才切换下一授权，结果未知时先查证。
- [Lago](https://github.com/getlago/lago/blob/2719083c5df41556355be56858d7d7cc845bd701/events-processor/models/subscriptions.go)（10,994 星）与[查询或归因代码](https://github.com/getlago/lago/blob/2719083c5df41556355be56858d7d7cc845bd701/events-processor/models/usage_attribution_types.go)。事件处理按组织、外部标识与时间匹配订阅。只参考事件处理器，本站按用量发生时的绑定归属，历史明细不跟随当前绑定变化。
- [Polar](https://github.com/polarsource/polar/blob/046e02a4a5983bd32e8e5e18622029d3b034ffb8/server/polar/models/order.py)（10,557 星）与[查询或归因代码](https://github.com/polarsource/polar/blob/046e02a4a5983bd32e8e5e18622029d3b034ffb8/server/polar/order/repository.py)。订单保留金额与币种，可按组织、客户和支付状态筛选。账单、支付尝试与到账分别查询，未到账不能显示为已支付。

## 调研结论对应的后续任务

- [成员与角色](../todo/0_base_r7s1_account_member.md)沿用组织与成员关系，成员页返回本次成员号和角色。待补邀请的过期、撤销、重复接受和移除后再加入测试。
- [用量导入](../todo/0_base_r7s3_customer_usage.md)按来源和资源核对。关联号允许重复，不能作为权限依据。共享库的用户明细只用于分账。
- [报表](../todo/0_base_r7s7_reports.md)在组织列表区别无数据、已计量零费用和已封账，历史账单保留当期币种。分页前撤销角色，下一页必须拒绝。
- [支付授权](../todo/0_base_r7s10_method.md)按组织保存顺序，同一付款方式可以授权多个组织。删除前查所有有效授权，绑定与删除并发也不能产生失效引用。
- [收款](../todo/0_base_r7s11_payment.md)用模拟渠道验证超时、重复通知和乱序回执。金额与币种一起核对。真实商户适配暂缓。

内部角色、动作、品类和币种引用使用数字。保留有语义的名称、外部交易号及凭证引用，不能对任意第三方字符串强制转整数。每项新增查询都要明确所属站点、调用人、稳定排序和游标，按相同用例验证两种后端。

## 开库与重试

[Cloudflare D1 创建数据库](https://developers.cloudflare.com/api/resources/d1/subresources/database/methods/create/)在账号范围创建资源，返回独立标识。本站先选组织和项目，使用稳定来源、引擎和库号查账，开库名称按[同项目、同引擎](../../mod/org/ddl/db_request.sql)去重。

[Stripe 幂等请求](https://docs.stripe.com/api/idempotent_requests)会校验重复请求的参数。本站将客户请求号限定在项目内，按持久票号恢复上游操作。重试仍须重新鉴权，防止离职成员拿旧请求换取登录。实现和验收见[开库任务](../ing/b9_provision.md)。

## 读数与账单

[Cloudflare D1](https://developers.cloudflare.com/d1/observability/metrics-analytics/)按数据库展示当前和历史指标，并提供程序查询。[Stripe](https://docs.stripe.com/billing/subscriptions/usage-based/recording-usage-api)异步处理计量事件，汇总可能延迟。本站以开库清单决定报表应显示哪些库，按累计读数和截至时间计价。新库缺少首份读数时显示待同步，见[按组织核账](../ing/b10_inventory.md)。
