-- @bounded
CREATE OR REPLACE FUNCTION bill_loss_li(p_actor u64, p_org_id u64, p_channel_id u64)
RETURNS TABLE(paid_code TEXT, minor_digits u8, loss_ppm u32)
LANGUAGE sql STABLE
AS $$
  SELECT c.code, c.minor_digits, COALESCE((SELECT l.loss_ppm FROM public.bill_loss AS l
    WHERE l.org_id = p_org_id AND l.channel_id = p_channel_id AND l.paid_code = c.code), 0::u32)
  FROM public.org AS o, public.bill_channel AS ch, public.bill_channel_currency AS p, public.fx_currency AS c
  WHERE o.id = p_org_id AND (o.owner_uid = p_actor OR EXISTS(
      SELECT 1 FROM public.org_member WHERE org_id = p_org_id AND uid = p_actor AND role = 2::u8))
    AND ch.id = p_channel_id AND ch.enabled = 1::u8
    AND p.channel_id = ch.id AND p.enabled = 1::u8 AND c.code = p.paid_code AND c.enabled = 1::u8
  ORDER BY p.id ASC;
$$;
