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
