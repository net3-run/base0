-- Seller catalog. The merchant reference is an opaque configuration key, never a credential.
CREATE SEQUENCE IF NOT EXISTS bill_channel_id_seq AS BIGINT;
CREATE TABLE IF NOT EXISTS bill_channel (
  id u64 NOT NULL DEFAULT (nextval('bill_channel_id_seq')::u64) PRIMARY KEY,
  enabled u8 NOT NULL DEFAULT 0::u8,
  merchant_ref TEXT NOT NULL,
  label TEXT NOT NULL
);
ALTER SEQUENCE bill_channel_id_seq OWNED BY bill_channel.id;
CREATE UNIQUE INDEX IF NOT EXISTS bill_channel_ref ON bill_channel (merchant_ref);
