CREATE FUNCTION item_add(p_id u64)
RETURNS void
LANGUAGE sql
AS $$
  INSERT INTO item (id) VALUES (p_id);
$$;
