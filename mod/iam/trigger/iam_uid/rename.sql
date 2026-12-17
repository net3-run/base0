-- Update a site-local user display name.
CREATE OR REPLACE FUNCTION iam_uid_rename_apply(p_uid u64, p_name TEXT)
RETURNS bool
LANGUAGE sql
AS $$
  WITH r AS (
    UPDATE public.iam_uid
    SET name = p_name
    WHERE id = p_uid
    RETURNING 1
  )
  SELECT EXISTS(SELECT 1 FROM r);
$$;
