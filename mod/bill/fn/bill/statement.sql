CREATE OR REPLACE FUNCTION bill_statement(p_actor u64, p_org_id u64, p_period u32)
RETURNS TABLE(id u64, policy_id u64, end_ms u64, cpu_us u128, live_byte u64, byte_day u128, amount_minor u128, source_ref TEXT)
LANGUAGE sql STABLE
AS $$
  SELECT s.id, s.policy_id, s.end_ms, s.cpu_us, s.live_byte, s.byte_day, s.amount_minor, s.source_ref
  FROM public.bill_statement AS s
  WHERE s.org_id = p_org_id AND s.period = p_period AND (
    EXISTS(SELECT 1 FROM public.org WHERE id = p_org_id AND owner_uid = p_actor)
    OR EXISTS(SELECT 1 FROM public.org_member WHERE org_id = p_org_id AND uid = p_actor AND role >= 2::u8)
  );
$$;
