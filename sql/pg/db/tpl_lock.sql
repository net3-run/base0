-- Lock template database so cloning via CREATE DATABASE ... TEMPLATE never hits active sessions.
ALTER DATABASE $[tpl] IS_TEMPLATE = true ALLOW_CONNECTIONS = false;
