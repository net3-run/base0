CREATE OR REPLACE FUNCTION org_project_cap(p_project_id u64)
RETURNS u64
LANGUAGE sql STABLE
AS $$
  SELECT p.cap_minor FROM public.org_project AS p WHERE p.id = p_project_id;
$$;
