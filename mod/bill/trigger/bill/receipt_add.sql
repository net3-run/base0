-- payment_ref is the site-unique merchant and transaction reference, never the webhook event ID.
-- Validate currency identity even for delayed confirmations after a currency was disabled.
CREATE OR REPLACE FUNCTION bill_receipt_add_apply(
  p_org_id u64, p_paid_ms u64, p_book_code TEXT, p_book_atom u128,
  p_base_code TEXT, p_base_atom u128, p_paid_code TEXT, p_paid_minor u128,
  p_channel_id u64, p_loss_ppm u32, p_loss_minor u128,
  p_quote_ref TEXT, p_payment_ref TEXT
)
RETURNS u64
LANGUAGE sql
AS $$
  WITH verified AS (
    SELECT p_org_id AS org_id
    WHERE p_channel_id > 0::u64 AND p_loss_ppm < 1000000::u32 AND p_loss_minor < p_paid_minor
      AND (p_loss_ppm > 0::u32 OR p_loss_minor = 0::u128)
      AND p_paid_ms > 0::u64 AND p_book_atom > 0::u128 AND p_base_atom > 0::u128
      AND p_paid_minor > 0::u128 AND p_quote_ref <> '' AND p_payment_ref <> ''
      AND (p_book_code <> p_base_code OR p_book_atom = p_base_atom)
      AND EXISTS(SELECT 1 FROM public.org WHERE id = p_org_id)
      AND EXISTS(SELECT 1 FROM public.fx_currency WHERE code = p_book_code)
      AND EXISTS(SELECT 1 FROM public.fx_currency WHERE code = p_base_code)
      AND EXISTS(SELECT 1 FROM public.bill_channel_currency WHERE channel_id = p_channel_id AND paid_code = p_paid_code)
  )
  INSERT INTO public.bill_receipt (org_id, paid_ms, book_code, book_atom, base_code, base_atom,
    paid_code, paid_minor, channel_id, loss_ppm, loss_minor, quote_ref, payment_ref)
  SELECT verified.org_id, p_paid_ms, p_book_code, p_book_atom, p_base_code, p_base_atom,
    p_paid_code, p_paid_minor, p_channel_id, p_loss_ppm, p_loss_minor, p_quote_ref, p_payment_ref FROM verified
  ON CONFLICT (payment_ref) DO UPDATE SET paid_ms = EXCLUDED.paid_ms
  WHERE public.bill_receipt.org_id = EXCLUDED.org_id
    AND public.bill_receipt.paid_ms = EXCLUDED.paid_ms
    AND public.bill_receipt.book_code = EXCLUDED.book_code
    AND public.bill_receipt.book_atom = EXCLUDED.book_atom
    AND public.bill_receipt.base_code = EXCLUDED.base_code
    AND public.bill_receipt.base_atom = EXCLUDED.base_atom
    AND public.bill_receipt.paid_code = EXCLUDED.paid_code
    AND public.bill_receipt.paid_minor = EXCLUDED.paid_minor
    AND public.bill_receipt.channel_id = EXCLUDED.channel_id
    AND public.bill_receipt.loss_ppm = EXCLUDED.loss_ppm
    AND public.bill_receipt.loss_minor = EXCLUDED.loss_minor
    AND public.bill_receipt.quote_ref = EXCLUDED.quote_ref
  RETURNING id;
$$;
