CREATE OR REPLACE FUNCTION org_project_bind_apply(
  p_actor u64, p_org_id u64, p_project_id u64, p_origin u64, p_engine TEXT, p_db_id u64, p_ref_set u8, p_ref_id u64
)
RETURNS u64 LANGUAGE sql AS $$
  SELECT pg_catalog.pg_advisory_xact_lock(pg_catalog.hashtextextended('org:' || p_org_id::TEXT, 0));
  WITH allowed AS (
    SELECT p_project_id AS project_id
    WHERE p_engine <> '' AND (p_ref_set = 1::u8 OR (p_ref_set = 0::u8 AND p_ref_id = 0::u64))
      AND EXISTS(SELECT 1 FROM public.org_project WHERE id = p_project_id AND org_id = p_org_id)
      AND (EXISTS(SELECT 1 FROM public.org WHERE id = p_org_id AND owner_uid = p_actor)
        OR EXISTS(SELECT 1 FROM public.org_member AS m WHERE m.org_id = p_org_id AND m.uid = p_actor
          AND (m.role = 3::u8 OR EXISTS(SELECT 1 FROM public.org_project_member
            WHERE project_id = p_project_id AND member_id = m.id AND role = 3::u8))))
  )
  INSERT INTO public.org_project_db (org_id, first_period, project_id, origin, engine, db_id, ref_set, ref_id)
  SELECT p_org_id, 0::u32, allowed.project_id, p_origin, p_engine, p_db_id, p_ref_set, p_ref_id FROM allowed
  ON CONFLICT (origin, engine, db_id) DO UPDATE SET project_id = EXCLUDED.project_id
  WHERE public.org_project_db.project_id = EXCLUDED.project_id
    AND public.org_project_db.ref_set = EXCLUDED.ref_set AND public.org_project_db.ref_id = EXCLUDED.ref_id
  RETURNING id;
$$;
