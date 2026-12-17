-- The application and external customer key identify one organization per site.
-- creator_uid is audit history. Only owner_uid carries the implicit owner grant.
CREATE SEQUENCE IF NOT EXISTS org_id_seq AS BIGINT;
CREATE TABLE IF NOT EXISTS org (
  id u64 NOT NULL DEFAULT (nextval('org_id_seq')::u64) PRIMARY KEY,
  owner_uid u64 NOT NULL,
  creator_uid u64 NOT NULL,
  app TEXT NOT NULL,
  customer TEXT NOT NULL,
  name TEXT NOT NULL
);
ALTER SEQUENCE org_id_seq OWNED BY org.id;
CREATE UNIQUE INDEX IF NOT EXISTS org_customer ON org (app, customer);
CREATE INDEX IF NOT EXISTS org_owner ON org (owner_uid, id);
