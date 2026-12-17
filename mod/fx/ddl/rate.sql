-- One unit of base buys rate_e12 / 10^12 units of quote. Never replace historical rates.
CREATE SEQUENCE IF NOT EXISTS fx_rate_id_seq AS BIGINT;
CREATE TABLE IF NOT EXISTS fx_rate (
  id u64 NOT NULL DEFAULT (nextval('fx_rate_id_seq')::u64) PRIMARY KEY,
  rate_e12 u128 NOT NULL,
  base_id u64 NOT NULL,
  quote_id u64 NOT NULL,
  valid_ms u64 NOT NULL,
  expires_ms u64 NOT NULL,
  source_ref TEXT NOT NULL
);
ALTER SEQUENCE fx_rate_id_seq OWNED BY fx_rate.id;
CREATE UNIQUE INDEX IF NOT EXISTS fx_pair_time ON fx_rate (base_id, quote_id, valid_ms DESC);
