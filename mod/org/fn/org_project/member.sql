CREATE OR REPLACE FUNCTION org_project_member(p_org_id u64, p_uid u64)
RETURNS TABLE(id u64, role u8)
LANGUAGE sql STABLE
AS $$
  SELECT m.id, m.role FROM public.org_member AS m
  WHERE m.org_id = p_org_id AND m.uid = p_uid;
$$;
