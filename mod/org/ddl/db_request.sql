-- Request parameters are immutable. Only the owner can take over a pending request. A matching project binding means it completed.
CREATE SEQUENCE IF NOT EXISTS org_db_request_id_seq AS BIGINT;
CREATE TABLE IF NOT EXISTS org_db_request (
  id u64 NOT NULL DEFAULT (nextval('org_db_request_id_seq')::u64) PRIMARY KEY,
  project_id u64 NOT NULL,
  request_id u64 NOT NULL,
  member_id u64 NOT NULL,
  origin u64 NOT NULL,
  ref_set u8 NOT NULL,
  ref_id u64 NOT NULL,
  engine TEXT NOT NULL,
  name TEXT NOT NULL
);
ALTER SEQUENCE org_db_request_id_seq OWNED BY org_db_request.id;
CREATE UNIQUE INDEX IF NOT EXISTS org_db_request_key ON org_db_request (project_id, request_id);
CREATE UNIQUE INDEX IF NOT EXISTS org_db_request_name ON org_db_request (project_id, engine, name);
