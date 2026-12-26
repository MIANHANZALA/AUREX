# Security Policy

## Reporting a Vulnerability
Please report security issues privately before opening a public issue.

## Security Principles
- TLS certificate verification is **always enabled** (`rustls-tls`).
- Only credential-free `http://` and `https://` URLs are accepted by the download engine.
- Filenames are sanitized against path traversal (`/` and `\`), control characters, and Windows reserved device names (`CON`, `PRN`, `AUX`, `NUL`, `COM1`–`COM9`, `LPT1`–`LPT9`).
- Native Messaging uses length-prefixed stdio JSON with strict size limits rather than an unrestricted local HTTP server.
- Downloaded files are **never executed automatically**.
