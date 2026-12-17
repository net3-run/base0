CREATE FUNCTION bad_ins_select_where(p_name TEXT)
RETURNS void
LANGUAGE sql
AS $$
  WITH x AS (SELECT p_name AS n)
  INSERT INTO uid (name) SELECT x.n FROM x WHERE x.n <> '';
$$;
