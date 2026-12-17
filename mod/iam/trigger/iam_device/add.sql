-- audit device_id=result
-- Register a new client device credential bound to p_agent_id.
CREATE OR REPLACE FUNCTION iam_device_add_apply(p_agent_id u64, p_token BYTEA)
RETURNS u64
LANGUAGE sql
AS $$
  INSERT INTO public.iam_device (agent_id, token)
  VALUES (p_agent_id, p_token)
  RETURNING id;
$$;
