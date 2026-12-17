-- @stream
CREATE OR REPLACE FUNCTION bill_share_page(p_usage_id u64, p_as_of_ms u64)
RETURNS TABLE(pos u64, user_id u64, cpu_us u128, live_byte u64, byte_day u128)
LANGUAGE sql STABLE
AS $$
  SELECT s.pos, s.user_id, s.cpu_us, s.live_byte, s.byte_day
  FROM public.bill_share AS s WHERE s.usage_id = p_usage_id AND s.as_of_ms = p_as_of_ms
  ORDER BY s.pos ASC;
$$;
