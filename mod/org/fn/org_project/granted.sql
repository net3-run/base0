-- @stream
CREATE OR REPLACE FUNCTION org_project_granted(p_member_id u64)
RETURNS TABLE(project_id u64, role u8)
LANGUAGE sql STABLE
AS $$
  SELECT m.project_id, m.role FROM public.org_project_member AS m
  WHERE m.member_id = p_member_id ORDER BY m.project_id ASC;
$$;
