-- Money movements are immutable. A reversal references the original operation.
-- kind: 1 top-up, 2 hold, 3 release, 4 usage debit, 5 refund.
-- A top-up is posted only after settlement. The provider request uses the same op_key.
CREATE SEQUENCE IF NOT EXISTS bill_entry_id_seq AS BIGINT;
CREATE TABLE IF NOT EXISTS bill_entry (
  id u64 NOT NULL DEFAULT (nextval('bill_entry_id_seq')::u64) PRIMARY KEY,
  org_id u64 NOT NULL,
  amount_minor u128 NOT NULL,
  ts_ms u64 NOT NULL,
  ref_id u64 NOT NULL DEFAULT 0::u64,
  period u32 NOT NULL,
  kind u8 NOT NULL,
  -- Organization top-ups are unallocated. Project charges and their reversals retain the project.
  project_id u64,
  op_key TEXT NOT NULL
);
ALTER SEQUENCE bill_entry_id_seq OWNED BY bill_entry.id;
CREATE UNIQUE INDEX IF NOT EXISTS bill_entry_op ON bill_entry (org_id, op_key);
CREATE INDEX IF NOT EXISTS bill_entry_month ON bill_entry (org_id, period, id);
CREATE INDEX IF NOT EXISTS bill_entry_project ON bill_entry (org_id, period, project_id, id);
