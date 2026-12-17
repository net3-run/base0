-- Lock down database connect privileges to the site owner and read-only group.
REVOKE ALL ON DATABASE $[db] FROM PUBLIC;
GRANT CONNECT, TEMP ON DATABASE $[db] TO $[role];
GRANT CONNECT ON DATABASE $[db] TO $[ro];
