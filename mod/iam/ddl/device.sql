-- Client device credential table.
-- Binds a 32-byte random device token to the latest observed User-Agent id.
CREATE SEQUENCE IF NOT EXISTS iam_device_id_seq AS BIGINT;

CREATE TABLE IF NOT EXISTS iam_device (
  id u64 NOT NULL DEFAULT (nextval('iam_device_id_seq')::u64) PRIMARY KEY,
  agent_id u64 NOT NULL,
  token BYTEA NOT NULL
);

ALTER SEQUENCE iam_device_id_seq OWNED BY iam_device.id;

-- Hot-path device authentication (SELECT id, agent_id FROM device WHERE token = $1)
-- via Index-Only Scan while enforcing unique 32-byte device tokens.
CREATE UNIQUE INDEX IF NOT EXISTS iam_device_token_uidx
  ON iam_device (token)
  INCLUDE (id, agent_id);
