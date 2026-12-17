-- @stream
CREATE OR REPLACE FUNCTION org_joined(p_uid u64)
RETURNS TABLE(org_id u64)
LANGUAGE sql STABLE
AS $$
  SELECT m.org_id FROM public.org_member AS m
  WHERE m.uid = p_uid ORDER BY m.org_id ASC;
$$;
