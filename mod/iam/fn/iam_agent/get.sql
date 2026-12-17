-- Fetch User-Agent string by agent id.
CREATE OR REPLACE FUNCTION iam_agent_get(p_id u64)
RETURNS TEXT
LANGUAGE sql
STABLE
AS $$
  SELECT a.val
  FROM public.iam_agent AS a
  WHERE a.id = p_id;
$$;
