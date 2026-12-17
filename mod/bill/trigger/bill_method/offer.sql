CREATE OR REPLACE FUNCTION bill_method_offer_apply(p_actor u64, p_org_id u64, p_method_id u64, p_member_id u64, p_currency TEXT, p_cap_minor u64)
RETURNS u64 LANGUAGE sql AS $$
  SELECT pg_catalog.pg_advisory_xact_lock(pg_catalog.hashtextextended('method:' || p_method_id::TEXT, 0));
  WITH valid AS (
    SELECT p_member_id AS member_id
    WHERE p_cap_minor > 0::u64 AND EXISTS(SELECT 1 FROM public.org_member WHERE id = p_member_id AND uid = p_actor AND org_id = p_org_id)
      AND EXISTS(SELECT 1 FROM public.bill_method AS m WHERE m.id = p_method_id AND m.uid = p_actor AND m.active = 1::u8
        AND EXISTS(SELECT 1 FROM public.bill_channel WHERE id = m.channel_id AND enabled = 1::u8)
        AND EXISTS(SELECT 1 FROM public.bill_channel_currency WHERE channel_id = m.channel_id AND paid_code = p_currency AND enabled = 1::u8))
      AND EXISTS(SELECT 1 FROM public.fx_currency WHERE code = p_currency AND enabled = 1::u8)
  )
  INSERT INTO public.bill_link (org_id, method_id, uid, member_id, currency, cap_minor)
  SELECT p_org_id, p_method_id, p_actor, valid.member_id, p_currency, p_cap_minor FROM valid
  ON CONFLICT (org_id, method_id) DO UPDATE SET uid = EXCLUDED.uid
  WHERE public.bill_link.uid = EXCLUDED.uid AND public.bill_link.member_id = EXCLUDED.member_id
    AND public.bill_link.currency = EXCLUDED.currency AND public.bill_link.cap_minor = EXCLUDED.cap_minor
  RETURNING id;
$$;
