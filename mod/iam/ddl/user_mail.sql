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
