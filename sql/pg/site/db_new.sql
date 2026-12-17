-- Clone the template database into a dedicated per-site database (single autocommit statement).
CREATE DATABASE $[db] TEMPLATE $[tpl] OWNER $[role];
