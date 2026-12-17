CREATE FUNCTION find_by_name(p_name TEXT) RETURNS u64 LANGUAGE sql STABLE AS $$ SELECT u.id FROM uid AS u WHERE u.name = p_name; $$;
