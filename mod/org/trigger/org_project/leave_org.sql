CREATE OR REPLACE FUNCTION org_project_leave_org_apply(p_actor u64, p_org_id u64, p_uid u64)
RETURNS bool
LANGUAGE sql
AS $$
  SELECT pg_catalog.pg_advisory_xact_lock(pg_catalog.hashtextextended('org:' || p_org_id::TEXT, 0));
  WITH r AS (
    DELETE FROM public.org_member WHERE org_id = p_org_id AND uid = p_uid AND p_actor <> p_uid
      AND EXISTS(SELECT 1 FROM public.org WHERE id = p_org_id AND owner_uid = p_actor)
    RETURNING 1
  )
  SELECT EXISTS(SELECT 1 FROM r);
$$;
