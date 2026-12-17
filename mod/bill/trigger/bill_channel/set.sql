CREATE OR REPLACE FUNCTION bill_channel_set_apply(p_id u64, p_label TEXT, p_enabled u8)
RETURNS bool
LANGUAGE sql
AS $$
  WITH changed AS (
    UPDATE public.bill_channel SET label = p_label, enabled = p_enabled
    WHERE id = p_id AND p_label <> '' AND p_enabled <= 1::u8 RETURNING 1
  )
  SELECT EXISTS(SELECT 1 FROM changed);
$$;
