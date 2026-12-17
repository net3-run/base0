-- Only the projection database uses these tables. A database is assigned once.
CREATE SEQUENCE IF NOT EXISTS report_owner_id_seq AS BIGINT;
CREATE TABLE IF NOT EXISTS report_owner (
  id u64 NOT NULL DEFAULT (nextval('report_owner_id_seq')::u64) PRIMARY KEY,
  slot u8 NOT NULL,
  site_id u64 NOT NULL,
  org_id u64 NOT NULL
);
ALTER SEQUENCE report_owner_id_seq OWNED BY report_owner.id;
CREATE UNIQUE INDEX IF NOT EXISTS report_owner_slot ON report_owner (slot);
