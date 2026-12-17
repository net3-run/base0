CREATE FUNCTION bad_batch_extra_filter(p_dev u64, p_uid u64, p_lim BIGINT)
RETURNS u64
LANGUAGE sql
AS $$
  WITH batch AS (
    SELECT id FROM signed WHERE device_id = p_dev AND ts > 0::u64 LIMIT p_lim
  ),
  r AS (
    DELETE FROM signed AS s USING batch AS b WHERE s.id = b.id AND s.uid = p_uid RETURNING 1
  )
  SELECT count(*)::bigint::u64 FROM r;
$$;
