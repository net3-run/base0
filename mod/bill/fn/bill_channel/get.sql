CREATE OR REPLACE FUNCTION bill_channel_get(p_id u64)
RETURNS TABLE(label TEXT, enabled u8)
LANGUAGE sql STABLE
AS $$
  SELECT c.label, c.enabled FROM public.bill_channel AS c WHERE c.id = p_id;
$$;
