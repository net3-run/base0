CREATE OR REPLACE FUNCTION report_owner()
RETURNS TABLE(site_id u64, org_id u64)
LANGUAGE sql STABLE
AS $$
  SELECT o.site_id, o.org_id FROM public.report_owner AS o WHERE o.slot = 1::u8;
$$;
