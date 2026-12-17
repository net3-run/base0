-- The first snapshot pins the owner. A stale retry cannot reassign the database.
CREATE OR REPLACE FUNCTION bill_record_apply(
  p_period u32, p_project_id u64, p_origin u64, p_engine TEXT, p_db_id u64, p_org_id u64,
  p_label TEXT, p_as_of_ms u64, p_cpu_us u128, p_live_byte u64, p_byte_day u128, p_share_cnt u64, p_binding_id u64
)
RETURNS u64
LANGUAGE sql
AS $$
  SELECT pg_catalog.pg_advisory_xact_lock(pg_catalog.hashtextextended('org:' || p_org_id::TEXT, 0));
  WITH valid AS (
    SELECT p_project_id AS project_id,
      COALESCE((SELECT r.ref_set FROM public.bill_project_ref AS r WHERE r.binding_id = p_binding_id AND r.period <= p_period
        ORDER BY r.period DESC LIMIT 1), (SELECT d.ref_set FROM public.org_project_db AS d WHERE d.id = p_binding_id)) AS ref_set,
      COALESCE((SELECT r.ref_id FROM public.bill_project_ref AS r WHERE r.binding_id = p_binding_id AND r.period <= p_period
        ORDER BY r.period DESC LIMIT 1), (SELECT d.ref_id FROM public.org_project_db AS d WHERE d.id = p_binding_id)) AS ref_id
    WHERE EXISTS(SELECT 1 FROM public.org_project_db AS d WHERE d.id = p_binding_id
        AND d.org_id = p_org_id AND d.first_period <= p_period AND d.origin = p_origin AND d.engine = p_engine AND d.db_id = p_db_id AND d.project_id = p_project_id)
      AND EXISTS(SELECT 1 FROM public.org_project WHERE id = p_project_id AND org_id = p_org_id)
      AND NOT EXISTS(SELECT 1 FROM public.bill_statement WHERE org_id = p_org_id AND period = p_period)
  )
  INSERT INTO public.bill_usage (period, project_id, origin, engine, db_id, org_id, label, as_of_ms, cpu_us, live_byte, byte_day, share_cnt, ref_set, ref_id)
  SELECT p_period, valid.project_id, p_origin, p_engine, p_db_id, p_org_id, p_label, p_as_of_ms, p_cpu_us, p_live_byte, p_byte_day, p_share_cnt, valid.ref_set, valid.ref_id FROM valid
  ON CONFLICT (period, origin, engine, db_id) DO UPDATE
  SET label = EXCLUDED.label, as_of_ms = EXCLUDED.as_of_ms, cpu_us = EXCLUDED.cpu_us,
      live_byte = EXCLUDED.live_byte, byte_day = EXCLUDED.byte_day, share_cnt = EXCLUDED.share_cnt
  WHERE public.bill_usage.project_id = EXCLUDED.project_id AND public.bill_usage.org_id = EXCLUDED.org_id
    AND (public.bill_usage.share_cnt = 0::u64 OR EXCLUDED.share_cnt > 0::u64)
    AND public.bill_usage.as_of_ms < EXCLUDED.as_of_ms
    AND public.bill_usage.cpu_us <= EXCLUDED.cpu_us AND public.bill_usage.byte_day <= EXCLUDED.byte_day
  RETURNING id;
$$;
