-- Only the authenticated rate publisher may submit a new observation.
CREATE OR REPLACE FUNCTION fx_add_apply(p_base_id u64, p_quote_id u64, p_window_ms u64, p_valid_ms u64, p_expires_ms u64, p_rate_e12 u128, p_source_ref TEXT)
RETURNS u64
LANGUAGE sql
AS $$
  SELECT pg_catalog.pg_advisory_xact_lock(pg_catalog.hashtextextended('fx:' || p_base_id::TEXT, 0));
  WITH ok AS (
    SELECT p_base_id AS base_id
    WHERE p_base_id <> p_quote_id AND p_window_ms <= p_valid_ms AND p_valid_ms < p_expires_ms
      AND NOT EXISTS(SELECT 1 FROM public.fx_rate
        WHERE base_id = p_base_id AND quote_id = p_quote_id AND valid_ms >= p_window_ms)
      AND p_rate_e12 > 0::u128 AND p_source_ref <> ''
      AND EXISTS(SELECT 1 FROM public.fx_currency WHERE id = p_base_id AND enabled = 1::u8)
      AND EXISTS(SELECT 1 FROM public.fx_currency WHERE id = p_quote_id AND enabled = 1::u8)
  )
  INSERT INTO public.fx_rate (base_id, quote_id, valid_ms, expires_ms, rate_e12, source_ref)
  SELECT ok.base_id, p_quote_id, p_valid_ms, p_expires_ms, p_rate_e12, p_source_ref
  FROM ok
  ON CONFLICT (base_id, quote_id, valid_ms) DO NOTHING
  RETURNING id;
$$;
