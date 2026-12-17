-- Only the trusted settlement job may freeze an entire UTC month.
CREATE SEQUENCE IF NOT EXISTS bill_statement_id_seq AS BIGINT;
CREATE TABLE IF NOT EXISTS bill_statement (
  id u64 NOT NULL DEFAULT (nextval('bill_statement_id_seq')::u64) PRIMARY KEY,
  org_id u64 NOT NULL,
  period u32 NOT NULL,
  policy_id u64 NOT NULL,
  end_ms u64 NOT NULL,
  last_id u64 NOT NULL,
  cpu_us u128 NOT NULL,
  live_byte u64 NOT NULL,
  byte_day u128 NOT NULL,
  amount_minor u128 NOT NULL,
  source_ref TEXT NOT NULL
);
ALTER SEQUENCE bill_statement_id_seq OWNED BY bill_statement.id;
CREATE UNIQUE INDEX IF NOT EXISTS bill_statement_month ON bill_statement (org_id, period);
