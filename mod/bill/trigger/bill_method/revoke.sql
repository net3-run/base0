CREATE OR REPLACE FUNCTION bill_method_revoke_apply(p_actor u64, p_org_id u64, p_id u64)
RETURNS bool LANGUAGE sql AS $$
  SELECT pg_catalog.pg_advisory_xact_lock(pg_catalog.hashtextextended('org:' || p_org_id::TEXT, 0));
  WITH changed AS (
    DELETE FROM public.bill_link WHERE id = p_id AND org_id = p_org_id AND
      (uid = p_actor OR EXISTS(SELECT 1 FROM public.org WHERE id = p_org_id AND owner_uid = p_actor))
    RETURNING 1
  )
  SELECT EXISTS(SELECT 1 FROM changed);
$$;
