CREATE FUNCTION bad_batch_shadow(p_dev u64)
RETURNS u64
LANGUAGE sql
AS $$
  WITH batch AS (
    SELECT id AS bid FROM signed WHERE device_id = p_dev
  ),
  r AS (
    DELETE FROM signed AS t
    USING batch AS b
    WHERE t.id = b.bid AND EXISTS (SELECT 1 FROM signed AS t WHERE t.id = b.bid)
    RETURNING 1
  )
  SELECT count(*)::bigint::u64 FROM r;
$$;
