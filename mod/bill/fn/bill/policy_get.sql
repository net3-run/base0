CREATE OR REPLACE FUNCTION bill_policy_get(p_org_id u64, p_period u32)
RETURNS TABLE(id u64, currency TEXT, free u8, free_cpu_us u128, free_byte u64, cpu_million_ms_minor u64, gb_month_minor u64, limited u8, cap_minor u64)
LANGUAGE sql STABLE
AS $$
  SELECT p.id, f.code, p.free, p.free_cpu_us, p.free_byte, p.cpu_million_ms_minor, p.gb_month_minor, p.limited, p.cap_minor
  FROM public.bill_policy AS p, public.fx_currency AS f WHERE f.id = p.currency_id AND p.org_id = p_org_id AND p.period = p_period;
$$;
