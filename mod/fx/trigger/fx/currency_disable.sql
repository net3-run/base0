CREATE OR REPLACE FUNCTION fx_currency_disable_apply(p_id u64)
RETURNS bool
LANGUAGE sql
AS $$
  WITH r AS (
    UPDATE public.fx_currency SET enabled = 0::u8
    WHERE id = p_id AND enabled = 1::u8 RETURNING 1
  )
  SELECT EXISTS(SELECT 1 FROM r);
$$;
