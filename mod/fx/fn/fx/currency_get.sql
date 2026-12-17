CREATE OR REPLACE FUNCTION fx_currency_get(p_code TEXT)
RETURNS TABLE(id u64, minor_digits u8, enabled u8)
LANGUAGE sql STABLE
AS $$
  SELECT c.id, c.minor_digits, c.enabled FROM public.fx_currency AS c WHERE c.code = p_code;
$$;
