-- @stream
CREATE OR REPLACE FUNCTION bill_method_li(p_actor u64)
RETURNS TABLE(id u64, channel_id u64, label TEXT, active u8)
LANGUAGE sql STABLE AS $$
  SELECT m.id, m.channel_id, m.label, m.active
  FROM public.bill_method AS m WHERE m.uid = p_actor ORDER BY m.id ASC;
$$;
