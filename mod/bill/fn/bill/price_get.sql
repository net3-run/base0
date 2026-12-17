CREATE OR REPLACE FUNCTION bill_price_get(p_policy_id u64, p_category u8, p_product TEXT)
RETURNS TABLE(cpu_million_ms_minor u64, gb_month_minor u64)
LANGUAGE sql STABLE AS $$
  SELECT p.cpu_million_ms_minor, p.gb_month_minor FROM public.bill_price AS p
  WHERE p.policy_id = p_policy_id AND p.category = p_category AND p.product = p_product;
$$;
