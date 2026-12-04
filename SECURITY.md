# Security Policy

## Security Architecture (DedupPrint v1 Beta)
- **Loopback-Only Binding:** Admin Web UI and virtual print gates bind strictly to `127.0.0.1`.
- **Tamper-Evident Configuration (`DPAPI + HMAC-SHA256`):** `settings.json` and `locks.json` in `%LOCALAPPDATA%\DedupPrint` are authenticated with a per-user DPAPI-protected 256-bit key (`seal.key`). Any unauthorized edit wipes both files to factory defaults rather than allowing password bypass.
- **Strong Authentication:** Admin passwords require a minimum of 8 characters and are hashed with PBKDF2-SHA256 (200,000 iterations, 16-byte random salt, constant-time verification) with exponential lockout after repeated failures.
- **Web Hardening:** Strict `Host` header validation, per-session `X-CSRF-Token`, `HttpOnly; SameSite=Strict` session cookies, `X-Frame-Options: DENY`, `X-Content-Type-Options: nosniff`, and strict `Content-Security-Policy`.
- **Resource & Protocol Limits:** 64 MB max print job size, max 8 concurrent connections, IPP `3xx` redirect rejection, 30-day log rotation, and 24-hour dump auto-pruning.

## Reporting a Vulnerability
Please open a private security advisory on GitHub rather than a public issue.
