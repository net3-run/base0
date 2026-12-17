-- Audit action dictionary table.
-- Maps short action names (e.g. sign_in, sign_out, bind_mail) to compact u64 IDs.
CREATE SEQUENCE IF NOT EXISTS audit_action_id_seq AS BIGINT;

CREATE TABLE IF NOT EXISTS audit_action (
  id u64 NOT NULL DEFAULT (nextval('audit_action_id_seq')::u64) PRIMARY KEY,
  val TEXT NOT NULL
);

ALTER SEQUENCE audit_action_id_seq OWNED BY audit_action.id;

-- Resolve action name to id via Index-Only Scan and enable PostgreSQL 19
-- atomic INSERT ... ON CONFLICT (val) DO SELECT RETURNING id.
CREATE UNIQUE INDEX IF NOT EXISTS audit_action_val_uidx
  ON audit_action (val)
  INCLUDE (id);
