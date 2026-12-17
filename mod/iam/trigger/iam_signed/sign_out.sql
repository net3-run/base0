-- Sign out a single uid on a device by resetting ts = 0 while preserving history slot.
CREATE OR REPLACE FUNCTION iam_signed_sign_out_apply(p_device_id u64, p_uid u64)
RETURNS bool
LANGUAGE sql
AS $$
  WITH r AS (
    UPDATE public.iam_signed
    SET ts = 0::u64
    WHERE device_id = p_device_id
      AND uid = p_uid
      AND ts > 0::u64
    RETURNING 1
  )
  SELECT EXISTS(SELECT 1 FROM r);
$$;
