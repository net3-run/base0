-- Cache only reconciled totals. Published statements take precedence.
CREATE OR REPLACE FUNCTION bill_estimate_apply(p_org_id u64, p_period u32, p_as_of_ms u64, p_amount_minor u128, p_last_id u64, p_binding_id u64)
RETURNS bool
LANGUAGE sql
AS $$
  SELECT pg_catalog.pg_advisory_xact_lock(pg_catalog.hashtextextended('org:' || p_org_id::TEXT, 0));
  WITH changed AS (
    UPDATE public.bill_policy SET as_of_ms = p_as_of_ms, estimated_minor = p_amount_minor, last_id = p_last_id, binding_id = p_binding_id
    WHERE org_id = p_org_id AND period = p_period AND as_of_ms <= p_as_of_ms
      AND NOT EXISTS(SELECT 1 FROM public.bill_usage WHERE period = p_period AND org_id = p_org_id AND id > p_last_id)
      AND NOT EXISTS(SELECT 1 FROM public.org_project_db AS d
        WHERE d.org_id = p_org_id AND d.id > p_binding_id AND d.first_period <= p_period)
      AND NOT EXISTS(SELECT 1 FROM public.bill_statement WHERE org_id = p_org_id AND period = p_period)
    RETURNING 1
  )
  SELECT EXISTS(SELECT 1 FROM changed);
$$;
