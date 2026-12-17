-- @stream
CREATE OR REPLACE FUNCTION org_project_pending(p_actor u64, p_org_id u64, p_project_id u64)
RETURNS TABLE(request_id u64, id u64, member_id u64, origin u64, engine TEXT, name TEXT, ref_set u8, ref_id u64)
LANGUAGE sql STABLE AS $$
  SELECT t.request_id, t.id, t.member_id, t.origin, t.engine, t.name, t.ref_set, t.ref_id
  FROM public.org_db_request AS t
  WHERE t.project_id = p_project_id
    AND EXISTS(SELECT 1 FROM public.org WHERE id = p_org_id AND owner_uid = p_actor)
    AND EXISTS(SELECT 1 FROM public.org_project WHERE id = p_project_id AND org_id = p_org_id)
    AND NOT EXISTS(SELECT 1 FROM public.org_project_db AS b WHERE b.ticket_id = t.id)
  ORDER BY t.request_id ASC;
$$;
