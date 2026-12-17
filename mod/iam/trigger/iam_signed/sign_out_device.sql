-- audit count
-- Sign out all active accounts on p_device_id, returning deactivated count.
CREATE OR REPLACE FUNCTION iam_signed_sign_out_device_apply(p_device_id u64)
RETURNS u64
LANGUAGE sql
AS $$
  WITH r AS (
    UPDATE public.iam_signed
    SET ts = 0::u64
    WHERE device_id = p_device_id
      AND ts > 0::u64
    RETURNING 1
  )
  SELECT count(*)::bigint::u64 FROM r;
$$;
