-- Resolve agent id from its 128-bit hash.
CREATE OR REPLACE FUNCTION iam_agent_id_by_hash(p_hash u128)
RETURNS u64
LANGUAGE sql
STABLE
AS $$
  SELECT a.id
  FROM public.iam_agent AS a
  WHERE a.hash = p_hash;
$$;
