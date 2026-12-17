-- Membership grants a summary, never a receipt, policy, project list or payment credential.
-- @stream
CREATE OR REPLACE FUNCTION bill_spend(p_actor u64, p_period u32)
RETURNS TABLE(org_id u64, name TEXT, currency TEXT, minor_digits u8, end_ms u64, final_minor u128, as_of_ms u64, estimated_minor u128)
LANGUAGE sql STABLE
AS $$
  SELECT m.org_id,
    COALESCE((SELECT o.name FROM public.org AS o WHERE o.id = m.org_id), ''),
    COALESCE((SELECT f.code FROM public.bill_policy AS p, public.fx_currency AS f WHERE f.id = p.currency_id AND p.org_id = m.org_id AND p.period = p_period), ''),
    COALESCE((SELECT f.minor_digits FROM public.bill_policy AS p, public.fx_currency AS f WHERE f.id = p.currency_id AND p.org_id = m.org_id AND p.period = p_period), 0::u8),
    COALESCE((SELECT s.end_ms FROM public.bill_statement AS s WHERE s.org_id = m.org_id AND s.period = p_period), 0::u64),
    COALESCE((SELECT s.amount_minor FROM public.bill_statement AS s WHERE s.org_id = m.org_id AND s.period = p_period), 0::u128),
    COALESCE((SELECT p.as_of_ms FROM public.bill_policy AS p WHERE p.org_id = m.org_id AND p.period = p_period
      AND NOT EXISTS(SELECT 1 FROM public.org_project_db AS d
        WHERE d.org_id = m.org_id AND d.id > p.binding_id AND d.first_period <= p_period)
      AND NOT EXISTS(SELECT 1 FROM public.bill_usage AS b
        WHERE b.org_id = m.org_id AND b.period = p_period AND b.id > p.last_id)), 0::u64),
    COALESCE((SELECT p.estimated_minor FROM public.bill_policy AS p WHERE p.org_id = m.org_id AND p.period = p_period), 0::u128)
  FROM public.org_member AS m WHERE m.uid = p_actor ORDER BY m.org_id ASC;
$$;
