-- Update observed User-Agent id on an existing device.
CREATE OR REPLACE FUNCTION iam_device_set_agent_apply(p_device_id u64, p_agent_id u64)
RETURNS bool
LANGUAGE sql
AS $$
  WITH r AS (
    UPDATE public.iam_device
    SET agent_id = p_agent_id
    WHERE id = p_device_id
    RETURNING 1
  )
  SELECT EXISTS(SELECT 1 FROM r);
$$;
