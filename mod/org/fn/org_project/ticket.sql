CREATE OR REPLACE FUNCTION org_project_ticket(
  p_actor u64, p_org_id u64, p_project_id u64, p_member_id u64, p_request_id u64
)
RETURNS TABLE(id u64, origin u64, engine TEXT, name TEXT, ref_set u8, ref_id u64, db_id u64, first_period u32)
LANGUAGE sql STABLE AS $$
  SELECT t.id, t.origin, t.engine, t.name, t.ref_set, t.ref_id,
    COALESCE((SELECT d.db_id FROM public.org_project_db AS d WHERE d.ticket_id = t.id), 0::u64),
    COALESCE((SELECT d.first_period FROM public.org_project_db AS d WHERE d.ticket_id = t.id), 0::u32)
  FROM public.org_db_request AS t
  WHERE t.project_id = p_project_id AND t.request_id = p_request_id AND (
        t.member_id = p_member_id OR (
          EXISTS(SELECT 1 FROM public.org WHERE id = p_org_id AND owner_uid = p_actor)
          AND EXISTS(SELECT 1 FROM public.org_project_db AS d WHERE d.ticket_id = t.id)))
      AND EXISTS(SELECT 1 FROM public.org_project WHERE id = p_project_id AND org_id = p_org_id)
      AND EXISTS(SELECT 1 FROM public.org_member AS m
        WHERE m.id = p_member_id AND m.org_id = p_org_id AND m.uid = p_actor AND (
          m.role = 3::u8 OR EXISTS(SELECT 1 FROM public.org WHERE id = p_org_id AND owner_uid = p_actor)
          OR EXISTS(SELECT 1 FROM public.org_project_member WHERE project_id = p_project_id
            AND member_id = p_member_id AND role = 3::u8)));
$$;
