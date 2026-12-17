-- @stream
CREATE OR REPLACE FUNCTION org_project_li(p_org_id u64)
RETURNS TABLE(id u64, name TEXT)
LANGUAGE sql STABLE
AS $$
  SELECT p.id, p.name
  FROM public.org_project AS p WHERE p.org_id = p_org_id ORDER BY p.id ASC;
$$;
