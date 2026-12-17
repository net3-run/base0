-- Keyset-paginated audit timeline for p_uid.
-- @stream
CREATE OR REPLACE FUNCTION audit_log_by_uid(p_uid u64)
RETURNS TABLE(
  id u64,
  uid u64,
  device_id u64,
  action_id u64,
  action TEXT,
  op_id u64,
  ts u64,
  ip INET,
  val BYTEA,
  dispatch u8,
  org_id u64,
  project_id u64,
  site_id u64
)
LANGUAGE sql
STABLE
AS $$
  SELECT l.id, l.uid, l.device_id, l.action_id, a.val AS action, l.op_id, l.ts, l.ip, l.val, l.dispatch, l.org_id, l.project_id, l.site_id
  FROM public.audit_log AS l
  JOIN public.audit_action AS a ON a.id = l.action_id
  WHERE l.uid = p_uid
  ORDER BY l.ts DESC, l.id DESC;
$$;
