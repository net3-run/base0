CREATE FUNCTION dup_eq(p_a u64, p_b u64)
RETURNS u64
LANGUAGE sql
STABLE
AS $$
  SELECT id FROM uid WHERE id = p_a AND id = p_b;
$$;
