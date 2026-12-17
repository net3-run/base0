-- @stream
CREATE OR REPLACE FUNCTION bill_method_linked(p_actor u64, p_method_id u64)
RETURNS TABLE(id u64, org_id u64, owner_uid u64, priority u32, currency TEXT, cap_minor u64)
LANGUAGE sql STABLE AS $$
  SELECT l.id, l.org_id, l.owner_uid, l.priority, l.currency, l.cap_minor
  FROM public.bill_link AS l WHERE l.method_id = p_method_id AND l.uid = p_actor ORDER BY l.id ASC;
$$;
