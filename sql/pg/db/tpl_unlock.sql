-- Unlock template database for schema updates (single autocommit statement).
ALTER DATABASE $[tpl] IS_TEMPLATE = false ALLOW_CONNECTIONS = true;
