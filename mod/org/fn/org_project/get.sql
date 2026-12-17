CREATE OR REPLACE FUNCTION org_project_get(p_project_id u64)
RETURNS TABLE(org_id u64, creator_uid u64, name TEXT)
LANGUAGE sql STABLE
AS $$
  SELECT p.org_id, p.creator_uid, p.name
  FROM public.org_project AS p WHERE p.id = p_project_id;
$$;
