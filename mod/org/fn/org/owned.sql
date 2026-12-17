-- @stream
CREATE OR REPLACE FUNCTION org_owned(p_uid u64)
RETURNS TABLE(id u64, name TEXT)
LANGUAGE sql STABLE
AS $$
  SELECT t.id, t.name FROM public.org AS t
  WHERE t.owner_uid = p_uid ORDER BY t.id ASC;
$$;
