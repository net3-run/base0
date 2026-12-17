-- audit project_id=result
CREATE OR REPLACE FUNCTION org_project_ensure_apply(p_org_id u64, p_uid u64, p_name TEXT)
RETURNS u64
LANGUAGE sql
AS $$
  SELECT pg_catalog.pg_advisory_xact_lock(pg_catalog.hashtextextended('org:' || p_org_id::TEXT, 0));
  WITH allowed AS (
    SELECT p_org_id AS org_id WHERE p_name <> '' AND (
      EXISTS(SELECT 1 FROM public.org WHERE id = p_org_id AND owner_uid = p_uid)
      OR EXISTS(SELECT 1 FROM public.org_member WHERE org_id = p_org_id AND uid = p_uid AND role = 3::u8)
    )
  )
  INSERT INTO public.org_project (org_id, creator_uid, name)
  SELECT allowed.org_id, p_uid, p_name FROM allowed
  ON CONFLICT (org_id, name) DO SELECT RETURNING id;
$$;
