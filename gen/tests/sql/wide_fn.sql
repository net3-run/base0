CREATE FUNCTION wide_add(p_id u64, p_grp u32, p_score i128, p_tag u128, p_code text)
RETURNS u64 LANGUAGE sql AS $$
  INSERT INTO wide (id, grp, score, tag, code)
  VALUES (p_id, p_grp, p_score, p_tag, p_code) RETURNING id;
$$;

CREATE FUNCTION wide_page(p_grp u32, p_score i128, p_id u64, p_lim bigint)
RETURNS TABLE(id u64, score i128, tag u128) LANGUAGE sql STABLE AS $$
  SELECT w.id, w.score, w.tag FROM wide w
  WHERE w.grp = p_grp AND (w.score, w.id) < (p_score, p_id)
  ORDER BY w.grp, w.score DESC, w.id DESC LIMIT p_lim;
$$;

CREATE FUNCTION wide_max(p_grp u32, p_end i128)
RETURNS i128 LANGUAGE sql STABLE AS $$
  SELECT max(score) FROM wide WHERE grp = p_grp AND score < p_end;
$$;

CREATE FUNCTION wide_min(p_grp u32)
RETURNS i128 LANGUAGE sql STABLE AS $$
  SELECT min(score) FROM wide WHERE grp = p_grp;
$$;

CREATE FUNCTION wide_retag(p_grp u32, p_tag u128)
RETURNS bigint LANGUAGE sql AS $$
  WITH r AS (UPDATE wide SET tag = p_tag WHERE grp = p_grp RETURNING 1)
  SELECT count(*) FROM r;
$$;

CREATE FUNCTION wide_conflict(p_grp u32, p_code text)
RETURNS bigint LANGUAGE sql AS $$
  WITH r AS (UPDATE wide SET code = p_code, tag = 0::u128 WHERE grp = p_grp RETURNING 1)
  SELECT count(*) FROM r;
$$;

CREATE FUNCTION wide_drop(p_grp u32)
RETURNS bigint LANGUAGE sql AS $$
  WITH r AS (DELETE FROM wide WHERE grp = p_grp RETURNING 1)
  SELECT count(*) FROM r;
$$;

CREATE FUNCTION calc_u8_add(a u8, b u8)
RETURNS u8 LANGUAGE sql STABLE AS $$
  SELECT a + b;
$$;

CREATE FUNCTION calc_u8_sub(a u8, b u8)
RETURNS u8 LANGUAGE sql STABLE AS $$
  SELECT a - b;
$$;

CREATE FUNCTION calc_u32_add(a u32, b u32)
RETURNS u32 LANGUAGE sql STABLE AS $$
  SELECT a + b;
$$;

CREATE FUNCTION calc_u32_sub(a u32, b u32)
RETURNS u32 LANGUAGE sql STABLE AS $$
  SELECT a - b;
$$;

CREATE FUNCTION calc_u64_add(a u64, b u64)
RETURNS u64 LANGUAGE sql STABLE AS $$
  SELECT a + b;
$$;

CREATE FUNCTION calc_u64_sub(a u64, b u64)
RETURNS u64 LANGUAGE sql STABLE AS $$
  SELECT a - b;
$$;

CREATE FUNCTION calc_bigint_add(a bigint, b bigint)
RETURNS bigint LANGUAGE sql STABLE AS $$
  SELECT a + b;
$$;

CREATE FUNCTION calc_bigint_sub(a bigint, b bigint)
RETURNS bigint LANGUAGE sql STABLE AS $$
  SELECT a - b;
$$;

CREATE FUNCTION calc_u128_add(a u128, b u128)
RETURNS u128 LANGUAGE sql STABLE AS $$
  SELECT a + b;
$$;

CREATE FUNCTION calc_u128_sub(a u128, b u128)
RETURNS u128 LANGUAGE sql STABLE AS $$
  SELECT a - b;
$$;

CREATE FUNCTION calc_i128_add(a i128, b i128)
RETURNS i128 LANGUAGE sql STABLE AS $$
  SELECT a + b;
$$;

CREATE FUNCTION calc_i128_sub(a i128, b i128)
RETURNS i128 LANGUAGE sql STABLE AS $$
  SELECT a - b;
$$;

CREATE FUNCTION narrow(a i128)
RETURNS bigint LANGUAGE sql STABLE AS $$
  SELECT a::bigint;
$$;

CREATE FUNCTION widen(a bigint)
RETURNS i128 LANGUAGE sql STABLE AS $$
  SELECT a::i128;
$$;

CREATE FUNCTION wide_count(p_grp u32, p_score i128)
RETURNS bigint LANGUAGE sql STABLE AS $$
  SELECT count(*) FROM wide WHERE grp = p_grp AND score >= p_score;
$$;

CREATE FUNCTION wide_top(p_grp u32, p_lim bigint)
RETURNS TABLE(id u64, tag u128) LANGUAGE sql STABLE AS $$
  SELECT w.id, w.tag FROM wide w WHERE w.grp = p_grp ORDER BY w.tag DESC, w.id LIMIT p_lim;
$$;

CREATE FUNCTION wide_one(p_grp u32, p_lim bigint)
RETURNS u64 LANGUAGE sql STABLE AS $$
  SELECT (SELECT id FROM wide WHERE grp = p_grp ORDER BY tag DESC, id LIMIT p_lim);
$$;

CREATE FUNCTION wide_low()
RETURNS i128 LANGUAGE sql STABLE AS $$
  SELECT '-170141183460469231731687303715884105728'::i128;
$$;

CREATE FUNCTION wide_flag(a bigint, b bigint)
RETURNS bool LANGUAGE sql STABLE AS $$
  SELECT coalesce(a > b, false);
$$;

CREATE FUNCTION wide_has(p_grp u32)
RETURNS bool LANGUAGE sql STABLE AS $$
  SELECT EXISTS(SELECT 1 FROM wide WHERE grp = p_grp);
$$;

CREATE FUNCTION wide_has_code(p_code text)
RETURNS bool LANGUAGE sql STABLE AS $$
  SELECT EXISTS(SELECT 1 FROM wide WHERE code = p_code);
$$;

CREATE FUNCTION wide_has_count(p_grp u32)
RETURNS bool LANGUAGE sql STABLE AS $$
  SELECT EXISTS(SELECT count(*) FROM wide WHERE grp = p_grp);
$$;

CREATE FUNCTION wide_match(p_id u64, p_grp u32)
RETURNS bigint LANGUAGE sql AS $$
  WITH r AS (UPDATE wide AS w SET tag = 1::u128 FROM wide AS other
             WHERE w.id = p_id AND other.grp = p_grp RETURNING 1)
  SELECT count(*) FROM r;
$$;

CREATE FUNCTION wide_drop_checked(p_grp u32, p_inc i128)
RETURNS bigint LANGUAGE sql AS $$
  WITH r AS (DELETE FROM wide WHERE grp = p_grp AND score + p_inc > score RETURNING 1)
  SELECT count(*) FROM r;
$$;

CREATE FUNCTION wide_strict_gt(a bigint, b bigint)
RETURNS bool LANGUAGE sql STRICT STABLE AS $$
  SELECT a > b;
$$;

CREATE FUNCTION wide_page_off(p_grp u32, p_lim bigint, p_off bigint)
RETURNS TABLE(id u64, score i128) LANGUAGE sql STABLE AS $$
  SELECT w.id, w.score FROM wide AS w WHERE w.grp = p_grp
  ORDER BY w.score DESC, w.id DESC LIMIT p_lim OFFSET p_off;
$$;

CREATE FUNCTION wide_sum_grp(p_grp u32)
RETURNS bigint LANGUAGE sql STABLE AS $$
  SELECT sum(grp)::bigint FROM wide WHERE grp = p_grp;
$$;

CREATE FUNCTION wide_total()
RETURNS bigint LANGUAGE sql STABLE AS $$
  SELECT count(*) FROM wide;
$$;

-- @bounded
CREATE FUNCTION wide_distinct_grp()
RETURNS SETOF u32 LANGUAGE sql STABLE AS $$
  SELECT DISTINCT grp FROM wide ORDER BY grp ASC;
$$;

CREATE FUNCTION wide_in_grp(p_id u64, p_g1 u32, p_g2 u32)
RETURNS TABLE(in_hit bool, not_in_null bool) LANGUAGE sql STABLE AS $$
  SELECT grp IN (p_g1, p_g2), grp NOT IN (p_g1, NULL::u32) FROM wide WHERE id = p_id;
$$;

-- @bounded
CREATE FUNCTION wide_or_union(p_g1 u32, p_code text)
RETURNS SETOF u64 LANGUAGE sql STABLE AS $$
  SELECT id FROM wide WHERE grp = p_g1 OR code = p_code ORDER BY id ASC;
$$;
