-- Unbind a normalized email address from p_uid.
CREATE OR REPLACE FUNCTION iam_mail_unbind_apply(p_uid u64, p_host TEXT, p_prefix TEXT)
RETURNS bool
LANGUAGE sql
AS $$
  WITH r AS (
    DELETE FROM public.iam_user_mail AS um
    USING public.iam_mail AS m, public.iam_host AS h
    WHERE um.uid = p_uid
      AND um.mail_id = m.id
      AND m.host_id = h.id
      AND h.val = p_host
      AND m.prefix = p_prefix
    RETURNING 1
  )
  SELECT EXISTS(SELECT 1 FROM r);
$$;
