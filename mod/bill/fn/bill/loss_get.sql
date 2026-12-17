-- Only a valid, visible pair defaults to zero. A missing or unauthorized scope returns no row.
CREATE OR REPLACE FUNCTION bill_loss_get(p_actor u64, p_org_id u64, p_channel_id u64, p_paid_code TEXT)
RETURNS TABLE(loss_ppm u32)
LANGUAGE sql STABLE
AS $$
  SELECT COALESCE((SELECT l.loss_ppm FROM public.bill_loss AS l
    WHERE l.org_id = p_org_id AND l.channel_id = p_channel_id AND l.paid_code = p_paid_code), 0::u32)
  FROM public.org AS o
  WHERE o.id = p_org_id AND p_channel_id > 0::u64
    AND EXISTS(SELECT 1 FROM public.bill_channel WHERE id = p_channel_id AND enabled = 1::u8)
    AND EXISTS(SELECT 1 FROM public.bill_channel_currency WHERE channel_id = p_channel_id AND paid_code = p_paid_code AND enabled = 1::u8)
    AND EXISTS(SELECT 1 FROM public.fx_currency WHERE code = p_paid_code AND enabled = 1::u8)
    AND (o.owner_uid = p_actor
      OR EXISTS(SELECT 1 FROM public.org_member WHERE org_id = p_org_id AND uid = p_actor AND role = 2::u8));
$$;
