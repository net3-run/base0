-- Keyset-paginated audit timeline filtered by action name without extra Sort node.
-- @stream
CREATE OR REPLACE FUNCTION audit_log_by_action(p_action TEXT)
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
  SELECT l.id, l.uid, l.device_id, l.action_id, p_action AS action, l.op_id, l.ts, l.ip, l.val, l.dispatch, l.org_id, l.project_id, l.site_id
  FROM public.audit_log AS l
  WHERE l.action_id = (SELECT act.id FROM public.audit_action AS act WHERE act.val = p_action)
  ORDER BY l.ts DESC, l.id DESC;
$$;
