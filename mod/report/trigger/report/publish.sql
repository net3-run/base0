CREATE OR REPLACE FUNCTION report_publish_apply(
  p_site_id u64, p_org_id u64, p_period u32, p_statement_id u64, p_end_ms u64,
  p_cpu_us u128, p_live_byte u64, p_byte_day u128, p_amount_minor u128, p_currency TEXT
)
RETURNS u64
LANGUAGE sql
AS $$
  WITH valid AS (
    SELECT p_period AS period WHERE EXISTS(
      SELECT 1 FROM public.report_owner WHERE slot = 1::u8 AND site_id = p_site_id AND org_id = p_org_id
    )
  )
  INSERT INTO public.report_month (period, statement_id, end_ms, cpu_us, live_byte, byte_day, amount_minor, currency)
  SELECT valid.period, p_statement_id, p_end_ms, p_cpu_us, p_live_byte, p_byte_day, p_amount_minor, p_currency FROM valid
  ON CONFLICT (period) DO UPDATE SET period = EXCLUDED.period
  WHERE public.report_month.statement_id = EXCLUDED.statement_id AND public.report_month.end_ms = EXCLUDED.end_ms
    AND public.report_month.cpu_us = EXCLUDED.cpu_us AND public.report_month.live_byte = EXCLUDED.live_byte
    AND public.report_month.byte_day = EXCLUDED.byte_day AND public.report_month.amount_minor = EXCLUDED.amount_minor
    AND public.report_month.currency = EXCLUDED.currency
  RETURNING id;
$$;
