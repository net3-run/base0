-- Revoke a site-local administrator record by uid.
CREATE OR REPLACE FUNCTION iam_admin_rm_apply(p_uid u64)
RETURNS bool
LANGUAGE sql
AS $$
  WITH r AS (
    DELETE FROM public.iam_admin
    WHERE uid = p_uid
    RETURNING 1
  )
  SELECT EXISTS(SELECT 1 FROM r);
$$;
