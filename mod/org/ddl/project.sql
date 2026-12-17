-- The empty string is reserved for the default project. NULL cap means unlimited, zero blocks.
CREATE SEQUENCE IF NOT EXISTS org_project_id_seq AS BIGINT;
CREATE TABLE IF NOT EXISTS org_project (
  id u64 NOT NULL DEFAULT (nextval('org_project_id_seq')::u64) PRIMARY KEY,
  org_id u64 NOT NULL,
  creator_uid u64 NOT NULL,
  cap_minor u64,
  name TEXT NOT NULL DEFAULT ''
);
ALTER SEQUENCE org_project_id_seq OWNED BY org_project.id;
CREATE UNIQUE INDEX IF NOT EXISTS org_project_name ON org_project (org_id, name) INCLUDE (id);
CREATE INDEX IF NOT EXISTS org_project_org ON org_project (org_id, id);
