CREATE OR REPLACE FUNCTION org_project_role(p_project_id u64, p_member_id u64)
RETURNS u8
LANGUAGE sql STABLE
AS $$
  SELECT m.role FROM public.org_project_member AS m
  WHERE m.project_id = p_project_id AND m.member_id = p_member_id;
$$;
