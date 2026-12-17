CREATE OR REPLACE FUNCTION bill_share_add_apply(
  p_org_id u64, p_period u32, p_usage_id u64, p_as_of_ms u64, p_pos u64, p_user_id u64,
  p_cpu_us u128, p_live_byte u64, p_byte_day u128
)
RETURNS u64
LANGUAGE sql
AS $$
  SELECT pg_catalog.pg_advisory_xact_lock(pg_catalog.hashtextextended('org:' || p_org_id::TEXT, 0));
  WITH valid AS (
    SELECT p_usage_id AS usage_id
    WHERE EXISTS(SELECT 1 FROM public.bill_usage WHERE id = p_usage_id AND org_id = p_org_id
      AND period = p_period AND as_of_ms = p_as_of_ms AND share_cnt > p_pos)
      AND NOT EXISTS(SELECT 1 FROM public.bill_statement WHERE org_id = p_org_id AND period = p_period)
  )
  INSERT INTO public.bill_share (usage_id, as_of_ms, pos, user_id, cpu_us, live_byte, byte_day)
  SELECT valid.usage_id, p_as_of_ms, p_pos, p_user_id, p_cpu_us, p_live_byte, p_byte_day FROM valid
  ON CONFLICT (usage_id, pos) DO UPDATE
  SET as_of_ms = EXCLUDED.as_of_ms, user_id = EXCLUDED.user_id, cpu_us = EXCLUDED.cpu_us,
      live_byte = EXCLUDED.live_byte, byte_day = EXCLUDED.byte_day
  WHERE public.bill_share.as_of_ms < EXCLUDED.as_of_ms
     OR (public.bill_share.as_of_ms = EXCLUDED.as_of_ms AND public.bill_share.user_id = EXCLUDED.user_id
       AND public.bill_share.cpu_us = EXCLUDED.cpu_us AND public.bill_share.live_byte = EXCLUDED.live_byte
       AND public.bill_share.byte_day = EXCLUDED.byte_day)
  RETURNING id;
$$;
