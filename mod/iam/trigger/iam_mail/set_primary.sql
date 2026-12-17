-- Promote a bound mail_id to primary for p_uid with monotonic ts.
CREATE OR REPLACE FUNCTION iam_mail_set_primary_apply(p_uid u64, p_mail_id u64)
RETURNS bool
LANGUAGE sql
AS $$
  SELECT pg_catalog.pg_advisory_xact_lock(
    pg_catalog.hashtextextended('user_mail:' || p_uid::TEXT, 0)
  );
  WITH next_ts AS (
    SELECT GREATEST(
      FLOOR(EXTRACT(EPOCH FROM now()))::BIGINT::u64,
      COALESCE((SELECT MAX(um.ts) FROM public.iam_user_mail AS um WHERE um.uid = p_uid), 0::u64) + 1::u64
    ) AS ts
  ),
  r AS (
    UPDATE public.iam_user_mail AS um
    SET ts = next_ts.ts
    FROM next_ts
    WHERE um.uid = p_uid
      AND um.mail_id = p_mail_id
    RETURNING 1
  )
  SELECT EXISTS(SELECT 1 FROM r);
$$;
