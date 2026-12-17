-- A lower priority number is tried first. Approval also allows reprioritization.
CREATE OR REPLACE FUNCTION bill_method_approve_apply(p_actor u64, p_org_id u64, p_id u64, p_priority u32)
RETURNS bool LANGUAGE sql AS $$
  SELECT pg_catalog.pg_advisory_xact_lock(pg_catalog.hashtextextended('org:' || p_org_id::TEXT, 0));
  WITH changed AS (
    UPDATE public.bill_link SET owner_uid = p_actor, priority = p_priority
    WHERE id = p_id AND org_id = p_org_id AND p_priority > 0::u32
      AND EXISTS(SELECT 1 FROM public.org WHERE id = p_org_id AND owner_uid = p_actor)
      AND EXISTS(SELECT 1 FROM public.org_member AS m WHERE m.id = bill_link.member_id AND m.org_id = p_org_id AND m.uid = bill_link.uid)
      AND EXISTS(SELECT 1 FROM public.fx_currency WHERE code = bill_link.currency AND enabled = 1::u8)
      AND EXISTS(SELECT 1 FROM public.bill_method AS pm WHERE pm.id = bill_link.method_id AND pm.uid = bill_link.uid AND pm.active = 1::u8
        AND EXISTS(SELECT 1 FROM public.bill_channel WHERE id = pm.channel_id AND enabled = 1::u8)
        AND EXISTS(SELECT 1 FROM public.bill_channel_currency WHERE channel_id = pm.channel_id AND paid_code = bill_link.currency AND enabled = 1::u8))
    RETURNING 1
  )
  SELECT EXISTS(SELECT 1 FROM changed);
$$;
