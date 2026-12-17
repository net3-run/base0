-- List active accounts on p_device_id (most recent first).
-- @bounded
-- @max_limit 4096
CREATE OR REPLACE FUNCTION iam_signed_uid_li(p_device_id u64)
RETURNS TABLE(uid u64, ts u64)
LANGUAGE sql
STABLE
AS $$
  SELECT s.uid, s.ts
  FROM public.iam_signed AS s
  WHERE s.device_id = p_device_id
    AND s.ts > 0::u64
  ORDER BY s.ts DESC, s.id DESC;
$$;
