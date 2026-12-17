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
