# Security model

Glyph is a local-only desktop workbench. It listens only on `127.0.0.1`, never
on a LAN interface, and makes no outbound network requests at runtime.

## Threats considered

### A malicious website in the user's browser

- The server requires a 128-bit per-process token, generated from
  `/dev/urandom`, for every asset and API. Unknown tokens get 401.
- `Host` validation accepts only `127.0.0.1:<port>` and
  `localhost:<port>`, preventing DNS-rebinding reads.
- POST requests validate `Origin` when present, require
  `Content-Type: application/json`, and do not enable CORS. A cross-site form
  cannot mutate the font.
- The token is compared in constant time.
- CSP disallows external scripts/styles, inline script/style and framing.
  Responses also set `X-Content-Type-Options: nosniff`, `Referrer-Policy:
  no-referrer`, `X-Frame-Options: DENY` and `Cache-Control: no-store`.

The auto-open URL contains the token. It is not written to disk or sent
off-host; there are no external links or analytics. If the URL is exposed in a
screen recording or clipboard history, the holder can access the local Studio
while it runs. Restarting the binary creates a new token.

### Another local process

A local process can connect to loopback. It still needs the token, which is
only in the process environment, the printed URL and page DOM. The token is
not cryptographically isolated from processes running as the same user; this
matches the threat model of local developer tools. Run only trusted local
software.

### Malformed HTTP

- Header bytes ≤64 KiB, bodies ≤2 MiB, at most 100 headers.
- No chunked encoding, no duplicate headers, no GET bodies.
- Request targets are percent-decoded, checked for traversal, and limited to
  2 KiB. Methods are GET/POST only.
- Per-connection read/write timeouts.
- At most 64 live connections and 16 SSE subscribers; excess connections get
  503.
- Handler panics are caught so they cannot kill the accept loop.
- Responses escape JSON and reject header injection in extra headers.

### Malformed fonts and JSON

- Checksum verification, offset/length checks, hard element limits, checked
  arithmetic and bounded geometry flattening.
- JSON has a depth limit of 64, string limit of 1 MiB and entry limit of
  100,000; duplicate keys are rejected.
- Fuzz and 1,000-case regression suites verify no panics (see
  [FUZZING.md](FUZZING.md)).

## Data and persistence

- The Studio holds the working font in memory. It writes no project files.
- Export is a user-triggered browser download; the server streams the TTF.
- The server does not read arbitrary files, spawn shells, execute user input,
  or fetch URLs.
- The browser opener invokes a fixed OS command (`open`, `xdg-open`, or
  `cmd /C start`) with the generated URL only.

## Not in scope

- Multi-user authentication, TLS, remote access, sandbox isolation from the
  same OS user, or protection against a compromised local browser/OS.
- Browser extension isolation.
- Denial of service by a local authenticated client (bounds reduce but do not
  eliminate resource use).

## Reporting

This is a self-contained demonstration project. Report security issues to the
repository owner with a minimal reproduction, the commit, and the command used
to launch the Studio. Do not include tokens from a running session.
