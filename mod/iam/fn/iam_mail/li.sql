-- List all bound email addresses for p_uid ordered by primary priority.
-- @bounded
CREATE OR REPLACE FUNCTION iam_mail_li(p_uid u64)
RETURNS TABLE(mail_id u64, addr TEXT, ts u64)
LANGUAGE sql
STABLE
AS $$
  SELECT um.mail_id, (m.prefix || '@' || h.val) AS addr, um.ts
  FROM public.iam_user_mail AS um
  JOIN public.iam_mail AS m ON m.id = um.mail_id
  JOIN public.iam_host AS h ON h.id = m.host_id
  WHERE um.uid = p_uid
  ORDER BY um.ts DESC, um.mail_id DESC;
$$;
