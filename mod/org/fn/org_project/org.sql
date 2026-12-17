CREATE OR REPLACE FUNCTION org_project_org(p_org_id u64)
RETURNS TABLE(owner_uid u64, name TEXT)
LANGUAGE sql STABLE
AS $$
  SELECT t.owner_uid, t.name
  FROM public.org AS t WHERE t.id = p_org_id;
$$;
