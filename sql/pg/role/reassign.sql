-- Reassign any objects owned by a sub-role to the site primary owner and drop remaining grants.
REASSIGN OWNED BY $[role] TO $[site_role];
DROP OWNED BY $[role];
