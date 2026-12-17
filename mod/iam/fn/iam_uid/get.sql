-- Fetch a site-local user by uid.
CREATE OR REPLACE FUNCTION iam_uid_get(p_uid u64)
RETURNS TABLE(id u64, name TEXT)
LANGUAGE sql
STABLE
AS $$
  SELECT u.id, u.name
  FROM public.iam_uid AS u
  WHERE u.id = p_uid;
$$;
