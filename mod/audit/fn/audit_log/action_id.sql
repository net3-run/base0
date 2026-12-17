-- Intern an action label into public.audit_action.
CREATE OR REPLACE FUNCTION audit_log_action_id(p_name TEXT)
RETURNS u64
LANGUAGE sql
AS $$
  INSERT INTO public.audit_action (val)
  VALUES (p_name)
  ON CONFLICT (val) DO SELECT
  RETURNING id;
$$;
