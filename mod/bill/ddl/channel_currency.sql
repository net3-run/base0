-- Disabled pairs remain available for historical reconciliation.
CREATE SEQUENCE IF NOT EXISTS bill_channel_currency_id_seq AS BIGINT;
CREATE TABLE IF NOT EXISTS bill_channel_currency (
  id u64 NOT NULL DEFAULT (nextval('bill_channel_currency_id_seq')::u64) PRIMARY KEY,
  channel_id u64 NOT NULL,
  enabled u8 NOT NULL,
  paid_code TEXT NOT NULL
);
ALTER SEQUENCE bill_channel_currency_id_seq OWNED BY bill_channel_currency.id;
CREATE UNIQUE INDEX IF NOT EXISTS bill_channel_currency_pair ON bill_channel_currency (channel_id, paid_code) INCLUDE (enabled);
CREATE INDEX IF NOT EXISTS bill_channel_currency_channel ON bill_channel_currency (channel_id, enabled, id);
