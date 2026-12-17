CREATE OR REPLACE FUNCTION org_project_request_apply(
  p_actor u64, p_org_id u64, p_project_id u64, p_member_id u64, p_request_id u64,
  p_origin u64, p_engine TEXT, p_name TEXT, p_ref_set u8, p_ref_id u64
)
RETURNS u64 LANGUAGE sql AS $$
  SELECT pg_catalog.pg_advisory_xact_lock(pg_catalog.hashtextextended('org:' || p_org_id::TEXT, 0));
  WITH allowed AS (
    SELECT p_project_id AS project_id
    WHERE p_request_id > 0::u64 AND p_origin > 0::u64 AND p_name <> '' AND p_engine <> ''
      AND (p_ref_set = 1::u8 OR (p_ref_set = 0::u8 AND p_ref_id = 0::u64))
      AND EXISTS(SELECT 1 FROM public.org_project WHERE id = p_project_id AND org_id = p_org_id)
      AND EXISTS(SELECT 1 FROM public.org_member AS m
        WHERE m.id = p_member_id AND m.org_id = p_org_id AND m.uid = p_actor AND (
          m.role = 3::u8 OR EXISTS(SELECT 1 FROM public.org WHERE id = p_org_id AND owner_uid = p_actor)
          OR EXISTS(SELECT 1 FROM public.org_project_member WHERE project_id = p_project_id
            AND member_id = p_member_id AND role = 3::u8)))
      AND NOT EXISTS(SELECT 1 FROM public.org_db_request WHERE project_id = p_project_id
        AND engine = p_engine AND name = p_name)
  )
  INSERT INTO public.org_db_request (project_id, request_id, member_id, origin, engine, name, ref_set, ref_id)
  SELECT allowed.project_id, p_request_id, p_member_id, p_origin, p_engine, p_name, p_ref_set, p_ref_id FROM allowed
  ON CONFLICT (project_id, request_id) DO NOTHING RETURNING id;
$$;
