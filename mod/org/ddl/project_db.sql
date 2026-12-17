-- The origin identifies the authenticated feed. db_id must identify an immutable incarnation.
CREATE SEQUENCE IF NOT EXISTS org_project_db_id_seq AS BIGINT;
CREATE TABLE IF NOT EXISTS org_project_db (
  id u64 NOT NULL DEFAULT (nextval('org_project_db_id_seq')::u64) PRIMARY KEY,
  project_id u64 NOT NULL,
  -- Frozen payer and UTC billing start. Imported history follows an explicit manifest.
  org_id u64 NOT NULL,
  first_period u32 NOT NULL,
  origin u64 NOT NULL,
  db_id u64 NOT NULL,
  -- Imported resources have no local provisioning ticket.
  ticket_id u64,
  -- The initial reference is immutable. (0, 0) is absent, (1, 0) is a valid ID.
  ref_set u8 NOT NULL,
  ref_id u64 NOT NULL,
  engine TEXT NOT NULL
);
ALTER SEQUENCE org_project_db_id_seq OWNED BY org_project_db.id;
CREATE UNIQUE INDEX IF NOT EXISTS org_project_db_resource ON org_project_db (origin, engine, db_id) INCLUDE (project_id);
CREATE INDEX IF NOT EXISTS org_project_db_project ON org_project_db (project_id, id);
CREATE UNIQUE INDEX IF NOT EXISTS org_project_db_ticket ON org_project_db (ticket_id) INCLUDE (db_id);
CREATE INDEX IF NOT EXISTS org_project_db_payer ON org_project_db (org_id, id);
