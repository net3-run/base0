-- Site-local user table (merged from uid and site_user).
-- Duplicate display names are allowed; id serves as the site-scoped uid.
CREATE SEQUENCE IF NOT EXISTS iam_uid_id_seq AS BIGINT;

CREATE TABLE IF NOT EXISTS iam_uid (
  id u64 NOT NULL DEFAULT (nextval('iam_uid_id_seq')::u64) PRIMARY KEY,
  name TEXT NOT NULL DEFAULT ''
) WITH (fillfactor = 90);

ALTER SEQUENCE iam_uid_id_seq OWNED BY iam_uid.id;
