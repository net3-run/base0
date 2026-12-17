-- module: audit
-- Audit action dictionary table.
-- Maps short action names (e.g. sign_in, sign_out, bind_mail) to compact u64 IDs.
CREATE SEQUENCE IF NOT EXISTS audit_action_id_seq AS BIGINT;

CREATE TABLE IF NOT EXISTS audit_action (
  id u64 NOT NULL DEFAULT (nextval('audit_action_id_seq')::u64) PRIMARY KEY,
  val TEXT NOT NULL
);

ALTER SEQUENCE audit_action_id_seq OWNED BY audit_action.id;

-- Resolve action name to id via Index-Only Scan and enable PostgreSQL 19
-- atomic INSERT ... ON CONFLICT (val) DO SELECT RETURNING id.
CREATE UNIQUE INDEX IF NOT EXISTS audit_action_val_uidx
  ON audit_action (val)
  INCLUDE (id);

-- module: audit
-- Append-only user and operator audit log table.
-- Fixed-width u64 columns are placed before INET and variable-length BYTEA to minimize padding.
-- Use PostgreSQL 19 REPACK (CONCURRENTLY, ANALYZE) audit_log after bulk cold-data deletion.
CREATE SEQUENCE IF NOT EXISTS audit_log_id_seq AS BIGINT;

CREATE TABLE IF NOT EXISTS audit_log (
  id u64 NOT NULL DEFAULT (nextval('audit_log_id_seq')::u64) PRIMARY KEY,
  uid u64 NOT NULL DEFAULT 0::u64,
  device_id u64 NOT NULL DEFAULT 0::u64,
  action_id u64 NOT NULL,
  op_id u64 NOT NULL DEFAULT 0::u64,
  site_id u64 NOT NULL DEFAULT 0::u64,
  org_id u64 NOT NULL DEFAULT 0::u64,
  project_id u64 NOT NULL DEFAULT 0::u64,
  ts u64 NOT NULL DEFAULT (FLOOR(EXTRACT(EPOCH FROM now()))::BIGINT::u64),
  -- 1 identifies a generated command. The action dictionary stores the name once.
  dispatch u8 NOT NULL DEFAULT 0::u8,
  ip INET,
  val BYTEA NOT NULL DEFAULT ''::bytea
);

ALTER SEQUENCE audit_log_id_seq OWNED BY audit_log.id;

-- Ordered time-range lookup and oldest-first batched cold-data cleanup
-- (WHERE ts < $1 ORDER BY ts ASC, id ASC LIMIT $2) matching Valkey ZSet scan order.
CREATE INDEX IF NOT EXISTS audit_log_ts_idx
  ON audit_log (ts ASC, id ASC);

-- Primary audit query: paginated user activity timeline
-- (also supports filtering a specific user's logs by action_id after heap fetch).
CREATE INDEX IF NOT EXISTS audit_log_uid_ts_idx
  ON audit_log (uid, ts DESC, id DESC);

-- Site-wide monitoring by action type (e.g. recent failed sign-ins, password resets, or bans).
CREATE INDEX IF NOT EXISTS audit_log_action_ts_idx
  ON audit_log (action_id, ts DESC, id DESC);

-- Operator/admin audit trail; partial index excludes self-service rows (op_id = 0)
-- to keep index size and write amplification near zero.
CREATE INDEX IF NOT EXISTS audit_log_op_ts_idx
  ON audit_log (op_id, ts DESC, id DESC)
  WHERE op_id > 0;

-- Risk control: trace multi-account activity from a suspicious device;
-- partial index excludes backend jobs without a device (device_id = 0).
CREATE INDEX IF NOT EXISTS audit_log_device_ts_idx
  ON audit_log (device_id, ts DESC, id DESC)
  WHERE device_id > 0;

-- Risk control: exact client IP timeline lookup (ip = $1) and contiguous CIDR range scan
-- (ip >= host(network($1::inet))::inet AND ip <= host(broadcast($1::inet))::inet AND ip <<= $1::inet);
-- partial index excludes internal logs without IP.
CREATE INDEX IF NOT EXISTS audit_log_ip_ts_idx
  ON audit_log (ip, ts DESC, id DESC)
  WHERE ip IS NOT NULL;

-- module: fx
-- Currency identity and precision are permanent. Availability concerns new quotes only.
CREATE TABLE IF NOT EXISTS fx_currency (
  id u64 NOT NULL PRIMARY KEY,
  minor_digits u8 NOT NULL,
  enabled u8 NOT NULL DEFAULT 0::u8,
  code TEXT NOT NULL
);
CREATE UNIQUE INDEX IF NOT EXISTS fx_currency_code ON fx_currency (code);

-- module: fx
-- One unit of base buys rate_e12 / 10^12 units of quote. Never replace historical rates.
CREATE SEQUENCE IF NOT EXISTS fx_rate_id_seq AS BIGINT;
CREATE TABLE IF NOT EXISTS fx_rate (
  id u64 NOT NULL DEFAULT (nextval('fx_rate_id_seq')::u64) PRIMARY KEY,
  rate_e12 u128 NOT NULL,
  base_id u64 NOT NULL,
  quote_id u64 NOT NULL,
  valid_ms u64 NOT NULL,
  expires_ms u64 NOT NULL,
  source_ref TEXT NOT NULL
);
ALTER SEQUENCE fx_rate_id_seq OWNED BY fx_rate.id;
CREATE UNIQUE INDEX IF NOT EXISTS fx_pair_time ON fx_rate (base_id, quote_id, valid_ms DESC);

-- module: iam
-- Site-local administrator privilege table.
-- role: 1 = admin, 2 = super_admin (can manage admins).
-- Using uid directly as PRIMARY KEY eliminates redundant surrogate id + sequence + unique index;
-- fixed-width u64 columns precede 1-byte u8 to avoid tuple alignment padding.
-- Revoking an administrator physically deletes the row.
CREATE TABLE IF NOT EXISTS iam_admin (
  uid u64 NOT NULL PRIMARY KEY,
  op_id u64 NOT NULL DEFAULT 0::u64,
  ts u64 NOT NULL DEFAULT (FLOOR(EXTRACT(EPOCH FROM now()))::BIGINT::u64),
  role u8 NOT NULL DEFAULT 1::u8
);

-- List administrators by role (super_admin first, then ascending uid) via Index-Only Scan.
CREATE INDEX IF NOT EXISTS iam_admin_role_uid_idx
  ON iam_admin (role DESC, uid ASC)
  INCLUDE (op_id, ts);

-- module: iam
-- User-Agent dictionary table.
-- Stores deduplicated User-Agent strings keyed by a 128-bit unsigned hash
-- (e.g. XXH3-128 or BLAKE3-128), stored natively as u128.
-- The application should truncate overly long User-Agent headers (e.g. 1024 bytes)
-- before hashing and inserting.
CREATE SEQUENCE IF NOT EXISTS iam_agent_id_seq AS BIGINT;

-- 16-byte hash precedes 8-byte id to maximize heap tuple alignment packing.
CREATE TABLE IF NOT EXISTS iam_agent (
  hash u128 NOT NULL,
  id u64 NOT NULL DEFAULT (nextval('iam_agent_id_seq')::u64) PRIMARY KEY,
  val TEXT NOT NULL
);

ALTER SEQUENCE iam_agent_id_seq OWNED BY iam_agent.id;

-- Deduplicate User-Agent strings, support Index-Only Scan lookup by 128-bit hash,
-- and enable PostgreSQL 19 atomic INSERT ... ON CONFLICT (hash) DO SELECT RETURNING id.
CREATE UNIQUE INDEX IF NOT EXISTS iam_agent_hash_uidx
  ON iam_agent (hash)
  INCLUDE (id);

-- module: iam
-- Client device credential table.
-- Binds a 32-byte random device token to the latest observed User-Agent id.
CREATE SEQUENCE IF NOT EXISTS iam_device_id_seq AS BIGINT;

CREATE TABLE IF NOT EXISTS iam_device (
  id u64 NOT NULL DEFAULT (nextval('iam_device_id_seq')::u64) PRIMARY KEY,
  agent_id u64 NOT NULL,
  token BYTEA NOT NULL
);

ALTER SEQUENCE iam_device_id_seq OWNED BY iam_device.id;

-- Hot-path device authentication (SELECT id, agent_id FROM device WHERE token = $1)
-- via Index-Only Scan while enforcing unique 32-byte device tokens.
CREATE UNIQUE INDEX IF NOT EXISTS iam_device_token_uidx
  ON iam_device (token)
  INCLUDE (id, agent_id);

-- module: iam
-- Per-site email domain dictionary table for mail.
-- Application layer must normalize host names to lowercase before inserting or querying.
CREATE SEQUENCE IF NOT EXISTS iam_host_id_seq AS BIGINT;

CREATE TABLE IF NOT EXISTS iam_host (
  id u64 NOT NULL DEFAULT (nextval('iam_host_id_seq')::u64) PRIMARY KEY,
  val TEXT NOT NULL
);

ALTER SEQUENCE iam_host_id_seq OWNED BY iam_host.id;

-- Resolve normalized host string to id via Index-Only Scan and enable
-- PostgreSQL 19 atomic INSERT ... ON CONFLICT (val) DO SELECT RETURNING id.
CREATE UNIQUE INDEX IF NOT EXISTS iam_host_val_uidx
  ON iam_host (val)
  INCLUDE (id);

-- module: iam
-- Email address dictionary table split into host_id and local-part prefix.
-- Application layer must normalize prefix to lowercase before inserting or querying.
CREATE SEQUENCE IF NOT EXISTS iam_mail_id_seq AS BIGINT;

CREATE TABLE IF NOT EXISTS iam_mail (
  id u64 NOT NULL DEFAULT (nextval('iam_mail_id_seq')::u64) PRIMARY KEY,
  host_id u64 NOT NULL,
  prefix TEXT NOT NULL
);

ALTER SEQUENCE iam_mail_id_seq OWNED BY iam_mail.id;

-- Exact email lookup via Index-Only Scan, PG 19 atomic INSERT ... ON CONFLICT (host_id, prefix)
-- DO SELECT RETURNING id, B-Tree deduplication of popular email domains, and domain-wide lookup (WHERE host_id = $1).
CREATE UNIQUE INDEX IF NOT EXISTS iam_mail_host_prefix_uidx
  ON iam_mail (host_id, prefix)
  INCLUDE (id);

-- module: iam
-- Multi-account device session table (renamed "order" column to "ts").
-- ts > 0 marks an active signed-in session (largest ts is the current user on that device);
-- ts = 0 marks a signed-out session whose historical slot is retained.
CREATE SEQUENCE IF NOT EXISTS iam_signed_id_seq AS BIGINT;

CREATE TABLE IF NOT EXISTS iam_signed (
  id u64 NOT NULL DEFAULT (nextval('iam_signed_id_seq')::u64) PRIMARY KEY,
  device_id u64 NOT NULL,
  uid u64 NOT NULL,
  ts u64 NOT NULL DEFAULT (FLOOR(EXTRACT(EPOCH FROM now()))::BIGINT::u64)
);

ALTER SEQUENCE iam_signed_id_seq OWNED BY iam_signed.id;

-- Enforce one session slot per (device_id, uid) for sign-in/switch upsert,
-- targeted sign-out, and listing historical signed-out accounts on a device.
CREATE UNIQUE INDEX IF NOT EXISTS iam_signed_device_uid_uidx
  ON iam_signed (device_id, uid);

-- Hot-path auth lookup for the current active user (LIMIT 1) and full active account list
-- on a device via Index-Only Scan, excluding signed-out (ts = 0) rows.
CREATE INDEX IF NOT EXISTS iam_signed_active_device_idx
  ON iam_signed (device_id, ts DESC, id DESC)
  INCLUDE (uid)
  WHERE ts > 0;

-- Reverse lookup of a user's active devices ordered by ts DESC, id DESC without Sort
-- (WHERE uid = $1 AND ts > 0 ORDER BY ts DESC, id DESC) via Index-Only Scan.
CREATE INDEX IF NOT EXISTS iam_signed_active_uid_idx
  ON iam_signed (uid, ts DESC, id DESC)
  INCLUDE (device_id)
  WHERE ts > 0;

-- Ordered history scan of signed-out accounts on a device via Index-Only Scan
-- (WHERE device_id = $1 AND ts = 0 ORDER BY id DESC).
CREATE INDEX IF NOT EXISTS iam_signed_history_device_idx
  ON iam_signed (device_id, id DESC)
  INCLUDE (uid)
  WHERE ts = 0;

-- module: iam
-- Site-local user table (merged from uid and site_user).
-- Duplicate display names are allowed; id serves as the site-scoped uid.
CREATE SEQUENCE IF NOT EXISTS iam_uid_id_seq AS BIGINT;

CREATE TABLE IF NOT EXISTS iam_uid (
  id u64 NOT NULL DEFAULT (nextval('iam_uid_id_seq')::u64) PRIMARY KEY,
  name TEXT NOT NULL DEFAULT ''
) WITH (fillfactor = 90);

ALTER SEQUENCE iam_uid_id_seq OWNED BY iam_uid.id;

-- module: iam
-- Site-local user email binding table (renamed "order" column to "ts").
-- mail_id serves directly as PRIMARY KEY (enforcing one owner per email within the site
-- without a redundant surrogate id column, sequence, or unique index).
-- Largest ts is the user's current primary email; unbinding physically deletes the row.
CREATE TABLE IF NOT EXISTS iam_user_mail (
  mail_id u64 NOT NULL PRIMARY KEY,
  uid u64 NOT NULL,
  ts u64 NOT NULL DEFAULT (FLOOR(EXTRACT(EPOCH FROM now()))::BIGINT::u64)
);

-- Fetch current primary email (LIMIT 1) and all bound emails for a user
-- via Index-Only Scan.
CREATE INDEX IF NOT EXISTS iam_user_mail_uid_ts_idx
  ON iam_user_mail (uid, ts DESC, mail_id DESC);

-- module: mig
-- Schema migration log table inside each site database (and site_tpl).
-- scope: 0 = common site schema, 1 = site0 control-plane schema.
-- Fixed-width u64 columns precede u32 and u8 to avoid alignment padding.
CREATE SEQUENCE IF NOT EXISTS mig_id_seq AS BIGINT;

CREATE TABLE IF NOT EXISTS mig (
  id u64 NOT NULL DEFAULT (nextval('mig_id_seq')::u64) PRIMARY KEY,
  ts u64 NOT NULL DEFAULT (FLOOR(EXTRACT(EPOCH FROM now()))::BIGINT::u64),
  ver u32 NOT NULL,
  scope u8 NOT NULL DEFAULT 0::u8
);

ALTER SEQUENCE mig_id_seq OWNED BY mig.id;

-- Enforce unique migration version per scope and support fast MAX(ver) lookup.
CREATE UNIQUE INDEX IF NOT EXISTS mig_scope_ver_uidx
  ON mig (scope, ver DESC);

-- module: org
-- Request parameters are immutable. Only the owner can take over a pending request. A matching project binding means it completed.
CREATE SEQUENCE IF NOT EXISTS org_db_request_id_seq AS BIGINT;
CREATE TABLE IF NOT EXISTS org_db_request (
  id u64 NOT NULL DEFAULT (nextval('org_db_request_id_seq')::u64) PRIMARY KEY,
  project_id u64 NOT NULL,
  request_id u64 NOT NULL,
  member_id u64 NOT NULL,
  origin u64 NOT NULL,
  ref_set u8 NOT NULL,
  ref_id u64 NOT NULL,
  engine TEXT NOT NULL,
  name TEXT NOT NULL
);
ALTER SEQUENCE org_db_request_id_seq OWNED BY org_db_request.id;
CREATE UNIQUE INDEX IF NOT EXISTS org_db_request_key ON org_db_request (project_id, request_id);
CREATE UNIQUE INDEX IF NOT EXISTS org_db_request_name ON org_db_request (project_id, engine, name);

-- module: org
-- Revocation deletes the membership. Rejoining gets a fresh ID so old grants stay inert.
-- role: 1 member, 2 billing reader, 3 organization administrator.
CREATE SEQUENCE IF NOT EXISTS org_member_id_seq AS BIGINT;
CREATE TABLE IF NOT EXISTS org_member (
  id u64 NOT NULL DEFAULT (nextval('org_member_id_seq')::u64) PRIMARY KEY,
  org_id u64 NOT NULL,
  uid u64 NOT NULL,
  role u8 NOT NULL
);
ALTER SEQUENCE org_member_id_seq OWNED BY org_member.id;
CREATE UNIQUE INDEX IF NOT EXISTS org_member_key ON org_member (org_id, uid) INCLUDE (id, role);
CREATE INDEX IF NOT EXISTS org_member_uid ON org_member (uid, org_id);

-- module: org
-- The application and external customer key identify one organization per site.
-- creator_uid is audit history. Only owner_uid carries the implicit owner grant.
CREATE SEQUENCE IF NOT EXISTS org_id_seq AS BIGINT;
CREATE TABLE IF NOT EXISTS org (
  id u64 NOT NULL DEFAULT (nextval('org_id_seq')::u64) PRIMARY KEY,
  owner_uid u64 NOT NULL,
  creator_uid u64 NOT NULL,
  app TEXT NOT NULL,
  customer TEXT NOT NULL,
  name TEXT NOT NULL
);
ALTER SEQUENCE org_id_seq OWNED BY org.id;
CREATE UNIQUE INDEX IF NOT EXISTS org_customer ON org (app, customer);
CREATE INDEX IF NOT EXISTS org_owner ON org (owner_uid, id);

-- module: org
-- The empty string is reserved for the default project. NULL cap means unlimited, zero blocks.
CREATE SEQUENCE IF NOT EXISTS org_project_id_seq AS BIGINT;
CREATE TABLE IF NOT EXISTS org_project (
  id u64 NOT NULL DEFAULT (nextval('org_project_id_seq')::u64) PRIMARY KEY,
  org_id u64 NOT NULL,
  creator_uid u64 NOT NULL,
  cap_minor u64,
  name TEXT NOT NULL DEFAULT ''
);
ALTER SEQUENCE org_project_id_seq OWNED BY org_project.id;
CREATE UNIQUE INDEX IF NOT EXISTS org_project_name ON org_project (org_id, name) INCLUDE (id);
CREATE INDEX IF NOT EXISTS org_project_org ON org_project (org_id, id);

-- module: org
-- The origin identifies the authenticated feed. db_id must identify an immutable incarnation.
CREATE SEQUENCE IF NOT EXISTS org_project_db_id_seq AS BIGINT;
CREATE TABLE IF NOT EXISTS org_project_db (
  id u64 NOT NULL DEFAULT (nextval('org_project_db_id_seq')::u64) PRIMARY KEY,
  project_id u64 NOT NULL,
  -- Frozen payer and UTC billing start. Imported history follows an explicit manifest.
  org_id u64 NOT NULL,
  first_period u32 NOT NULL,
  origin u64 NOT NULL,
  db_id u64 NOT NULL,
  -- Imported resources have no local provisioning ticket.
  ticket_id u64,
  -- The initial reference is immutable. (0, 0) is absent, (1, 0) is a valid ID.
  ref_set u8 NOT NULL,
  ref_id u64 NOT NULL,
  engine TEXT NOT NULL
);
ALTER SEQUENCE org_project_db_id_seq OWNED BY org_project_db.id;
CREATE UNIQUE INDEX IF NOT EXISTS org_project_db_resource ON org_project_db (origin, engine, db_id) INCLUDE (project_id);
CREATE INDEX IF NOT EXISTS org_project_db_project ON org_project_db (project_id, id);
CREATE UNIQUE INDEX IF NOT EXISTS org_project_db_ticket ON org_project_db (ticket_id) INCLUDE (db_id);
CREATE INDEX IF NOT EXISTS org_project_db_payer ON org_project_db (org_id, id);

-- module: org
-- A grant requires a current membership of the same org.
-- role: 1 viewer, 2 developer, 3 project owner.
CREATE SEQUENCE IF NOT EXISTS org_project_member_id_seq AS BIGINT;
CREATE TABLE IF NOT EXISTS org_project_member (
  id u64 NOT NULL DEFAULT (nextval('org_project_member_id_seq')::u64) PRIMARY KEY,
  project_id u64 NOT NULL,
  member_id u64 NOT NULL,
  role u8 NOT NULL
);
ALTER SEQUENCE org_project_member_id_seq OWNED BY org_project_member.id;
CREATE UNIQUE INDEX IF NOT EXISTS org_project_member_key ON org_project_member (project_id, member_id) INCLUDE (role);
CREATE INDEX IF NOT EXISTS org_project_member_by_member ON org_project_member (member_id, project_id);

-- module: bill
-- Seller catalog. The merchant reference is an opaque configuration key, never a credential.
CREATE SEQUENCE IF NOT EXISTS bill_channel_id_seq AS BIGINT;
CREATE TABLE IF NOT EXISTS bill_channel (
  id u64 NOT NULL DEFAULT (nextval('bill_channel_id_seq')::u64) PRIMARY KEY,
  enabled u8 NOT NULL DEFAULT 0::u8,
  merchant_ref TEXT NOT NULL,
  label TEXT NOT NULL
);
ALTER SEQUENCE bill_channel_id_seq OWNED BY bill_channel.id;
CREATE UNIQUE INDEX IF NOT EXISTS bill_channel_ref ON bill_channel (merchant_ref);

-- module: bill
-- Disabled pairs remain available for historical reconciliation.
CREATE SEQUENCE IF NOT EXISTS bill_channel_currency_id_seq AS BIGINT;
CREATE TABLE IF NOT EXISTS bill_channel_currency (
  id u64 NOT NULL DEFAULT (nextval('bill_channel_currency_id_seq')::u64) PRIMARY KEY,
  channel_id u64 NOT NULL,
  enabled u8 NOT NULL,
  paid_code TEXT NOT NULL
);
ALTER SEQUENCE bill_channel_currency_id_seq OWNED BY bill_channel_currency.id;
CREATE UNIQUE INDEX IF NOT EXISTS bill_channel_currency_pair ON bill_channel_currency (channel_id, paid_code) INCLUDE (enabled);
CREATE INDEX IF NOT EXISTS bill_channel_currency_channel ON bill_channel_currency (channel_id, enabled, id);

-- module: bill
-- Money movements are immutable. A reversal references the original operation.
-- kind: 1 top-up, 2 hold, 3 release, 4 usage debit, 5 refund.
-- A top-up is posted only after settlement. The provider request uses the same op_key.
CREATE SEQUENCE IF NOT EXISTS bill_entry_id_seq AS BIGINT;
CREATE TABLE IF NOT EXISTS bill_entry (
  id u64 NOT NULL DEFAULT (nextval('bill_entry_id_seq')::u64) PRIMARY KEY,
  org_id u64 NOT NULL,
  amount_minor u128 NOT NULL,
  ts_ms u64 NOT NULL,
  ref_id u64 NOT NULL DEFAULT 0::u64,
  period u32 NOT NULL,
  kind u8 NOT NULL,
  -- Organization top-ups are unallocated. Project charges and their reversals retain the project.
  project_id u64,
  op_key TEXT NOT NULL
);
ALTER SEQUENCE bill_entry_id_seq OWNED BY bill_entry.id;
CREATE UNIQUE INDEX IF NOT EXISTS bill_entry_op ON bill_entry (org_id, op_key);
CREATE INDEX IF NOT EXISTS bill_entry_month ON bill_entry (org_id, period, id);
CREATE INDEX IF NOT EXISTS bill_entry_project ON bill_entry (org_id, period, project_id, id);

-- module: bill
-- An offer pins the current membership. Owner zero means approval is pending.
CREATE SEQUENCE IF NOT EXISTS bill_link_id_seq AS BIGINT;
CREATE TABLE IF NOT EXISTS bill_link (
  id u64 NOT NULL DEFAULT (nextval('bill_link_id_seq')::u64) PRIMARY KEY,
  org_id u64 NOT NULL,
  method_id u64 NOT NULL,
  uid u64 NOT NULL,
  member_id u64 NOT NULL,
  owner_uid u64 NOT NULL DEFAULT 0::u64,
  priority u32 NOT NULL DEFAULT 0::u32,
  currency TEXT NOT NULL,
  cap_minor u64 NOT NULL
);
ALTER SEQUENCE bill_link_id_seq OWNED BY bill_link.id;
CREATE UNIQUE INDEX IF NOT EXISTS bill_link_pair ON bill_link (org_id, method_id);
CREATE INDEX IF NOT EXISTS bill_link_method ON bill_link (method_id, id);
CREATE INDEX IF NOT EXISTS bill_link_order ON bill_link (org_id, priority, id);

-- module: bill
-- Channel IDs come from the trusted merchant configuration. One million ppm is 100%.
CREATE SEQUENCE IF NOT EXISTS bill_loss_id_seq AS BIGINT;
CREATE TABLE IF NOT EXISTS bill_loss (
  id u64 NOT NULL DEFAULT (nextval('bill_loss_id_seq')::u64) PRIMARY KEY,
  org_id u64 NOT NULL,
  channel_id u64 NOT NULL,
  loss_ppm u32 NOT NULL DEFAULT 0::u32,
  paid_code TEXT NOT NULL
);
ALTER SEQUENCE bill_loss_id_seq OWNED BY bill_loss.id;
CREATE UNIQUE INDEX IF NOT EXISTS bill_loss_pair ON bill_loss (org_id, channel_id, paid_code) INCLUDE (loss_ppm);

-- module: bill
-- Opaque vault handles only. Never store a card number, security code or processor secret.
CREATE SEQUENCE IF NOT EXISTS bill_method_id_seq AS BIGINT;
CREATE TABLE IF NOT EXISTS bill_method (
  id u64 NOT NULL DEFAULT (nextval('bill_method_id_seq')::u64) PRIMARY KEY,
  uid u64 NOT NULL,
  channel_id u64 NOT NULL,
  active u8 NOT NULL DEFAULT 1::u8,
  vault_ref TEXT NOT NULL,
  label TEXT NOT NULL
);
ALTER SEQUENCE bill_method_id_seq OWNED BY bill_method.id;
CREATE UNIQUE INDEX IF NOT EXISTS bill_method_ref ON bill_method (channel_id, vault_ref);
CREATE INDEX IF NOT EXISTS bill_method_user ON bill_method (uid, id);

-- module: bill
-- One policy per payer and UTC month. Missing policy denies admission.
-- Free service requires explicit CPU and storage allowances. Paid service has no monthly CPU ceiling.
-- A disabled cap has value zero. An enabled zero cap blocks new spending.
CREATE SEQUENCE IF NOT EXISTS bill_policy_id_seq AS BIGINT;
CREATE TABLE IF NOT EXISTS bill_policy (
  id u64 NOT NULL DEFAULT (nextval('bill_policy_id_seq')::u64) PRIMARY KEY,
  org_id u64 NOT NULL,
  cpu_million_ms_minor u64 NOT NULL,
  gb_month_minor u64 NOT NULL,
  auto_max_minor u64 NOT NULL DEFAULT 0::u64,
  period u32 NOT NULL,
  free u8 NOT NULL,
  free_cpu_us u128 NOT NULL,
  free_byte u64 NOT NULL,
  limited u8 NOT NULL DEFAULT 0::u8,
  cap_minor u64 NOT NULL DEFAULT 0::u64,
  as_of_ms u64 NOT NULL DEFAULT 0::u64,
  -- A new row at an old watermark is not part of the published inventory.
  binding_id u64 NOT NULL DEFAULT 0::u64,
  last_id u64 NOT NULL DEFAULT 0::u64,
  estimated_minor u128 NOT NULL DEFAULT 0::u128,
  currency_id u64 NOT NULL
);
ALTER SEQUENCE bill_policy_id_seq OWNED BY bill_policy.id;
CREATE UNIQUE INDEX IF NOT EXISTS bill_policy_month ON bill_policy (org_id, period);

-- module: bill
-- Product names are scoped by category and by the immutable monthly policy.
CREATE SEQUENCE IF NOT EXISTS bill_price_id_seq AS BIGINT;
CREATE TABLE IF NOT EXISTS bill_price (
  id u64 NOT NULL DEFAULT (nextval('bill_price_id_seq')::u64) PRIMARY KEY,
  policy_id u64 NOT NULL,
  -- 1 = database. Product names remain open to new engines.
  category u8 NOT NULL,
  product TEXT NOT NULL,
  cpu_million_ms_minor u64 NOT NULL,
  gb_month_minor u64 NOT NULL
);
ALTER SEQUENCE bill_price_id_seq OWNED BY bill_price.id;
CREATE UNIQUE INDEX IF NOT EXISTS bill_price_product ON bill_price (policy_id, category, product);

-- module: bill
-- Only changes consume a row. Lookup uses the last effective UTC month, even for late imports.
CREATE SEQUENCE IF NOT EXISTS bill_project_ref_id_seq AS BIGINT;
CREATE TABLE IF NOT EXISTS bill_project_ref (
  id u64 NOT NULL DEFAULT (nextval('bill_project_ref_id_seq')::u64) PRIMARY KEY,
  binding_id u64 NOT NULL,
  period u32 NOT NULL,
  ref_set u8 NOT NULL,
  ref_id u64 NOT NULL
);
ALTER SEQUENCE bill_project_ref_id_seq OWNED BY bill_project_ref.id;
CREATE UNIQUE INDEX IF NOT EXISTS bill_project_ref_month ON bill_project_ref (binding_id, period);

-- module: bill
-- Immutable proof supplied by a verified payment adapter. A receipt alone never credits a wallet.
CREATE SEQUENCE IF NOT EXISTS bill_receipt_id_seq AS BIGINT;
CREATE TABLE IF NOT EXISTS bill_receipt (
  id u64 NOT NULL DEFAULT (nextval('bill_receipt_id_seq')::u64) PRIMARY KEY,
  book_atom u128 NOT NULL,
  base_atom u128 NOT NULL,
  paid_minor u128 NOT NULL,
  loss_minor u128 NOT NULL,
  channel_id u64 NOT NULL,
  org_id u64 NOT NULL,
  paid_ms u64 NOT NULL,
  loss_ppm u32 NOT NULL,
  book_code TEXT NOT NULL,
  base_code TEXT NOT NULL,
  paid_code TEXT NOT NULL,
  quote_ref TEXT NOT NULL,
  payment_ref TEXT NOT NULL
);
ALTER SEQUENCE bill_receipt_id_seq OWNED BY bill_receipt.id;
CREATE UNIQUE INDEX IF NOT EXISTS bill_receipt_payment ON bill_receipt (payment_ref);
CREATE INDEX IF NOT EXISTS bill_receipt_org ON bill_receipt (org_id, id DESC);

-- module: bill
-- Attribution of a single database snapshot. User 0 denotes unattributed usage.
CREATE SEQUENCE IF NOT EXISTS bill_share_id_seq AS BIGINT;
CREATE TABLE IF NOT EXISTS bill_share (
  id u64 NOT NULL DEFAULT (nextval('bill_share_id_seq')::u64) PRIMARY KEY,
  usage_id u64 NOT NULL,
  as_of_ms u64 NOT NULL,
  pos u64 NOT NULL,
  user_id u64 NOT NULL,
  cpu_us u128 NOT NULL,
  live_byte u64 NOT NULL,
  byte_day u128 NOT NULL
);
ALTER SEQUENCE bill_share_id_seq OWNED BY bill_share.id;
CREATE UNIQUE INDEX IF NOT EXISTS bill_share_pos ON bill_share (usage_id, pos);
CREATE INDEX IF NOT EXISTS bill_share_page ON bill_share (usage_id, as_of_ms, pos);

-- module: bill
-- Only the trusted settlement job may freeze an entire UTC month.
CREATE SEQUENCE IF NOT EXISTS bill_statement_id_seq AS BIGINT;
CREATE TABLE IF NOT EXISTS bill_statement (
  id u64 NOT NULL DEFAULT (nextval('bill_statement_id_seq')::u64) PRIMARY KEY,
  org_id u64 NOT NULL,
  period u32 NOT NULL,
  policy_id u64 NOT NULL,
  end_ms u64 NOT NULL,
  last_id u64 NOT NULL,
  cpu_us u128 NOT NULL,
  live_byte u64 NOT NULL,
  byte_day u128 NOT NULL,
  amount_minor u128 NOT NULL,
  source_ref TEXT NOT NULL
);
ALTER SEQUENCE bill_statement_id_seq OWNED BY bill_statement.id;
CREATE UNIQUE INDEX IF NOT EXISTS bill_statement_month ON bill_statement (org_id, period);

-- module: bill
-- Each site is an independent seller. Origin IDs are scoped to this site.
CREATE SEQUENCE IF NOT EXISTS bill_usage_id_seq AS BIGINT;
CREATE TABLE IF NOT EXISTS bill_usage (
  id u64 NOT NULL DEFAULT (nextval('bill_usage_id_seq')::u64) PRIMARY KEY,
  cpu_us u128 NOT NULL,
  byte_day u128 NOT NULL,
  share_cnt u64 NOT NULL,
  project_id u64 NOT NULL,
  -- Freeze attribution independently of the resource identity and payer.
  ref_set u8 NOT NULL,
  ref_id u64 NOT NULL,
  origin u64 NOT NULL,
  db_id u64 NOT NULL,
  as_of_ms u64 NOT NULL,
  live_byte u64 NOT NULL,
  period u32 NOT NULL,
  engine TEXT NOT NULL,
  org_id u64 NOT NULL,
  label TEXT NOT NULL
);
ALTER SEQUENCE bill_usage_id_seq OWNED BY bill_usage.id;
CREATE UNIQUE INDEX IF NOT EXISTS bill_usage_resource ON bill_usage (period, origin, engine, db_id);
CREATE INDEX IF NOT EXISTS bill_usage_org ON bill_usage (period, org_id, id);
CREATE INDEX IF NOT EXISTS bill_usage_project ON bill_usage (period, project_id, org_id, id);

-- module: report
-- No account data, payment references or internal source identifiers.
CREATE SEQUENCE IF NOT EXISTS report_month_id_seq AS BIGINT;
CREATE TABLE IF NOT EXISTS report_month (
  id u64 NOT NULL DEFAULT (nextval('report_month_id_seq')::u64) PRIMARY KEY,
  period u32 NOT NULL,
  statement_id u64 NOT NULL,
  end_ms u64 NOT NULL,
  cpu_us u128 NOT NULL,
  live_byte u64 NOT NULL,
  byte_day u128 NOT NULL,
  amount_minor u128 NOT NULL,
  currency TEXT NOT NULL
);
ALTER SEQUENCE report_month_id_seq OWNED BY report_month.id;
CREATE UNIQUE INDEX IF NOT EXISTS report_month_period ON report_month (period);

-- module: report
-- Only the projection database uses these tables. A database is assigned once.
CREATE SEQUENCE IF NOT EXISTS report_owner_id_seq AS BIGINT;
CREATE TABLE IF NOT EXISTS report_owner (
  id u64 NOT NULL DEFAULT (nextval('report_owner_id_seq')::u64) PRIMARY KEY,
  slot u8 NOT NULL,
  site_id u64 NOT NULL,
  org_id u64 NOT NULL
);
ALTER SEQUENCE report_owner_id_seq OWNED BY report_owner.id;
CREATE UNIQUE INDEX IF NOT EXISTS report_owner_slot ON report_owner (slot);

