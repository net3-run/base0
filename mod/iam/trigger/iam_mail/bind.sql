-- Intern host + mail and bind to p_uid with monotonic primary ts.
-- Returns NULL when the email address is already owned by another user.
CREATE OR REPLACE FUNCTION iam_mail_bind_apply(p_uid u64, p_host TEXT, p_prefix TEXT)
RETURNS u64
LANGUAGE sql
AS $$
  SELECT pg_catalog.pg_advisory_xact_lock(
    pg_catalog.hashtextextended('user_mail:' || p_uid::TEXT, 0)
  );
  WITH h AS (
    INSERT INTO public.iam_host (val)
    VALUES (p_host)
    ON CONFLICT (val) DO SELECT
    RETURNING id
  ),
  m AS (
    INSERT INTO public.iam_mail (host_id, prefix)
    SELECT h.id, p_prefix FROM h
    ON CONFLICT (host_id, prefix) DO SELECT
    RETURNING id
  ),
  next_ts AS (
    SELECT GREATEST(
      FLOOR(EXTRACT(EPOCH FROM now()))::BIGINT::u64,
      COALESCE((SELECT MAX(um.ts) FROM public.iam_user_mail AS um WHERE um.uid = p_uid), 0::u64) + 1::u64
    ) AS ts
  )
  INSERT INTO public.iam_user_mail (uid, mail_id, ts)
  SELECT p_uid, m.id, next_ts.ts
  FROM m, next_ts
  ON CONFLICT (mail_id) DO UPDATE
  SET ts = EXCLUDED.ts
  WHERE public.iam_user_mail.uid = EXCLUDED.uid
  RETURNING mail_id;
$$;
