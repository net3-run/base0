-- Read the last reconciled total for the drill-down. Zero time means pending.
CREATE OR REPLACE FUNCTION bill_current(p_org_id u64, p_period u32)
RETURNS TABLE(as_of_ms u64, amount_minor u128, last_id u64)
LANGUAGE sql STABLE AS $$
  SELECT COALESCE((SELECT s.end_ms FROM public.bill_statement AS s WHERE s.org_id = p_org_id AND s.period = p_period), p.as_of_ms),
    COALESCE((SELECT s.amount_minor FROM public.bill_statement AS s WHERE s.org_id = p_org_id AND s.period = p_period), p.estimated_minor),
    COALESCE((SELECT s.last_id FROM public.bill_statement AS s WHERE s.org_id = p_org_id AND s.period = p_period), p.last_id)
  FROM public.bill_policy AS p WHERE p.org_id = p_org_id AND p.period = p_period
    AND (EXISTS(SELECT 1 FROM public.bill_statement AS s WHERE s.org_id = p_org_id AND s.period = p_period)
      OR (NOT EXISTS(SELECT 1 FROM public.org_project_db AS d
          WHERE d.org_id = p_org_id AND d.id > p.binding_id AND d.first_period <= p_period)
        AND NOT EXISTS(SELECT 1 FROM public.bill_usage AS b
          WHERE b.org_id = p_org_id AND b.period = p_period AND b.id > p.last_id)));
$$;
