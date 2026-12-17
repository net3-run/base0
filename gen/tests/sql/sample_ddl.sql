CREATE SEQUENCE IF NOT EXISTS uid_id_seq AS BIGINT;
CREATE TABLE IF NOT EXISTS uid (
  id u64 NOT NULL DEFAULT (nextval('uid_id_seq')::u64) PRIMARY KEY,
  name TEXT NOT NULL DEFAULT ''
);
CREATE SEQUENCE IF NOT EXISTS signed_id_seq AS BIGINT;
CREATE TABLE IF NOT EXISTS signed (
  id u64 NOT NULL DEFAULT (nextval('signed_id_seq')::u64) PRIMARY KEY,
  device_id u64 NOT NULL,
  uid u64 NOT NULL,
  ts u64 NOT NULL DEFAULT 0::u64
);
CREATE UNIQUE INDEX IF NOT EXISTS signed_device_uid_uidx ON signed (device_id, uid);
CREATE INDEX IF NOT EXISTS signed_active_device_idx
  ON signed (device_id, ts DESC, id DESC)
  INCLUDE (uid)
  WHERE ts > 0;
