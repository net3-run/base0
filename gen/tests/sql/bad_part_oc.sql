CREATE FUNCTION bad_part_oc(p_d u64, p_u u64)
RETURNS void
LANGUAGE sql
AS $$
  INSERT INTO signed (device_id, uid, ts)
  VALUES (p_d, p_u, 1::u64)
  ON CONFLICT (device_id) DO NOTHING;
$$;
