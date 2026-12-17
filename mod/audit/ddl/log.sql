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
