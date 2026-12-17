CREATE FUNCTION uid_seed(p_id u64, p_name TEXT) RETURNS void LANGUAGE sql AS $$ INSERT INTO uid (id, name) VALUES (p_id, p_name) ON CONFLICT (id) DO NOTHING; $$;
