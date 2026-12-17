-- Only the trusted worker may confirm a verified vault reference.
CREATE OR REPLACE FUNCTION bill_method_add_apply(p_actor u64, p_channel_id u64, p_vault_ref TEXT, p_label TEXT)
RETURNS u64 LANGUAGE sql AS $$
  SELECT pg_catalog.pg_advisory_xact_lock(pg_catalog.hashtextextended('uid:' || p_actor::TEXT, 0));
  WITH valid AS (
    SELECT p_actor AS uid WHERE p_vault_ref <> '' AND p_label <> ''
      AND EXISTS(SELECT 1 FROM public.iam_uid WHERE id = p_actor)
      AND EXISTS(SELECT 1 FROM public.bill_channel WHERE id = p_channel_id AND enabled = 1::u8)
  )
  INSERT INTO public.bill_method (uid, channel_id, vault_ref, label)
  SELECT valid.uid, p_channel_id, p_vault_ref, p_label FROM valid
  ON CONFLICT (channel_id, vault_ref) DO UPDATE SET uid = EXCLUDED.uid
  WHERE public.bill_method.uid = EXCLUDED.uid AND public.bill_method.active = 1::u8
  RETURNING id;
$$;
