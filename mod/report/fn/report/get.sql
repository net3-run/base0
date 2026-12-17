CREATE OR REPLACE FUNCTION report_get(p_period u32)
RETURNS TABLE(statement_id u64, end_ms u64, cpu_us u128, live_byte u64, byte_day u128, amount_minor u128, currency TEXT)
LANGUAGE sql STABLE
AS $$
  SELECT m.statement_id, m.end_ms, m.cpu_us, m.live_byte, m.byte_day, m.amount_minor, m.currency
  FROM public.report_month AS m WHERE m.period = p_period;
$$;
