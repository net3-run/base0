-- No account data, payment references or internal source identifiers.
CREATE SEQUENCE IF NOT EXISTS report_month_id_seq AS BIGINT;
CREATE TABLE IF NOT EXISTS report_month (
  id u64 NOT NULL DEFAULT (nextval('report_month_id_seq')::u64) PRIMARY KEY,
  period u32 NOT NULL,
  statement_id u64 NOT NULL,
  end_ms u64 NOT NULL,
  cpu_us u128 NOT NULL,
  live_byte u64 NOT NULL,
  byte_day u128 NOT NULL,
  amount_minor u128 NOT NULL,
  currency TEXT NOT NULL
);
ALTER SEQUENCE report_month_id_seq OWNED BY report_month.id;
CREATE UNIQUE INDEX IF NOT EXISTS report_month_period ON report_month (period);
