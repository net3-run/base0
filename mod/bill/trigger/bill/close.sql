-- Check the resource high-water mark again under the same lock as bill_record.
CREATE OR REPLACE FUNCTION bill_close_apply(
  p_org_id u64, p_period u32, p_policy_id u64, p_end_ms u64, p_last_id u64, p_binding_id u64,
  p_cpu_us u128, p_live_byte u64, p_byte_day u128, p_amount_minor u128, p_source_ref TEXT
)
RETURNS u64
LANGUAGE sql
AS $$
  SELECT pg_catalog.pg_advisory_xact_lock(pg_catalog.hashtextextended('org:' || p_org_id::TEXT, 0));
  WITH valid AS (
    SELECT p_org_id AS org_id WHERE p_source_ref <> '' AND p_end_ms > 0::u64
      AND EXISTS(SELECT 1 FROM public.bill_policy WHERE id = p_policy_id AND org_id = p_org_id AND period = p_period
        AND (free = 0::u8 OR p_amount_minor = 0::u128))
      AND NOT EXISTS(SELECT 1 FROM public.bill_usage WHERE period = p_period AND org_id = p_org_id AND id > p_last_id)
      AND NOT EXISTS(SELECT 1 FROM public.org_project_db AS d
        WHERE d.org_id = p_org_id AND d.id > p_binding_id AND d.first_period <= p_period)
  )
  INSERT INTO public.bill_statement (org_id, period, policy_id, end_ms, last_id, cpu_us, live_byte, byte_day, amount_minor, source_ref)
  SELECT valid.org_id, p_period, p_policy_id, p_end_ms, p_last_id, p_cpu_us, p_live_byte, p_byte_day, p_amount_minor, p_source_ref FROM valid
  ON CONFLICT (org_id, period) DO UPDATE SET last_id = EXCLUDED.last_id
  WHERE public.bill_statement.source_ref = EXCLUDED.source_ref AND public.bill_statement.policy_id = EXCLUDED.policy_id
    AND public.bill_statement.end_ms = EXCLUDED.end_ms AND public.bill_statement.last_id = EXCLUDED.last_id
    AND public.bill_statement.cpu_us = EXCLUDED.cpu_us AND public.bill_statement.live_byte = EXCLUDED.live_byte
    AND public.bill_statement.byte_day = EXCLUDED.byte_day AND public.bill_statement.amount_minor = EXCLUDED.amount_minor
  RETURNING id;
$$;
