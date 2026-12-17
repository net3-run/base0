-- audit uid=result
-- Insert a new site-local user and return the allocated uid.
CREATE OR REPLACE FUNCTION iam_uid_add_apply(p_name TEXT)
RETURNS u64
LANGUAGE sql
AS $$
  INSERT INTO public.iam_uid (name)
  VALUES (p_name)
  RETURNING id;
$$;
