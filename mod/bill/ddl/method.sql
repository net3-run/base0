-- Opaque vault handles only. Never store a card number, security code or processor secret.
CREATE SEQUENCE IF NOT EXISTS bill_method_id_seq AS BIGINT;
CREATE TABLE IF NOT EXISTS bill_method (
  id u64 NOT NULL DEFAULT (nextval('bill_method_id_seq')::u64) PRIMARY KEY,
  uid u64 NOT NULL,
  channel_id u64 NOT NULL,
  active u8 NOT NULL DEFAULT 1::u8,
  vault_ref TEXT NOT NULL,
  label TEXT NOT NULL
);
ALTER SEQUENCE bill_method_id_seq OWNED BY bill_method.id;
CREATE UNIQUE INDEX IF NOT EXISTS bill_method_ref ON bill_method (channel_id, vault_ref);
CREATE INDEX IF NOT EXISTS bill_method_user ON bill_method (uid, id);
