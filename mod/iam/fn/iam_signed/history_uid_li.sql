-- List historical signed-out accounts on p_device_id.
-- @bounded
-- @max_limit 4096
CREATE OR REPLACE FUNCTION iam_signed_history_uid_li(p_device_id u64)
RETURNS SETOF u64
LANGUAGE sql
STABLE
AS $$
  SELECT s.uid
  FROM public.iam_signed AS s
  WHERE s.device_id = p_device_id
    AND s.ts = 0::u64
  ORDER BY s.id DESC;
$$;
