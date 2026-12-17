-- Server-side provisioning only. Replaying a reference cannot reactivate a disabled channel.
CREATE OR REPLACE FUNCTION bill_channel_add_apply(p_merchant_ref TEXT, p_label TEXT)
RETURNS u64
LANGUAGE sql
AS $$
  WITH valid AS (
    SELECT p_label AS label WHERE p_label <> '' AND p_merchant_ref <> ''
  )
  INSERT INTO public.bill_channel (merchant_ref, label)
  SELECT p_merchant_ref, valid.label FROM valid
  ON CONFLICT (merchant_ref) DO SELECT RETURNING id;
$$;
