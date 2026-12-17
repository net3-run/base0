CREATE OR REPLACE FUNCTION bill_price_add_apply(p_org_id u64, p_period u32, p_policy_id u64, p_product TEXT, p_cpu_million_ms_minor u64, p_gb_month_minor u64)
RETURNS u64 LANGUAGE sql AS $$
  SELECT pg_catalog.pg_advisory_xact_lock(pg_catalog.hashtextextended('org:' || p_org_id::TEXT, 0));
  WITH valid AS (
    SELECT p_policy_id AS policy_id WHERE p_product <> ''
      AND EXISTS(SELECT 1 FROM public.bill_policy WHERE id = p_policy_id AND org_id = p_org_id AND period = p_period AND free = 0::u8)
      AND NOT EXISTS(SELECT 1 FROM public.bill_usage WHERE org_id = p_org_id AND period = p_period)
      AND NOT EXISTS(SELECT 1 FROM public.bill_statement WHERE org_id = p_org_id AND period = p_period)
  )
  INSERT INTO public.bill_price (policy_id, category, product, cpu_million_ms_minor, gb_month_minor)
  SELECT valid.policy_id, 1::u8, p_product, p_cpu_million_ms_minor, p_gb_month_minor FROM valid
  ON CONFLICT (policy_id, category, product) DO UPDATE SET product = EXCLUDED.product
  WHERE public.bill_price.cpu_million_ms_minor = EXCLUDED.cpu_million_ms_minor AND public.bill_price.gb_month_minor = EXCLUDED.gb_month_minor
  RETURNING id;
$$;
