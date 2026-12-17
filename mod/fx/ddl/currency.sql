-- Currency identity and precision are permanent. Availability concerns new quotes only.
CREATE TABLE IF NOT EXISTS fx_currency (
  id u64 NOT NULL PRIMARY KEY,
  minor_digits u8 NOT NULL,
  enabled u8 NOT NULL DEFAULT 0::u8,
  code TEXT NOT NULL
);
CREATE UNIQUE INDEX IF NOT EXISTS fx_currency_code ON fx_currency (code);
