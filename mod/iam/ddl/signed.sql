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
