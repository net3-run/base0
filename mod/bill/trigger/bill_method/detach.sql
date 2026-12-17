-- Serialize against every new association, including pending offers.
CREATE OR REPLACE FUNCTION bill_method_detach_apply(p_actor u64, p_method_id u64)
RETURNS bool LANGUAGE sql AS $$
  SELECT pg_catalog.pg_advisory_xact_lock(pg_catalog.hashtextextended('method:' || p_method_id::TEXT, 0));
  WITH changed AS (
    UPDATE public.bill_method SET active = 0::u8
    WHERE id = p_method_id AND uid = p_actor AND active = 1::u8
      AND NOT EXISTS(SELECT 1 FROM public.bill_link WHERE method_id = p_method_id)
    RETURNING 1
  )
  SELECT EXISTS(SELECT 1 FROM changed);
$$;
