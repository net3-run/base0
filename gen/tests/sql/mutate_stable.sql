CREATE FUNCTION mutate_stable(p_name TEXT) RETURNS u64 LANGUAGE sql STABLE AS $$ INSERT INTO uid (name) VALUES (p_name) RETURNING id; $$;
