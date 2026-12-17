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
