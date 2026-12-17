-- Only the trusted backend computes the next UTC period.
CREATE OR REPLACE FUNCTION bill_schedule_apply(
  p_actor u64, p_org_id u64, p_project_id u64, p_origin u64, p_engine TEXT, p_db_id u64,
  p_ref_set u8, p_ref_id u64, p_period u32, p_binding_id u64
)
RETURNS u64 LANGUAGE sql AS $$
  SELECT pg_catalog.pg_advisory_xact_lock(pg_catalog.hashtextextended('org:' || p_org_id::TEXT, 0));
  WITH allowed AS (
    SELECT p_binding_id AS binding_id
    WHERE p_engine <> '' AND (p_ref_set = 1::u8 OR (p_ref_set = 0::u8 AND p_ref_id = 0::u64))
      AND EXISTS(SELECT 1 FROM public.org_project WHERE id = p_project_id AND org_id = p_org_id)
      AND (EXISTS(SELECT 1 FROM public.org WHERE id = p_org_id AND owner_uid = p_actor)
        OR EXISTS(SELECT 1 FROM public.org_member AS m WHERE m.org_id = p_org_id AND m.uid = p_actor
          AND (m.role = 3::u8 OR EXISTS(SELECT 1 FROM public.org_project_member
            WHERE project_id = p_project_id AND member_id = m.id AND role = 3::u8))))
      AND EXISTS(SELECT 1 FROM public.org_project_db AS d WHERE d.id = p_binding_id
        AND d.origin = p_origin AND d.engine = p_engine AND d.db_id = p_db_id AND d.project_id = p_project_id)
      AND NOT EXISTS(SELECT 1 FROM public.bill_usage WHERE period = p_period AND origin = p_origin AND engine = p_engine AND db_id = p_db_id)
      AND NOT EXISTS(SELECT 1 FROM public.bill_statement WHERE org_id = p_org_id AND period = p_period)
  )
  INSERT INTO public.bill_project_ref (binding_id, period, ref_set, ref_id)
  SELECT allowed.binding_id, p_period, p_ref_set, p_ref_id FROM allowed
  ON CONFLICT (binding_id, period) DO UPDATE SET ref_set = EXCLUDED.ref_set, ref_id = EXCLUDED.ref_id
  RETURNING id;
$$;
