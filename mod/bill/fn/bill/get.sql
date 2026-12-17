CREATE OR REPLACE FUNCTION bill_get(p_period u32, p_origin u64, p_engine TEXT, p_db_id u64)
RETURNS TABLE(project_id u64, org_id u64, label TEXT, as_of_ms u64, cpu_us u128, live_byte u64, byte_day u128, share_cnt u64, id u64)
LANGUAGE sql STABLE
AS $$
  SELECT b.project_id, b.org_id, b.label, b.as_of_ms, b.cpu_us, b.live_byte, b.byte_day, b.share_cnt, b.id
  FROM public.bill_usage AS b
  WHERE b.period = p_period AND b.origin = p_origin AND b.engine = p_engine AND b.db_id = p_db_id;
$$;
