# SQL 到 Valkey 编译器审查记录

本次以仓库的站点、控制面 SQL、编译器回归集与宽整数差分测试函数为范围。没有生产流量或生产基数统计。热点比例、行数和选择率均为可复现的实验输入。

## 访问路径与布局

- 身份、令牌及名称映射以主键或唯一键点查为主。主键放在 Hash 字段名，值中不重复存放。唯一 Hash 默认保存主键；当查询只读取主表主键外有限定长非空列（如 `device_by_token` 读取 `agent_id` 或 `site_user_get` 读取 `role`）时，将列内联至唯一哈希值末尾（`u:<idx>`），使点查由 `HGET + HGET` 降为单条 `HGET` 且更新覆盖列可直接原地 `HSET`。参考 [InnoDB 二级索引](https://dev.mysql.com/doc/refman/8.4/en/innodb-index-types.html) 和 [SQLite 覆盖索引](https://sqlite.org/queryplanner.html)。
- 活跃会话、历史会话和账号设备列表共用同一份主行。经全局 `PartitionUnion` 优化识别 `signed_active_device_idx`（`ts > 0`）与 `signed_history_device_idx`（`ts = 0`）对 `device_id` 的互补分区覆盖后，消除冗余全量索引 `i:signed_device_uid_uidx`，删除设备与登出直接合批操作活跃/历史两个有序索引与主表，从而减少存储空间与写入命令数。
- 有序成员先编码排序键，再确保主键可提取，最后存非空定长投影。头尾都无法定址的列留在主表。长度前缀用于行内变长列，有序变长键另作转义和终止编码。参考 [TiDB 数据映射](https://docs.pingcap.com/tidb/stable/tidb-computing/)、[TiKV 字节编码](https://github.com/tikv/tikv/blob/master/components/tikv_util/src/codec/bytes.rs)、[FoundationDB 元组格式](https://github.com/apple/foundationdb/blob/main/design/tuple.md) 和 [Record Layer 覆盖计划](https://foundationdb.github.io/fdb-record-layer/api/fdb-record-layer-core/com/apple/foundationdb/record/query/plan/plans/RecordQueryCoveringIndexPlan.html)。
- 时间线与分页查询支持 `ASC`/`DESC` 与 `NULLS FIRST`/`NULLS LAST`。固定等值列后裁剪已固定排序前缀，剩余排序方向全部相反可反扫，部分相反需额外排序。单列与元组上下界共用同一套区间合并与排他游标编码；`ZRANGE ... BYLEX LIMIT off cnt` 支持直接下推 `OFFSET` 与 `LIMIT`。参考 [PostgreSQL 19 联合索引](https://www.postgresql.org/docs/19/indexes-multicolumn.html)、[排序](https://www.postgresql.org/docs/19/indexes-ordering.html)、[RocksDB 前缀查找](https://github.com/meta/rocksdb/wiki/Prefix-Seek) 和 [迭代器边界](https://github.com/meta/rocksdb/wiki/Iterator)。
- 编译期优化依次完成常量折叠（整数溢出、三值逻辑与德摩根化简）、等价类传递与谓词下推，并裁剪未用的索引与覆盖列；单表 `OR` 条件拆分为多分支 `Union` 并按秩优先于全主键扫描，从而消除无需全表扫描时的 `pk:<table>` 维护；多候选过滤索引可通过 `AdaptiveScan` 在运行时基于探查成本选路。参考 [PostgreSQL indxpath.c](https://github.com/postgres/postgres/blob/master/src/backend/optimizer/path/indxpath.c)、[SQLite where.c](https://github.com/sqlite/sqlite/blob/master/src/where.c)、[规划统计信息](https://www.postgresql.org/docs/19/planner-stats.html) 和 [VLDB 2025 优化器回顾](https://www.vldb.org/pvldb/vol18/p5531-viktor.pdf)。

## 成本与上限

N 为索引总行数，M 为区间候选数，R 为结果数，K 为排序上限，B 为批次容量，I 为每行变化的索引数。以下假设固定键宽、常规 Hash 表和跳表编码。小对象使用紧凑编码时会有线性查找、移动或转换成本，可对照 [Valkey 内存优化说明](https://valkey.io/topics/memory-optimization/)、[Hash 源码](https://github.com/valkey-io/valkey/blob/9.0/src/t_hash.c) 和 [ZSet 源码](https://github.com/valkey-io/valkey/blob/9.0/src/t_zset.c)。

- 点查平均 O(1)，一条 `HGET` 或 `HEXISTS`。覆盖唯一索引仅需一条 `HGET`，未覆盖时至多再取一行。
- [ZRANGE BYLEX](https://valkey.io/commands/zrange/) 单次 O(log N + M)。索引顺序匹配、没有剩余过滤时将 `OFFSET` 与 `LIMIT` 一并下推至命令侧。全覆盖更新与删除直接在 Lua 局部字节片段中构造新旧索引成员与定长行数据，零 `HMGET` 回表并按 `CHUNK = 1000` 合批调用 `ZREM_M` / `ZADD_M` / `HDEL_M` / `HSET_M`。
- 多对一索引联接先取驱动页，缓存首次提取的非空覆盖外键并复用 `fks[i]` 避免重复切片解码，再以无空洞去重切片批量 [HMGET](https://valkey.io/commands/hmget/)。单变长目标表列直接通过 `hmget_raw_map` 跳过行表分配与解码；若外键可空或内表大量缺行，仍需完整检查关联键。
- `kv/lua` 与运行时优化：`inv4`/`inv8` 改用 `sbyte`/`schar` 字节级取反，`lex_next` 增加末字节小于 255 的单字节快路径；非覆盖批读取在字段支持固定偏移/尾部直切时使用 `hmget_raw` 压缩 `nil` 空洞并省略行表构造；单行 `PkGet`/`UniqueGet` `TABLE(...)` 查询直接返回 `{ { row } }`；索引维护通过滑动窗口公用子表达式提取 `_k1 .. _k2` 共享后缀，在 `PartialPred` 守卫内部省略重复非空检查，并在 `UPDATE` 中跨旧/新键复用未修改列编码，同时结合扫描索引与行过滤谓词静态折叠 `eval_old_partial_static`（删除死 `zk_*` 辅助函数）及批内 `claim_unique` 旧键释放；双参简单 `COALESCE(a, b)` 内联为 `(a or b)`，非空标量 CTE 省略冗余 `required(...)`；编译器侧以 `EmitCtx::with_ret` 替代上下文克隆，并以单遍 `pred_scope_check` 合并谓词自由列检查。
- 通用只读循环每页至多 `CHUNK = 1000` 个成员。有界 `ORDER BY` 先执行无碰撞嵌套表 `DISTINCT` 去重（若开启），再通过带前导非空无符号定宽键零反转快速拒入与延迟回表的最大堆保留前 K + OFFSET 项（堆插入 O(M log(K + 1))，末尾 `sort_vals` O(K log K) 后按 `OFFSET` 切片并按需延迟 `HMGET` 投影）。参考 [PostgreSQL 有界排序实现](https://github.com/postgres/postgres/blob/master/src/backend/utils/sort/tuplesort.c)。
- 无过滤全表 `count(*)` 使用单次 `HLEN` O(1)；精准区间计数用一次 [ZLEXCOUNT](https://valkey.io/commands/zlexcount/) O(log N)；`SUM` 在 `int_calc` 的 8/16 字节 `sunpack`/`spack` 展开快路径上无损累加。
- 插入和冲突更新按实际维护的索引数付费，批内唯一冲突检查同时跟踪部分唯一索引键迁出。多行更新与删除先完成全覆盖/半覆盖条件验证与冲突检测再合批提交；Valkey 函数无跨写 CTE 回滚，提交阶段命令错误仍可能产生部分写入。参见 [Valkey 事务边界](https://valkey.io/topics/transactions/) 和 [脚本接口](https://valkey.io/topics/lua-api/)。

## 暂未采用的结构

- [Bitmap](https://github.com/valkey-io/valkey/blob/9.0/src/bitops.c) 适合稠密整数域，直接以稀疏 u64 作偏移会浪费空间。[Set](https://github.com/valkey-io/valkey/blob/9.0/src/t_set.c) 可以求交，但不能直接保持时间与主键的复合顺序。[Quicklist](https://github.com/valkey-io/valkey/blob/9.0/src/quicklist.c) 支持两端访问，任意时间范围定位和修改中间元素仍需别的索引。
- [FSST](https://vldb.org/pvldb/vol13/p2649-boncz.pdf) 与 [OptFSST](https://vldb.org/2026/Workshops/VLDB-Workshops-2026/ADMS/ADMS26_4.pdf) 可用于评估较长字符串的压缩与随机访问，这里的热投影主要是定宽标识，未增加 Lua 字典开销。复杂物化聚合可参考 [DBSP 增量视图维护](https://mihaibudiu.github.io/work/budiu-vldb25.pdf)，尚未实现通用增量维护视图。

## 测量方法

在 Apple M2 Max 洁净主机环境（关闭其他后台 Docker 容器，避免端口与 CPU 争抢）上使用 Docker Linux arm64 和 Valkey 9.2.2，关闭持久化。站点主对比基线来自重构前保存的工作区函数库快照（44224 字节），对比当前产物 [site_db/src/kv_gen.lua](../../site_db/src/kv_gen.lua)（46493 字节，含新增的 `device_by_token` 覆盖布局、`PartitionUnion`、批处理与 `hmget_raw`、3VL、滑动窗口 CSE、多分支 `stop_var`、`top_put` 堆守卫及扩展运行时）；控制面快照 [kv/src/kv_gen.lua](../../kv/src/kv_gen.lua) 为 26586 字节。两份快照的 SHA-256 见[原始记录](result/valkey.jsonl)首行。

运行[基准脚本](valkey.py)在独立容器中对 64 与 4096 规模各交替跑五轮并取中位数；另对改造前后 `wide` 编译器产物、`device_by_token` / `device_set_agent` 与新增 SQL 特性单独在 Valkey 9.2.2 测量并输出到[扩展对比](result/extra.csv)。每批流水线最多 128 次 FCALL，以 INFO commandstats 差分统计服务端平均微秒与内部命令数；空间用 MEMORY USAGE SAMPLES 0 统计 `*:signed*`。

## 本次结果

- 4096 行站点主场景（见[逐项汇总](result/summary.csv)）：
  - 存储与写入：`signed_bytes` 由 1579240 降至 1281272 字节（-18.9%）；`insert` 由 15.020 降至 14.062 µs（-6.4%，内部命令 10.0 -> 9.0）；`log_insert` 由 14.299 降至 13.894 µs（-2.8%）。
  - 批量变更：同设备登出 3072 行（`update`）由 13979.0 降至 7042.0 µs（-49.6%，内部命令 37.0 -> 23.0）；`delete` 由 715.812 降至 541.688 µs（-24.3%）。
  - 点查、扫描与非覆盖联接：`unique` 由 1.241 降至 1.214 µs（-2.2%）；`first` 由 2.429 降至 2.319 µs（-4.5%）；`list` 由 3090.500 降至 2713.500 µs（-12.2%）；`mail_join` 由 82.740 降至 70.782 µs（-14.5%）；`join` 由 104.237 降至 80.585 µs（-22.7%）；`deep` 由 91.907 降至 74.862 µs（-18.5%）；`range` 由 86.237 降至 70.933 µs（-17.7%）；微基准单跳抖动：`pk` 1.435 -> 1.665 µs、`conflict` 13.821 -> 14.169 µs、`mix90` 3.546 -> 4.184 µs、`history` 696.500 -> 734.188 µs。
- 64 行高频操作（`summary.csv`）：`insert` 18.016 -> 14.219 µs（-21.1%）、`signed_bytes` 13608 -> 11512（-15.4%）、`list` -8.0%、`conflict` -7.0%、`mix90` -3.8%、`update` 339.0 -> 196.0 µs（-42.2%）、`history` -3.5%、`mail_join` 77.597 -> 63.235 µs（-18.5%）、`log_insert` -10.0%、`join` 56.385 -> 41.665 µs（-26.1%）、`deep` 51.282 -> 41.297 µs（-19.5%）、`range` 27.587 -> 24.558 µs（-11.0%）、`delete` 516.0 -> 372.0 µs（-27.9%）。
- 覆盖唯一索引、延迟回表与宽索引负载（见[扩展对比](result/extra.csv)）：
  - `device_by_token` 由 3.070 降至 2.189 µs（-28.7%，内部命令 2.0 -> 1.0）；`device_set_agent` 由 2.270 增至 2.732 µs（内部命令 2.0 -> 3.0，补齐 `u:device_token_uidx` 覆盖载荷维护以确保正确性）。
  - 4096 行 `wide` 负载下：`top_8` 由 3382.6 降至 1314.6 µs（-61.1%，内部命令 9.0 -> 5.0）；`wide_update` 由 12664.0 降至 9670.0 µs（-23.6%，内部命令 49.0 -> 29.0）；`wide_delete` 由 6585.0 降至 5960.0 µs（-9.5%，内部命令 33.0 -> 21.0）；`wide_insert` 由 6.220 降至 6.171 µs（-0.8%）；`count_4096` 由 1.706 降至 1.700 µs（-0.4%）。（主基准 `summary.csv` 同规模 `wide_update` 为 9877.0 µs、`wide_delete` 为 4902.0 µs、`top_8` 为 1328.2 µs。）
- 新增查询原语在 4096 行下表现稳定（`extra.csv`）：`wide_total`（`HLEN`）1.252 µs（1 条命令）、`wide_page_off` 10.627 µs（1 条命令）、`wide_in_grp` 2.327 µs（1 条命令）、`wide_or_union` 3.038 µs（2 条命令）、`wide_sum_grp` 2760.200 µs（5 条命令）、`wide_drop_checked` 9955.0 µs（21 条命令）。
- 原位字节提取微基准（Valkey 9.2.2，3072 成员）验证 `inv8_at`（`sbyte`/`schar`）耗时 1250 至 1332 µs，快于 `sunpack`/`spack` 方案（1374 至 1663 µs），因此保留并推广至 `inv4`/`inv8`。
