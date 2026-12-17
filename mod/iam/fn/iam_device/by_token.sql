-- Authenticate device by its 32-byte token.
CREATE OR REPLACE FUNCTION iam_device_by_token(p_token BYTEA)
RETURNS TABLE(id u64, agent_id u64)
LANGUAGE sql
STABLE
AS $$
  SELECT d.id, d.agent_id
  FROM public.iam_device AS d
  WHERE d.token = p_token;
$$;
