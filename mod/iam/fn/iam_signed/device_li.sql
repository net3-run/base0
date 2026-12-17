-- List active devices for p_uid deterministically.
-- @bounded
CREATE OR REPLACE FUNCTION iam_signed_device_li(p_uid u64)
RETURNS TABLE(device_id u64, ts u64)
LANGUAGE sql
STABLE
AS $$
  SELECT s.device_id, s.ts
  FROM public.iam_signed AS s
  WHERE s.uid = p_uid
    AND s.ts > 0::u64
  ORDER BY s.ts DESC, s.id DESC;
$$;
