开发之前，先阅读 ./i18n/zh/arch.md 了解架构设计与开发流程，再阅读 ./skill/rust.md 的代码规范

PostgreSQL 统一使用 anydb_pgext。通过 ./docker/pg/pgext 相对软链接引用 ../../any/anydb/plugin/pgext（相对仓库根目录），建库扩展定义见 ./sql/ddl/ext.sql。

不做向下兼容。替换实现时删除旧代码，不保留旧镜像探测、回退或迁移逻辑。

开发之后

1. ./test.sh 测试
2. 开子代理，让它读取代码规范，审查，优化
3. 读 ./skill/doc.md ，修订文档

代码注释用英文
回复用中文

理解或定位代码，优先用 ./search.sh "<符号名或问题>"，而不是用 grep / find 或直接阅读文件(外面的仓库也是)
