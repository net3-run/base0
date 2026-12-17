CREATE OR REPLACE FUNCTION org_project_join_org_apply(p_actor u64, p_org_id u64, p_uid u64, p_role u8)
RETURNS u64
LANGUAGE sql
AS $$
  SELECT pg_catalog.pg_advisory_xact_lock(pg_catalog.hashtextextended('uid:' || p_uid::TEXT, 0));
  SELECT pg_catalog.pg_advisory_xact_lock(pg_catalog.hashtextextended('org:' || p_org_id::TEXT, 0));
  WITH allowed AS (
    SELECT p_uid AS uid WHERE p_actor <> p_uid AND p_role >= 1::u8 AND p_role <= 3::u8
      AND EXISTS(SELECT 1 FROM public.iam_uid WHERE id = p_uid)
      AND EXISTS(SELECT 1 FROM public.org WHERE id = p_org_id AND owner_uid = p_actor)
  )
  INSERT INTO public.org_member (org_id, uid, role)
  SELECT p_org_id, allowed.uid, p_role FROM allowed
  ON CONFLICT (org_id, uid) DO UPDATE SET role = EXCLUDED.role RETURNING id;
$$;
