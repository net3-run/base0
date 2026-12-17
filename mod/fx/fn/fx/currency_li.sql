-- @bounded
CREATE OR REPLACE FUNCTION fx_currency_li()
RETURNS TABLE(id u64, code TEXT, minor_digits u8, enabled u8)
LANGUAGE sql STABLE
AS $$
  SELECT c.id, c.code, c.minor_digits, c.enabled FROM public.fx_currency AS c ORDER BY c.id ASC;
$$;
