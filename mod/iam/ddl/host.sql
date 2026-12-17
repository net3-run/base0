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
