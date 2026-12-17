-- @stream
CREATE OR REPLACE FUNCTION org_project_roster(p_actor u64, p_org_id u64)
RETURNS TABLE(uid u64, member_id u64, role u8, name TEXT, owner_uid u64)
LANGUAGE sql STABLE
AS $$
  SELECT m.uid, m.id, m.role,
    COALESCE((SELECT u.name FROM public.iam_uid AS u WHERE u.id = m.uid), ''),
    COALESCE((SELECT o.owner_uid FROM public.org AS o WHERE o.id = p_org_id), 0::u64)
  FROM public.org_member AS m
  WHERE m.org_id = p_org_id AND (
    EXISTS(SELECT 1 FROM public.org AS o WHERE o.id = p_org_id AND o.owner_uid = p_actor)
    OR EXISTS(SELECT 1 FROM public.org_member AS a WHERE a.org_id = p_org_id AND a.uid = p_actor AND a.role = 3::u8)
  )
  ORDER BY m.uid ASC;
$$;
