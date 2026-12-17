-- Atomically remove a client device credential and its active/historical session slots.
CREATE OR REPLACE FUNCTION iam_device_rm_apply(p_device_id u64)
RETURNS bool
LANGUAGE sql
AS $$
  WITH
    _rm_signed AS (DELETE FROM public.iam_signed WHERE device_id = p_device_id
      AND EXISTS(SELECT 1 FROM public.iam_device WHERE id = p_device_id)),
    r AS (
      DELETE FROM public.iam_device
      WHERE id = p_device_id
      RETURNING 1
    )
  SELECT EXISTS(SELECT 1 FROM r);
$$;
