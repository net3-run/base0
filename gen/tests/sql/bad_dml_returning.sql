CREATE FUNCTION bad_dml_returning(p_id u64)
RETURNS TEXT
LANGUAGE sql
AS $$
  DELETE FROM uid WHERE id = p_id RETURNING name;
$$;
