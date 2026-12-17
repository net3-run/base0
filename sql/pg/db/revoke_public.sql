-- Revoke default PUBLIC privileges on a provisioned/template database.
REVOKE ALL ON DATABASE $[db] FROM PUBLIC;
