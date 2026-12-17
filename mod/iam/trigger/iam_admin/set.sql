-- Upsert a site-local administrator privilege record.
CREATE OR REPLACE FUNCTION iam_admin_set_apply(p_uid u64, p_op_id u64, p_role u8)
RETURNS void
LANGUAGE sql
AS $$
  INSERT INTO public.iam_admin (uid, op_id, role)
  VALUES (p_uid, p_op_id, p_role)
  ON CONFLICT (uid) DO UPDATE
  SET op_id = EXCLUDED.op_id,
      ts = EXCLUDED.ts,
      role = EXCLUDED.role;
$$;
