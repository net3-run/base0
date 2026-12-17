CREATE OR REPLACE FUNCTION bill_tail(p_org_id u64, p_period u32)
RETURNS u64
LANGUAGE sql STABLE
AS $$
  SELECT b.id FROM public.bill_usage AS b WHERE b.period = p_period AND b.org_id = p_org_id ORDER BY b.id DESC LIMIT 1;
$$;
