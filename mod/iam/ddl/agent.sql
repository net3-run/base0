-- User-Agent dictionary table.
-- Stores deduplicated User-Agent strings keyed by a 128-bit unsigned hash
-- (e.g. XXH3-128 or BLAKE3-128), stored natively as u128.
-- The application should truncate overly long User-Agent headers (e.g. 1024 bytes)
-- before hashing and inserting.
CREATE SEQUENCE IF NOT EXISTS iam_agent_id_seq AS BIGINT;

-- 16-byte hash precedes 8-byte id to maximize heap tuple alignment packing.
CREATE TABLE IF NOT EXISTS iam_agent (
  hash u128 NOT NULL,
  id u64 NOT NULL DEFAULT (nextval('iam_agent_id_seq')::u64) PRIMARY KEY,
  val TEXT NOT NULL
);

ALTER SEQUENCE iam_agent_id_seq OWNED BY iam_agent.id;

-- Deduplicate User-Agent strings, support Index-Only Scan lookup by 128-bit hash,
-- and enable PostgreSQL 19 atomic INSERT ... ON CONFLICT (hash) DO SELECT RETURNING id.
CREATE UNIQUE INDEX IF NOT EXISTS iam_agent_hash_uidx
  ON iam_agent (hash)
  INCLUDE (id);
