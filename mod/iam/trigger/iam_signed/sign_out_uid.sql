-- audit count
-- Force sign out p_uid across all active devices, returning deactivated count.
CREATE OR REPLACE FUNCTION iam_signed_sign_out_uid_apply(p_uid u64)
RETURNS u64
LANGUAGE sql
AS $$
  WITH r AS (
    UPDATE public.iam_signed
    SET ts = 0::u64
    WHERE uid = p_uid
      AND ts > 0::u64
    RETURNING 1
  )
  SELECT count(*)::bigint::u64 FROM r;
$$;
