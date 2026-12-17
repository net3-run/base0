CREATE OR REPLACE FUNCTION bill_channel_currency_set_apply(p_channel_id u64, p_paid_code TEXT, p_enabled u8)
RETURNS u64
LANGUAGE sql
AS $$
  WITH valid AS (
    SELECT p_channel_id AS channel_id
    WHERE (p_enabled = 1::u8 OR (p_enabled = 0::u8 AND EXISTS(
      SELECT 1 FROM public.bill_channel_currency WHERE channel_id = p_channel_id AND paid_code = p_paid_code
    )))
      AND EXISTS(SELECT 1 FROM public.bill_channel WHERE id = p_channel_id)
      AND EXISTS(SELECT 1 FROM public.fx_currency WHERE code = p_paid_code)
  )
  INSERT INTO public.bill_channel_currency (channel_id, paid_code, enabled)
  SELECT valid.channel_id, p_paid_code, p_enabled FROM valid
  ON CONFLICT (channel_id, paid_code) DO UPDATE SET enabled = EXCLUDED.enabled RETURNING id;
$$;
