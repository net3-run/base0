-- @stream
CREATE OR REPLACE FUNCTION bill_method_queue(p_actor u64, p_org_id u64)
RETURNS TABLE(priority u32, id u64, uid u64, method_id u64, owner_uid u64, currency TEXT, cap_minor u64, label TEXT)
LANGUAGE sql STABLE AS $$
  SELECT l.priority, l.id, l.uid, l.method_id, l.owner_uid, l.currency, l.cap_minor,
    COALESCE((SELECT m.label FROM public.bill_method AS m WHERE m.id = l.method_id), '')
  FROM public.bill_link AS l WHERE l.org_id = p_org_id
    AND EXISTS(SELECT 1 FROM public.org WHERE id = p_org_id AND owner_uid = p_actor)
  ORDER BY l.priority ASC, l.id ASC;
$$;
