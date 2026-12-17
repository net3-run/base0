-- Immutable proof supplied by a verified payment adapter. A receipt alone never credits a wallet.
CREATE SEQUENCE IF NOT EXISTS bill_receipt_id_seq AS BIGINT;
CREATE TABLE IF NOT EXISTS bill_receipt (
  id u64 NOT NULL DEFAULT (nextval('bill_receipt_id_seq')::u64) PRIMARY KEY,
  book_atom u128 NOT NULL,
  base_atom u128 NOT NULL,
  paid_minor u128 NOT NULL,
  loss_minor u128 NOT NULL,
  channel_id u64 NOT NULL,
  org_id u64 NOT NULL,
  paid_ms u64 NOT NULL,
  loss_ppm u32 NOT NULL,
  book_code TEXT NOT NULL,
  base_code TEXT NOT NULL,
  paid_code TEXT NOT NULL,
  quote_ref TEXT NOT NULL,
  payment_ref TEXT NOT NULL
);
ALTER SEQUENCE bill_receipt_id_seq OWNED BY bill_receipt.id;
CREATE UNIQUE INDEX IF NOT EXISTS bill_receipt_payment ON bill_receipt (payment_ref);
CREATE INDEX IF NOT EXISTS bill_receipt_org ON bill_receipt (org_id, id DESC);
