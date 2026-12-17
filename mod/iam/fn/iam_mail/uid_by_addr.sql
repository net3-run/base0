-- Resolve owning uid for a normalized email address.
CREATE OR REPLACE FUNCTION iam_mail_uid_by_addr(p_host TEXT, p_prefix TEXT)
RETURNS u64
LANGUAGE sql
STABLE
AS $$
  SELECT um.uid
  FROM public.iam_host AS h
  JOIN public.iam_mail AS m ON m.host_id = h.id
  JOIN public.iam_user_mail AS um ON um.mail_id = m.id
  WHERE h.val = p_host
    AND m.prefix = p_prefix;
$$;
