-- Revocation deletes the membership. Rejoining gets a fresh ID so old grants stay inert.
-- role: 1 member, 2 billing reader, 3 organization administrator.
CREATE SEQUENCE IF NOT EXISTS org_member_id_seq AS BIGINT;
CREATE TABLE IF NOT EXISTS org_member (
  id u64 NOT NULL DEFAULT (nextval('org_member_id_seq')::u64) PRIMARY KEY,
  org_id u64 NOT NULL,
  uid u64 NOT NULL,
  role u8 NOT NULL
);
ALTER SEQUENCE org_member_id_seq OWNED BY org_member.id;
CREATE UNIQUE INDEX IF NOT EXISTS org_member_key ON org_member (org_id, uid) INCLUDE (id, role);
CREATE INDEX IF NOT EXISTS org_member_uid ON org_member (uid, org_id);
