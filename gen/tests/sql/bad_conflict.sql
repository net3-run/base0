CREATE FUNCTION bad_conflict(p_d u64, p_u u64) RETURNS void LANGUAGE sql AS $$ INSERT INTO signed (device_id, uid, ts) VALUES (p_d, p_u, 1::u64) ON CONFLICT (uid) DO UPDATE SET ts = 2::u64; $$;
