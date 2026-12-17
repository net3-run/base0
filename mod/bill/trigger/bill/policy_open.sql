-- Seller-only provisioning, never overwrite the rates of an open month.
CREATE OR REPLACE FUNCTION bill_policy_open_apply(
  p_org_id u64, p_period u32, p_currency TEXT, p_free u8, p_free_cpu_us u128, p_free_byte u64,
  p_cpu_million_ms_minor u64, p_gb_month_minor u64
)
RETURNS u64
LANGUAGE sql
AS $$
  WITH valid AS (
    SELECT p_org_id AS org_id, (SELECT c.id FROM public.fx_currency AS c WHERE c.code = p_currency) AS currency_id WHERE EXISTS(SELECT 1 FROM public.org WHERE id = p_org_id)
      AND EXISTS(SELECT 1 FROM public.fx_currency WHERE code = p_currency AND enabled = 1::u8)
      AND ((p_free = 1::u8 AND p_cpu_million_ms_minor = 0::u64 AND p_gb_month_minor = 0::u64)
        OR (p_free = 0::u8 AND p_free_cpu_us = 0::u128 AND p_free_byte = 0::u64))
  )
  INSERT INTO public.bill_policy (org_id, period, currency_id, free, free_cpu_us, free_byte, cpu_million_ms_minor, gb_month_minor)
  SELECT valid.org_id, p_period, valid.currency_id, p_free, p_free_cpu_us, p_free_byte, p_cpu_million_ms_minor, p_gb_month_minor FROM valid
  ON CONFLICT (org_id, period) DO UPDATE SET free = EXCLUDED.free
  WHERE public.bill_policy.free = EXCLUDED.free AND public.bill_policy.currency_id = EXCLUDED.currency_id
    AND public.bill_policy.free_cpu_us = EXCLUDED.free_cpu_us AND public.bill_policy.free_byte = EXCLUDED.free_byte
    AND public.bill_policy.cpu_million_ms_minor = EXCLUDED.cpu_million_ms_minor AND public.bill_policy.gb_month_minor = EXCLUDED.gb_month_minor
  RETURNING id;
$$;
