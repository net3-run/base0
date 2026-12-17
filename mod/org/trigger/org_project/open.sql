-- One statement creates the payer, membership and default project. A different owner gets no row.
CREATE OR REPLACE FUNCTION org_project_open_apply(p_app TEXT, p_customer TEXT, p_uid u64, p_name TEXT)
RETURNS TABLE(org_id u64, project_id u64)
LANGUAGE sql
AS $$
  SELECT pg_catalog.pg_advisory_xact_lock(pg_catalog.hashtextextended('uid:' || p_uid::TEXT, 0));
  WITH verified AS (
    SELECT p_uid AS uid WHERE p_uid > 0::u64 AND p_name <> '' AND p_app <> '' AND p_customer <> ''
      AND EXISTS(SELECT 1 FROM public.iam_uid WHERE id = p_uid)
  ), payer AS (
    INSERT INTO public.org (app, customer, creator_uid, owner_uid, name)
    SELECT p_app, p_customer, verified.uid, verified.uid, p_name FROM verified
    ON CONFLICT (app, customer) DO UPDATE SET owner_uid = EXCLUDED.owner_uid
    WHERE public.org.owner_uid = EXCLUDED.owner_uid RETURNING id
  ), membership AS (
    INSERT INTO public.org_member (org_id, uid, role)
    SELECT payer.id, p_uid, 1::u8 FROM payer
    ON CONFLICT (org_id, uid) DO SELECT RETURNING org_id
  )
  INSERT INTO public.org_project (org_id, creator_uid, name)
  SELECT membership.org_id, p_uid, '' FROM membership
  ON CONFLICT (org_id, name) DO SELECT RETURNING org_id, id;
$$;
