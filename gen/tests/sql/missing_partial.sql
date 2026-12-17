CREATE FUNCTION active_bad(p_d u64) RETURNS u64 LANGUAGE sql STABLE AS $$ SELECT s.uid FROM signed AS s WHERE s.ts > 1::u64; $$;
