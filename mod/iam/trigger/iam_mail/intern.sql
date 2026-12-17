-- Intern a normalized lowercase email address into host and mail.
CREATE OR REPLACE FUNCTION iam_mail_intern_apply(p_host TEXT, p_prefix TEXT)
RETURNS u64
LANGUAGE sql
AS $$
  WITH h AS (
    INSERT INTO public.iam_host (val)
    VALUES (p_host)
    ON CONFLICT (val) DO SELECT
    RETURNING id
  )
  INSERT INTO public.iam_mail (host_id, prefix)
  SELECT h.id, p_prefix FROM h
  ON CONFLICT (host_id, prefix) DO SELECT
  RETURNING id;
$$;
