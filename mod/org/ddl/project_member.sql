-- A grant requires a current membership of the same org.
-- role: 1 viewer, 2 developer, 3 project owner.
CREATE SEQUENCE IF NOT EXISTS org_project_member_id_seq AS BIGINT;
CREATE TABLE IF NOT EXISTS org_project_member (
  id u64 NOT NULL DEFAULT (nextval('org_project_member_id_seq')::u64) PRIMARY KEY,
  project_id u64 NOT NULL,
  member_id u64 NOT NULL,
  role u8 NOT NULL
);
ALTER SEQUENCE org_project_member_id_seq OWNED BY org_project_member.id;
CREATE UNIQUE INDEX IF NOT EXISTS org_project_member_key ON org_project_member (project_id, member_id) INCLUDE (role);
CREATE INDEX IF NOT EXISTS org_project_member_by_member ON org_project_member (member_id, project_id);
