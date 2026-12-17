-- Sign in or switch active account on a device with monotonic ts ordering.
CREATE OR REPLACE FUNCTION iam_signed_sign_in_apply(p_device_id u64, p_uid u64)
RETURNS u64
LANGUAGE sql
AS $$
  SELECT pg_catalog.pg_advisory_xact_lock(
    pg_catalog.hashtextextended('signed:' || p_device_id::TEXT, 0)
  );
  WITH next_ts AS (
    SELECT GREATEST(
      FLOOR(EXTRACT(EPOCH FROM now()))::BIGINT::u64,
      COALESCE(
        (SELECT MAX(s.ts) FROM public.iam_signed AS s WHERE s.device_id = p_device_id AND s.ts > 0::u64),
        0::u64
      ) + 1::u64
    ) AS ts
  )
  INSERT INTO public.iam_signed (device_id, uid, ts)
  SELECT p_device_id, p_uid, next_ts.ts
  FROM next_ts
  ON CONFLICT (device_id, uid) DO UPDATE
  SET ts = EXCLUDED.ts
  RETURNING ts;
$$;
