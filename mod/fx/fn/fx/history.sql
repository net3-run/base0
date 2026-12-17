-- Page backwards using the last valid_ms as the exclusive cursor.
CREATE OR REPLACE FUNCTION fx_history(p_base_id u64, p_quote_id u64, p_before_ms u64)
RETURNS TABLE(id u64, valid_ms u64, expires_ms u64, rate_e12 u128, source_ref TEXT)
LANGUAGE sql STABLE
AS $$
  SELECT f.id, f.valid_ms, f.expires_ms, f.rate_e12, f.source_ref
  FROM public.fx_rate AS f
  WHERE f.base_id = p_base_id AND f.quote_id = p_quote_id AND f.valid_ms < p_before_ms
  ORDER BY f.valid_ms DESC LIMIT 50;
$$;
