-- List administrators ordered by descending role then ascending uid.
-- @bounded
CREATE OR REPLACE FUNCTION iam_admin_li()
RETURNS TABLE(uid u64, op_id u64, ts u64, role u8)
LANGUAGE sql
STABLE
AS $$
  SELECT a.uid, a.op_id, a.ts, a.role
  FROM public.iam_admin AS a
  ORDER BY a.role DESC, a.uid ASC;
$$;
