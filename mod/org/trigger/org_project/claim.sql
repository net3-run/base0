-- Recover a pending request without releasing its name or allocating another resource.
CREATE OR REPLACE FUNCTION org_project_claim_apply(
  p_actor u64, p_org_id u64, p_project_id u64, p_ticket_id u64, p_previous u64, p_member_id u64
)
RETURNS bool LANGUAGE sql AS $$
  SELECT pg_catalog.pg_advisory_xact_lock(pg_catalog.hashtextextended('org:' || p_org_id::TEXT, 0));
  WITH changed AS (
    UPDATE public.org_db_request SET member_id = p_member_id
    WHERE id = p_ticket_id AND project_id = p_project_id AND member_id = p_previous
      AND p_member_id <> p_previous
      AND EXISTS(SELECT 1 FROM public.org WHERE id = p_org_id AND owner_uid = p_actor)
      AND EXISTS(SELECT 1 FROM public.org_member WHERE id = p_member_id AND org_id = p_org_id AND uid = p_actor)
      AND EXISTS(SELECT 1 FROM public.org_project WHERE id = p_project_id AND org_id = p_org_id)
      AND NOT EXISTS(SELECT 1 FROM public.org_project_db WHERE ticket_id = p_ticket_id)
    RETURNING 1
  )
  SELECT EXISTS(SELECT 1 FROM changed);
$$;
