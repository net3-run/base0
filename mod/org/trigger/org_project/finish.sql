CREATE OR REPLACE FUNCTION org_project_finish_apply(
  p_actor u64, p_org_id u64, p_project_id u64, p_member_id u64, p_ticket_id u64,
  p_origin u64, p_engine TEXT, p_db_id u64, p_ref_set u8, p_ref_id u64, p_first_period u32, p_from_s u64, p_until_s u64
)
RETURNS u64 LANGUAGE sql AS $$
  SELECT pg_catalog.pg_advisory_xact_lock(pg_catalog.hashtextextended('org:' || p_org_id::TEXT, 0));
  WITH allowed AS (
    SELECT p_project_id AS project_id
    WHERE p_first_period >= 197001::u32 AND p_first_period <= 999911::u32 AND p_db_id > 0::u64
      -- A wait for the payer lock may cross midnight. Reject and retry the same ticket.
      AND FLOOR(EXTRACT(EPOCH FROM clock_timestamp()))::BIGINT::u64 >= p_from_s
      AND FLOOR(EXTRACT(EPOCH FROM clock_timestamp()))::BIGINT::u64 < p_until_s
      AND EXISTS(SELECT 1 FROM public.org_project WHERE id = p_project_id AND org_id = p_org_id)
      AND EXISTS(SELECT 1 FROM public.org_member AS m
        WHERE m.id = p_member_id AND m.org_id = p_org_id AND m.uid = p_actor AND (
          m.role = 3::u8 OR EXISTS(SELECT 1 FROM public.org WHERE id = p_org_id AND owner_uid = p_actor)
          OR EXISTS(SELECT 1 FROM public.org_project_member WHERE project_id = p_project_id
            AND member_id = p_member_id AND role = 3::u8)))
      AND EXISTS(SELECT 1 FROM public.org_db_request AS t WHERE t.id = p_ticket_id
        AND t.project_id = p_project_id AND t.member_id = p_member_id AND t.origin = p_origin
        AND t.engine = p_engine AND t.ref_set = p_ref_set AND t.ref_id = p_ref_id)
      AND NOT EXISTS(SELECT 1 FROM public.org_project_db WHERE ticket_id = p_ticket_id)
  )
  INSERT INTO public.org_project_db (org_id, first_period, project_id, origin, engine, db_id, ref_set, ref_id, ticket_id)
  SELECT p_org_id, p_first_period, allowed.project_id, p_origin, p_engine, p_db_id, p_ref_set, p_ref_id, p_ticket_id FROM allowed
  ON CONFLICT (origin, engine, db_id) DO NOTHING RETURNING id;
$$;
