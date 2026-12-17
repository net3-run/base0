CREATE OR REPLACE FUNCTION bill_policy_limit_apply(p_actor u64, p_org_id u64, p_period u32, p_limited u8, p_cap_minor u64)
RETURNS bool
LANGUAGE sql
AS $$
  SELECT pg_catalog.pg_advisory_xact_lock(pg_catalog.hashtextextended('org:' || p_org_id::TEXT, 0));
  WITH changed AS (
    UPDATE public.bill_policy SET limited = p_limited, cap_minor = p_cap_minor
    WHERE org_id = p_org_id AND period = p_period AND free = 0::u8
      AND (p_limited = 1::u8 OR (p_limited = 0::u8 AND p_cap_minor = 0::u64))
      AND EXISTS(SELECT 1 FROM public.org WHERE id = p_org_id AND owner_uid = p_actor)
      AND NOT EXISTS(SELECT 1 FROM public.bill_statement WHERE org_id = p_org_id AND period = p_period)
    RETURNING 1
  )
  SELECT EXISTS(SELECT 1 FROM changed);
$$;
