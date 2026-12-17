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
