-- Stable internal IDs. Repeated installation preserves each site's enabled currencies.
CREATE OR REPLACE FUNCTION fx_currency_seed()
RETURNS void
LANGUAGE sql
AS $$
  WITH c0 AS (
    INSERT INTO public.fx_currency (id, code, minor_digits, enabled)
    VALUES (1::u64, 'USD', 2::u8, 1::u8)
    ON CONFLICT (id) DO NOTHING RETURNING id
  ),
  c1 AS (
    INSERT INTO public.fx_currency (id, code, minor_digits, enabled)
    VALUES (2::u64, 'CNY', 2::u8, 0::u8)
    ON CONFLICT (id) DO NOTHING RETURNING id
  ),
  c2 AS (
    INSERT INTO public.fx_currency (id, code, minor_digits, enabled)
    VALUES (3::u64, 'EUR', 2::u8, 0::u8)
    ON CONFLICT (id) DO NOTHING RETURNING id
  ),
  c3 AS (
    INSERT INTO public.fx_currency (id, code, minor_digits, enabled)
    VALUES (4::u64, 'GBP', 2::u8, 0::u8)
    ON CONFLICT (id) DO NOTHING RETURNING id
  ),
  c4 AS (
    INSERT INTO public.fx_currency (id, code, minor_digits, enabled)
    VALUES (5::u64, 'JPY', 0::u8, 0::u8)
    ON CONFLICT (id) DO NOTHING RETURNING id
  ),
  c5 AS (
    INSERT INTO public.fx_currency (id, code, minor_digits, enabled)
    VALUES (6::u64, 'HKD', 2::u8, 0::u8)
    ON CONFLICT (id) DO NOTHING RETURNING id
  ),
  c6 AS (
    INSERT INTO public.fx_currency (id, code, minor_digits, enabled)
    VALUES (7::u64, 'SGD', 2::u8, 0::u8)
    ON CONFLICT (id) DO NOTHING RETURNING id
  ),
  c7 AS (
    INSERT INTO public.fx_currency (id, code, minor_digits, enabled)
    VALUES (8::u64, 'CAD', 2::u8, 0::u8)
    ON CONFLICT (id) DO NOTHING RETURNING id
  ),
  c8 AS (
    INSERT INTO public.fx_currency (id, code, minor_digits, enabled)
    VALUES (9::u64, 'AUD', 2::u8, 0::u8)
    ON CONFLICT (id) DO NOTHING RETURNING id
  ),
  c9 AS (
    INSERT INTO public.fx_currency (id, code, minor_digits, enabled)
    VALUES (10::u64, 'CHF', 2::u8, 0::u8)
    ON CONFLICT (id) DO NOTHING RETURNING id
  ),
  c10 AS (
    INSERT INTO public.fx_currency (id, code, minor_digits, enabled)
    VALUES (11::u64, 'KRW', 0::u8, 0::u8)
    ON CONFLICT (id) DO NOTHING RETURNING id
  )
  INSERT INTO public.fx_currency (id, code, minor_digits, enabled)
    VALUES (12::u64, 'INR', 2::u8, 0::u8)
    ON CONFLICT (id) DO NOTHING;
$$;
