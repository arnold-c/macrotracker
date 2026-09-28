# Schema is multi-user and sync-ready from day one

Although there is one user today, every user-owned table has a
`user_id`, rows use client-generatable UUIDv7 primary keys, and rows
carry `updated_at` and a `deleted_at` tombstone. These are cheap now
and expensive to retrofit, and they are what later offline logging
(Tauri app syncing with the server) and additional users need. Only
server-online behaviour is implemented initially.
