-- Atomically intern p_action and insert a audit_log audit row.
CREATE OR REPLACE FUNCTION audit_log_add(
  p_uid u64,
  p_device_id u64,
  p_action TEXT,
  p_op_id u64,
  p_ip INET,
  p_val BYTEA
)
RETURNS u64
LANGUAGE sql
AS $$
  WITH act AS (
    INSERT INTO public.audit_action (val)
    VALUES (p_action)
    ON CONFLICT (val) DO SELECT
    RETURNING id
  )
  INSERT INTO public.audit_log (uid, device_id, action_id, op_id, ip, val)
  SELECT p_uid, p_device_id, act.id, p_op_id, p_ip, p_val
  FROM act
  RETURNING id;
$$;
