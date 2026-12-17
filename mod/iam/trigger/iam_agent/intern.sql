-- Intern a deduplicated User-Agent string by 128-bit hash using PG 19 DO SELECT.
CREATE OR REPLACE FUNCTION iam_agent_intern_apply(p_hash u128, p_val TEXT)
RETURNS u64
LANGUAGE sql
AS $$
  INSERT INTO public.iam_agent (hash, val)
  VALUES (p_hash, p_val)
  ON CONFLICT (hash) DO SELECT
  RETURNING id;
$$;
