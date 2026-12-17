CREATE OR REPLACE FUNCTION fx_get(p_id u64)
RETURNS TABLE(base_id u64, quote_id u64, valid_ms u64, expires_ms u64, rate_e12 u128, source_ref TEXT)
LANGUAGE sql STABLE
AS $$
  SELECT r.base_id, r.quote_id, r.valid_ms, r.expires_ms, r.rate_e12, r.source_ref
  FROM public.fx_rate AS r WHERE r.id = p_id;
$$;
