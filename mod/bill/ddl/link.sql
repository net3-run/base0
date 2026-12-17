-- An offer pins the current membership. Owner zero means approval is pending.
CREATE SEQUENCE IF NOT EXISTS bill_link_id_seq AS BIGINT;
CREATE TABLE IF NOT EXISTS bill_link (
  id u64 NOT NULL DEFAULT (nextval('bill_link_id_seq')::u64) PRIMARY KEY,
  org_id u64 NOT NULL,
  method_id u64 NOT NULL,
  uid u64 NOT NULL,
  member_id u64 NOT NULL,
  owner_uid u64 NOT NULL DEFAULT 0::u64,
  priority u32 NOT NULL DEFAULT 0::u32,
  currency TEXT NOT NULL,
  cap_minor u64 NOT NULL
);
ALTER SEQUENCE bill_link_id_seq OWNED BY bill_link.id;
CREATE UNIQUE INDEX IF NOT EXISTS bill_link_pair ON bill_link (org_id, method_id);
CREATE INDEX IF NOT EXISTS bill_link_method ON bill_link (method_id, id);
CREATE INDEX IF NOT EXISTS bill_link_order ON bill_link (org_id, priority, id);
