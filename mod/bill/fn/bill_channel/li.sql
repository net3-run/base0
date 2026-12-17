-- @stream
CREATE OR REPLACE FUNCTION bill_channel_li()
RETURNS TABLE(id u64, label TEXT, enabled u8)
LANGUAGE sql STABLE
AS $$
  SELECT c.id, c.label, c.enabled FROM public.bill_channel AS c ORDER BY c.id ASC;
$$;
