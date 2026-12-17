-- @stream
CREATE OR REPLACE FUNCTION bill_history(p_actor u64, p_org_id u64)
RETURNS TABLE(period u32, id u64, currency TEXT, minor_digits u8, amount_minor u128, end_ms u64, cpu_us u128, live_byte u64, byte_day u128)
LANGUAGE sql STABLE
AS $$
  SELECT s.period, s.id,
    COALESCE((SELECT f.code FROM public.bill_policy AS p, public.fx_currency AS f WHERE f.id = p.currency_id AND p.id = s.policy_id), ''),
    COALESCE((SELECT f.minor_digits FROM public.bill_policy AS p, public.fx_currency AS f WHERE f.id = p.currency_id AND p.id = s.policy_id), 0::u8),
    s.amount_minor, s.end_ms, s.cpu_us, s.live_byte, s.byte_day
  FROM public.bill_statement AS s
  WHERE s.org_id = p_org_id AND (
    EXISTS(SELECT 1 FROM public.org AS o WHERE o.id = p_org_id AND o.owner_uid = p_actor)
    OR EXISTS(SELECT 1 FROM public.org_member AS m WHERE m.org_id = p_org_id AND m.uid = p_actor AND m.role >= 2::u8)
  )
  ORDER BY s.period DESC;
$$;
