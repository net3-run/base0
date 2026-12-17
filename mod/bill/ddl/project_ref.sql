-- Only changes consume a row. Lookup uses the last effective UTC month, even for late imports.
CREATE SEQUENCE IF NOT EXISTS bill_project_ref_id_seq AS BIGINT;
CREATE TABLE IF NOT EXISTS bill_project_ref (
  id u64 NOT NULL DEFAULT (nextval('bill_project_ref_id_seq')::u64) PRIMARY KEY,
  binding_id u64 NOT NULL,
  period u32 NOT NULL,
  ref_set u8 NOT NULL,
  ref_id u64 NOT NULL
);
ALTER SEQUENCE bill_project_ref_id_seq OWNED BY bill_project_ref.id;
CREATE UNIQUE INDEX IF NOT EXISTS bill_project_ref_month ON bill_project_ref (binding_id, period);
