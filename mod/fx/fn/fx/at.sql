-- Pick the latest observation first, even if an older rate has not yet expired.
CREATE OR REPLACE FUNCTION fx_at(p_base_id u64, p_quote_id u64, p_now_ms u64)
RETURNS TABLE(id u64, rate_e12 u128, expires_ms u64, source_ref TEXT)
LANGUAGE sql STABLE
AS $$
  SELECT r.id, r.rate_e12, r.expires_ms, r.source_ref
  FROM public.fx_rate AS r
  WHERE r.id = (
    SELECT f.id FROM public.fx_rate AS f
    WHERE f.base_id = p_base_id AND f.quote_id = p_quote_id AND f.valid_ms <= p_now_ms
    ORDER BY f.valid_ms DESC LIMIT 1
  ) AND r.expires_ms > p_now_ms
    AND EXISTS(SELECT 1 FROM public.fx_currency WHERE id = p_base_id AND enabled = 1::u8)
    AND EXISTS(SELECT 1 FROM public.fx_currency WHERE id = p_quote_id AND enabled = 1::u8);
$$;
