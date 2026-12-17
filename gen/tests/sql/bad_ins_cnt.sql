CREATE FUNCTION bad_ins_cnt(p_name TEXT)
RETURNS void
LANGUAGE sql
AS $$
  INSERT INTO uid (id, name) VALUES (1::u64);
$$;
