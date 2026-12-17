# base0 Architecture Design and Development Process

`base0` is the foundation for multi-site applications, comprising two model sets: the platform control plane `base0` and the site data plane `site_db`. The system uses PostgreSQL 19 SQL as the sole source of definition, compiled by `base0_gen` into Rust SQL constants and Valkey-side Lua scripts, maintaining consistent semantics across both PostgreSQL and Valkey storage backends.

## Module Layering

- Application interface layer: `base0` (`pg` / `kv` / `full`) and `site_db` (`pg` / `kv` / `full`).
- Storage implementation layer: PostgreSQL side `base0_pg` / `site_db_pg` (built on `base0_sql` and `hipg`); Valkey side `base0_kv` / `site_db_kv` (built on `hivk` and `kv_gen.lua`).
- Abstraction and runtime layer: `base0_trait` (models and traits), `site_router` (host routing for `pg` / `kv` / `full` and per-site LRU cache), `base0_sql` (`sql/` artifacts).
- Compile-time code generation: `base0_gen` compiles `sql/ddl/*` and `sql/fn/*` into `sql/src/lib.rs` and each `*_kv/src/kv_gen.{lua,rs}`.

Workspace crate responsibilities are as follows:

- `base0_gen`: Parses table-creation and function definitions in `sql/`, generating Rust SQL modules for PostgreSQL and Lua/Rust bindings for Valkey.
- `base0_sql` (located in `sql/`): Stores generated CREATE TABLE statements, upgrade scripts, and function constants for reference by tests and both backend implementations.
- `base0_trait`: Defines data models and storage Trait interfaces for the control plane and data plane.
- `base0_pg` / `site_db_pg`: PostgreSQL backend implementation that executes native SQL on top of `hipg` (`Conn`, `pgext`, `quote`).
- `base0_kv` / `site_db_kv`: Valkey backend implementation built directly on `hivk` (`FuncClient`, `OptRow`, `hivk::bin`) and the generated `kv_gen.lua` / `kv_gen.rs`.
- `base0` / `site_db`: Facade crates that compile a single or dual backend on demand via the `pg`, `kv`, and `full` features.
- `site_router`: In multi-site scenarios for PostgreSQL (`SiteRouter`) and Valkey (`KvSiteRouter`), resolves sites by hostname and maintains LRU caches of per-site connections.

## Core Design Highlights

### Single SQL Source of Truth and Compile-Time Code Generation

Data structures and query functions are uniformly authored under `sql/ddl/` and `sql/fn/`:

- Site data plane: `sql/ddl/site/` and `sql/fn/site/<domain>/<op>.sql` (corresponding to `site_db_kv`).
- Platform control plane: `sql/ddl/site0/` and `sql/fn/site0/<domain>/<op>.sql` (corresponding to `base0_kv`).
- Extensions and migrations: `sql/ddl/ext.sql` and `sql/up/`.

Run `cargo run -q -p base0_gen` (or the `pg` / `kv` subcommand) to generate the following artifacts:

- `sql/src/lib.rs`
- `site_db_kv/src/kv_gen.lua` and `site_db_kv/src/kv_gen.rs`
- `kv/src/kv_gen.lua` and `kv/src/kv_gen.rs`

### Valkey Compiler and Static Optimization

When compiling SQL into Valkey + Lua, `base0_gen` performs static analysis and code simplification:

- Binary encoding and row packing: Primary tables are stored in `t:<table>` Hashes with primary keys as 8-byte big-endian Hash field names; fixed-length non-nullable columns are packed at fixed offsets in the record header, while variable-length and nullable columns are appended sequentially thereafter.
- Compile-time index validation: Scans query and sort access paths within functions to verify that matching indexes are declared in `sql/ddl/`; missing indexes cause a direct error at the generation stage.
- Index key mapping and delta maintenance: Unique indexes are mapped to `u:<idx>`, and ordinary secondary indexes to `i:<idx>` ordered sets or auxiliary structures; on record updates, the corresponding index entry is maintained only when the indexed column or partial index predicate actually changes.
- Dead table and dead index elimination: Performs reachability analysis based on the actual read/write set in `sql/fn/` to skip unreferenced auxiliary tables and ZSet maintenance code.
- On-demand DAG runtime and standalone script output: `lua_rt` organizes Lua helper functions into a directed acyclic graph with on-demand dependencies, generating only the runtime functions actually used; each table declares a single local table `T_<table>` with attached table-level methods to control the number of top-level local variables; scripts are output to standalone `.lua` files and imported by `kv_gen.rs` via `include_str!("kv_gen.lua")`.
- Transaction and concurrency semantics alignment: `sql/fn/` permits `pg_catalog.pg_advisory_xact_lock(...)` as a leading concurrency-control statement (transaction-level mutual exclusion on the PostgreSQL side; automatically ignored on the Valkey side due to Lua atomic execution), combined with `hivk::FuncClient` single-core single-flight load gating and `pipe_raw` / `pipe_exec` pipelines to reduce network round-trips and concurrent loading overhead.

### Dual-Backend Isolation and Stateless Multi-Node High Availability

- Facade feature isolation: `base0`, `site_db`, and `site_router` isolate dependencies via the `pg`, `kv`, and `full` features; enabling only a single backend does not pull in the other storage driver. The `peer`, `tls`, `uri`, and `dns` features can be layered on to enable multi-node high availability and transport capabilities.
- Multi-site isolation: On the PostgreSQL side, each site is assigned a dedicated database and a primary role `site$<id>` (the root database defaults to `site$0`); connections are routed and cached by hostname via `site_router::SiteRouter` (single-node) or `site_router::PeerSiteRouter` (multi-peer-node high availability). On the Valkey / AnyDB side, isolation is enforced through the `db=0` control plane, each site's `db=N` logical database, and its ACLs (supports `unlimited_db()` to lift the 1024 logical database limit); connections are routed and reused by hostname via `site_router::KvSiteRouter`.
- AnyDB stateless peer-node high availability: Multiple peer nodes in the compute layer share the underlying distributed storage and are stateless with respect to one another. After enabling the `peer` feature, client handles with weighted load balancing, exponential backoff, and single-flight automatic failover can be built using `base0_pg::Conf::from_pg` (combined with `hipg::Conf`'s multi-host `host` / `priority` / `cooldown` / `target_session`) and `base0_kv::Conf::from_vk` (combined with `hivk::Conf`'s multi-address `addr` / `peer` / `balance` / `cooldown`).

## Development Workflow

From modifying SQL to completing dual-backend delivery, follow the steps below:

1. Read the Standards First
   Before starting development, read `./skill/rust.md` to understand the coding standards; to locate existing symbols, prefer `./search.sh "<symbol_name_or_issue>"`.

2. Design Tables, Indexes, and Upgrade Scripts
   Define table structures, primary keys, unique constraints, and indexes required for queries in `sql/ddl/site/` or `sql/ddl/site0/`; when modifying existing schema, add corresponding upgrade scripts to `sql/up/`.

3. Write Single-Statement SQL Functions
   Write database functions in `sql/fn/site/<domain>/<op>.sql` or `sql/fn/site0/<domain>/<op>.sql`, ensuring that access paths can hit the declared indexes.

4. Run Code Generation
   Run `cargo run -q -p base0_gen` (when `sql/` or `gen/` is modified, `.husky/pre-commit` will automatically execute and stage the generated artifacts during commit) to update `sql/src/lib.rs` and `*_kv/src/kv_gen.{lua,rs}`. If a missing-index error is triggered, go back to step 2 and add the index.

5. Complete Traits, Dual-Backend Implementations, and Facade Exports
   Add model definitions and method signatures to `base0_trait` as needed, and complete the implementations and exports in `*_pg`, `*_kv`, and the `base0` / `site_db` facades; the `kv` side directly calls the Lua functions generated by `kv_gen`.

6. Static Checks, Tests, and Doc Synchronization
   - Code lint: `./sh/clippy.sh`
   - Unit tests: `./test.sh`
   - Integration and dual-backend consistency tests: `./test.pg.sh`, `./test.vk.sh`, `./test.diff.sh`
   - Review and documentation: upon completion, review the code against `./skill/rust.md` and revise the relevant documentation according to `./skill/doc.md`.
