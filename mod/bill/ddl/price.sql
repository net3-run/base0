-- Product names are scoped by category and by the immutable monthly policy.
CREATE SEQUENCE IF NOT EXISTS bill_price_id_seq AS BIGINT;
CREATE TABLE IF NOT EXISTS bill_price (
  id u64 NOT NULL DEFAULT (nextval('bill_price_id_seq')::u64) PRIMARY KEY,
  policy_id u64 NOT NULL,
  -- 1 = database. Product names remain open to new engines.
  category u8 NOT NULL,
  product TEXT NOT NULL,
  cpu_million_ms_minor u64 NOT NULL,
  gb_month_minor u64 NOT NULL
);
ALTER SEQUENCE bill_price_id_seq OWNED BY bill_price.id;
CREATE UNIQUE INDEX IF NOT EXISTS bill_price_product ON bill_price (policy_id, category, product);
