# Security model: status

Newest first.

## 2026-12-05 · Reviewed; one fix

- The architecture review (`../review/architecture.md`, section 2.6) lists what the window does today and what is open: run-time variables that steer a release build, deep links, the recovery words in the window's memory.
- Fixed: the problem-report sender refused plain HTTP to another host except through an address with a name before `@`. It now refuses those.

## 2026-11-14 · Services row partly in place

- PostgreSQL is reachable only through a Unix socket in a user-only directory. It opens no network listener.
- The run directory is created user-only, and one that belongs to another user is refused.
- Nothing else in the table exists yet.
