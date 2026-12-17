-- Channel IDs come from the trusted merchant configuration. One million ppm is 100%.
CREATE SEQUENCE IF NOT EXISTS bill_loss_id_seq AS BIGINT;
CREATE TABLE IF NOT EXISTS bill_loss (
  id u64 NOT NULL DEFAULT (nextval('bill_loss_id_seq')::u64) PRIMARY KEY,
  org_id u64 NOT NULL,
  channel_id u64 NOT NULL,
  loss_ppm u32 NOT NULL DEFAULT 0::u32,
  paid_code TEXT NOT NULL
);
ALTER SEQUENCE bill_loss_id_seq OWNED BY bill_loss.id;
CREATE UNIQUE INDEX IF NOT EXISTS bill_loss_pair ON bill_loss (org_id, channel_id, paid_code) INCLUDE (loss_ppm);
