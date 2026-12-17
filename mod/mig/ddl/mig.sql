-- Schema migration log table inside each site database (and site_tpl).
-- scope: 0 = common site schema, 1 = site0 control-plane schema.
-- Fixed-width u64 columns precede u32 and u8 to avoid alignment padding.
CREATE SEQUENCE IF NOT EXISTS mig_id_seq AS BIGINT;

CREATE TABLE IF NOT EXISTS mig (
  id u64 NOT NULL DEFAULT (nextval('mig_id_seq')::u64) PRIMARY KEY,
  ts u64 NOT NULL DEFAULT (FLOOR(EXTRACT(EPOCH FROM now()))::BIGINT::u64),
  ver u32 NOT NULL,
  scope u8 NOT NULL DEFAULT 0::u8
);

ALTER SEQUENCE mig_id_seq OWNED BY mig.id;

-- Enforce unique migration version per scope and support fast MAX(ver) lookup.
CREATE UNIQUE INDEX IF NOT EXISTS mig_scope_ver_uidx
  ON mig (scope, ver DESC);
