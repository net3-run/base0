CREATE FUNCTION bad_cte_where(p_x u64)
RETURNS u64
LANGUAGE sql
STABLE
AS $$
  WITH c AS (SELECT p_x AS x)
  SELECT c.x FROM c WHERE c.x > 0::u64;
$$;
