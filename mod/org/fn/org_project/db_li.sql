-- @stream
CREATE OR REPLACE FUNCTION org_project_db_li(p_project_id u64)
RETURNS TABLE(id u64, origin u64, engine TEXT, db_id u64)
LANGUAGE sql STABLE
AS $$
  SELECT r.id, r.origin, r.engine, r.db_id FROM public.org_project_db AS r
  WHERE r.project_id = p_project_id ORDER BY r.id ASC;
$$;
