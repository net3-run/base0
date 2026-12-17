CREATE OR REPLACE FUNCTION org_project_resolve(p_origin u64, p_engine TEXT, p_db_id u64)
RETURNS TABLE(project_id u64, binding_id u64)
LANGUAGE sql STABLE
AS $$
  SELECT r.project_id, r.id FROM public.org_project_db AS r
  WHERE r.origin = p_origin AND r.engine = p_engine AND r.db_id = p_db_id;
$$;
