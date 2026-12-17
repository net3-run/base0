-- Only the owner and billing readers can inspect the payer's receipt history.
CREATE OR REPLACE FUNCTION bill_receipt_li(p_actor u64, p_org_id u64, p_before_id u64)
RETURNS TABLE(id u64, paid_ms u64, book_code TEXT, book_atom u128, base_code TEXT,
  base_atom u128, paid_code TEXT, paid_minor u128, quote_ref TEXT, channel_id u64, loss_ppm u32, loss_minor u128)
LANGUAGE sql STABLE
AS $$
  SELECT r.id, r.paid_ms, r.book_code, r.book_atom, r.base_code, r.base_atom,
    r.paid_code, r.paid_minor, r.quote_ref, r.channel_id, r.loss_ppm, r.loss_minor
  FROM public.org AS o, public.bill_receipt AS r
  WHERE o.id = p_org_id AND r.org_id = o.id AND r.id < p_before_id AND (
    o.owner_uid = p_actor
    OR EXISTS(SELECT 1 FROM public.org_member WHERE org_id = p_org_id AND uid = p_actor AND role = 2::u8)
  )
  ORDER BY r.id DESC LIMIT 50;
$$;
