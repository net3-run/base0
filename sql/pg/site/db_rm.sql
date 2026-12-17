-- Drop a per-site database forcefully (single autocommit statement).
DROP DATABASE IF EXISTS $[db] WITH (FORCE);
