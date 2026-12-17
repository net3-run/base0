-- Fetch the highest applied migration version for a scope (0 = site, 1 = site0).
CREATE OR REPLACE FUNCTION mig_latest(p_scope u8)
RETURNS u32
LANGUAGE sql
STABLE
AS $$
  SELECT ver
  FROM public.mig
  WHERE scope = p_scope
  ORDER BY ver DESC
  LIMIT 1;
$$;
