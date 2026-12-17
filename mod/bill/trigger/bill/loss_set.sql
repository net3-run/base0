-- An explicit zero resets this pair to the default.
CREATE OR REPLACE FUNCTION bill_loss_set_apply(p_actor u64, p_org_id u64, p_channel_id u64, p_paid_code TEXT, p_loss_ppm u32)
RETURNS u64
LANGUAGE sql
AS $$
  SELECT pg_catalog.pg_advisory_xact_lock(pg_catalog.hashtextextended('org:' || p_org_id::TEXT, 0));
  WITH allowed AS (
    SELECT p_org_id AS org_id
    WHERE p_channel_id > 0::u64 AND p_loss_ppm < 1000000::u32
      AND EXISTS(SELECT 1 FROM public.org WHERE id = p_org_id AND owner_uid = p_actor)
      AND EXISTS(SELECT 1 FROM public.bill_channel WHERE id = p_channel_id AND enabled = 1::u8)
      AND EXISTS(SELECT 1 FROM public.bill_channel_currency WHERE channel_id = p_channel_id AND paid_code = p_paid_code AND enabled = 1::u8)
      AND EXISTS(SELECT 1 FROM public.fx_currency WHERE code = p_paid_code AND enabled = 1::u8)
  )
  INSERT INTO public.bill_loss (org_id, channel_id, paid_code, loss_ppm)
  SELECT allowed.org_id, p_channel_id, p_paid_code, p_loss_ppm FROM allowed
  ON CONFLICT (org_id, channel_id, paid_code) DO UPDATE SET loss_ppm = EXCLUDED.loss_ppm
  RETURNING id;
$$;
