-- Lookup administrator role for p_uid via admin_pkey.
CREATE OR REPLACE FUNCTION iam_admin_role(p_uid u64)
RETURNS u8
LANGUAGE sql
STABLE
AS $$
  SELECT a.role
  FROM public.iam_admin AS a
  WHERE a.uid = p_uid;
$$;
