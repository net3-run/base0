-- One policy per payer and UTC month. Missing policy denies admission.
-- Free service requires explicit CPU and storage allowances. Paid service has no monthly CPU ceiling.
-- A disabled cap has value zero. An enabled zero cap blocks new spending.
CREATE SEQUENCE IF NOT EXISTS bill_policy_id_seq AS BIGINT;
CREATE TABLE IF NOT EXISTS bill_policy (
  id u64 NOT NULL DEFAULT (nextval('bill_policy_id_seq')::u64) PRIMARY KEY,
  org_id u64 NOT NULL,
  cpu_million_ms_minor u64 NOT NULL,
  gb_month_minor u64 NOT NULL,
  auto_max_minor u64 NOT NULL DEFAULT 0::u64,
  period u32 NOT NULL,
  free u8 NOT NULL,
  free_cpu_us u128 NOT NULL,
  free_byte u64 NOT NULL,
  limited u8 NOT NULL DEFAULT 0::u8,
  cap_minor u64 NOT NULL DEFAULT 0::u64,
  as_of_ms u64 NOT NULL DEFAULT 0::u64,
  -- A new row at an old watermark is not part of the published inventory.
  binding_id u64 NOT NULL DEFAULT 0::u64,
  last_id u64 NOT NULL DEFAULT 0::u64,
  estimated_minor u128 NOT NULL DEFAULT 0::u128,
  currency_id u64 NOT NULL
);
ALTER SEQUENCE bill_policy_id_seq OWNED BY bill_policy.id;
CREATE UNIQUE INDEX IF NOT EXISTS bill_policy_month ON bill_policy (org_id, period);
