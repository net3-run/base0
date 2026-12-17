-- Hot-path auth lookup for the currently active uid on p_device_id.
CREATE OR REPLACE FUNCTION iam_signed_cur_uid(p_device_id u64)
RETURNS u64
LANGUAGE sql
STABLE
AS $$
  SELECT s.uid
  FROM public.iam_signed AS s
  WHERE s.device_id = p_device_id
    AND s.ts > 0::u64
  ORDER BY s.ts DESC, s.id DESC
  LIMIT 1;
$$;
