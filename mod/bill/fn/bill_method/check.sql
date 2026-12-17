-- Trusted worker only. Recheck the selected authorization immediately before each attempt.
CREATE OR REPLACE FUNCTION bill_method_check(p_org_id u64, p_id u64, p_currency TEXT, p_amount_minor u64)
RETURNS TABLE(method_id u64, channel_id u64, vault_ref TEXT)
LANGUAGE sql STABLE AS $$
  SELECT m.id, m.channel_id, m.vault_ref FROM public.bill_link AS l, public.bill_method AS m
  WHERE l.id = p_id AND l.org_id = p_org_id AND l.owner_uid > 0::u64
    AND l.currency = p_currency AND p_amount_minor > 0::u64 AND l.cap_minor >= p_amount_minor
    AND m.id = l.method_id AND m.uid = l.uid AND m.active = 1::u8
    AND EXISTS(SELECT 1 FROM public.org WHERE id = p_org_id AND owner_uid = l.owner_uid)
    AND EXISTS(SELECT 1 FROM public.org_member WHERE id = l.member_id AND org_id = p_org_id AND uid = l.uid)
    AND EXISTS(SELECT 1 FROM public.bill_channel WHERE id = m.channel_id AND enabled = 1::u8)
    AND EXISTS(SELECT 1 FROM public.fx_currency WHERE code = p_currency AND enabled = 1::u8)
    AND EXISTS(SELECT 1 FROM public.bill_channel_currency WHERE channel_id = m.channel_id AND paid_code = p_currency AND enabled = 1::u8);
$$;
