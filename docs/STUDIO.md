# Studio

Glyph Studio is a local browser application. It is not a hosted service and not
a terminal UI.

```sh
cargo run --release
```

The launcher binds `127.0.0.1` (port 0 by default, or `GLYPH_PORT`), prints a
URL containing a fresh 128-bit token, and opens the default browser. Set
`GLYPH_NO_OPEN=1` for headless sessions. The process does not prompt.

## Security model

- **Loopback only.** The listener is `127.0.0.1`, never `0.0.0.0`.
- **Random bearer token.** A per-process token is read from `/dev/urandom`
  (with a time/PID/address fallback) and compared in constant time. Assets and
  APIs require it; the HTML embeds it in a data attribute and tokenized asset
  URLs. The token is not stored on disk.
- **Host validation.** Requests whose `Host` is not `127.0.0.1:<port>` or
  `localhost:<port>` receive 421, mitigating DNS rebinding.
- **Origin validation.** Cross-origin POSTs are rejected with 403, and POST
  bodies must be `application/json`. `OPTIONS` is not implemented.
- **Bounded HTTP.** Headers ≤64 KiB, bodies ≤2 MiB, header count ≤100, no
  chunked encoding, read/write timeouts, at most 64 connections and 16 SSE
  subscribers. The accept loop catches handler panics.
- **Content Security Policy.** `default-src 'self'`, no external origins, no
  inline scripts or styles, no framing, `nosniff`, `no-referrer`.
- **No external assets.** HTML, CSS, JavaScript, favicon and demo font are all
  authored and compiled into the binary with `include_str!`.

The token can appear in the auto-opened URL. The page sets `Referrer-Policy:
no-referrer`; API calls use the `X-Glyph-Token` header.

## UI

- **Glyph gallery** with filter by name/character/glyph id and an add-glyph
  form for any Unicode scalar.
- **Outline canvas** with metric guides, origin/advance rules, control-point
  handles and hit testing. The Select tool drags on/off-curve points; the Pen
  tool creates line segments by clicking, cubic segments by dragging, and closes
  a contour by clicking its first point.
- **Numeric point editor** lists every start/control/end point and can move the
  selected point without the mouse.
- **Metrics** for units/em, ascender, descender, line gap, x-height and cap
  height.
- **Variable axes** from `fvar`, with sliders and named-instance buttons.
  Changes flow into specimen shaping and variable advances/outlines.
- **Specimen** uses Glyph's own layout engine and API-provided variable
  outlines. It is not browser text shaping.
- **Shaping inspector** lists every positioned glyph: gid, name, cluster,
  advance and x position, with mark rows highlighted and feature chips.
- **Features** liga/kern/mark/salt toggles.
- **Undo/redo** over a bounded 40-state history, also on Ctrl/Cmd+Z and
  Shift+Ctrl/Cmd+Z.
- **Export TTF** downloads the current variable font.

Edits are transactional: a failed validation restores the previous font and
does not consume a revision or history entry. Structural outline edits that
change a glyph's point count drop that glyph's stale variation tuples rather
than applying deltas to the wrong points.

## API

All routes require `X-Glyph-Token: <token>` or `?token=<token>`.

| Method | Route | Purpose |
|---|---|---|
| GET | `/` | tokenized editor HTML |
| GET | `/app.js`, `/style.css`, `/favicon.svg` | embedded assets |
| GET | `/api/health` | liveness/revision |
| GET | `/api/state` | metrics, glyph inventory, axes, instances, feature tags |
| GET | `/api/glyph?gid=N` | editable contour JSON |
| POST | `/api/glyph` | replace advance/lsb/contours for one gid |
| POST | `/api/glyph/new` | add a glyph for `{"char":"Ж"}` |
| POST | `/api/metrics` | update font-wide metrics |
| POST | `/api/axis` | update an axis tag/range/name |
| POST | `/api/shape` | shape and lay out text, return outlines |
| POST | `/api/undo`, `/api/redo` | bounded history |
| GET | `/api/export.ttf` | download the TrueType font |
| GET | `/api/events` | SSE `hello` and `state` events |

Shape request example:

```json
{
  "text": "fi AV e\u0301",
  "size": 32,
  "width": 760,
  "lineHeight": 1.2,
  "align": "left",
  "features": ["liga", "salt"],
  "disabledFeatures": [],
  "variations": {"wght": 700, "wdth": 100, "slnt": 0}
}
```

The response contains positioned lines and a deduplicated `outlines` map for
the glyphs used, so the UI can draw the specimen without a second shaping
library.

## Failure behavior

- Bad JSON → 400 with `{"error": ...}`.
- Wrong token → 401; cross-origin POST → 403; wrong content type → 415.
- Unknown route → 404 JSON.
- Invalid font model after an edit → 422 and the transaction is rolled back.
- Export validates the full model; it never emits partially invalid tables.

## Browser test

`tests/studio.spec.mjs` uses Playwright (development-only) to:

1. launch the release binary and read its tokenized URL;
2. verify the specimen has ink;
3. select `A`, move a point numerically, and verify the specimen canvas hash
   changes;
4. move a variable-axis slider and verify the specimen changes;
5. shape ligature/kerning/mark text and read the inspector;
6. enable the `salt` feature;
7. download the TTF through the real export path;
8. add a new glyph for `Ж`.

Run it with:

```sh
cargo build --release
npm install
npm run test:studio
```

Screenshots and the exported test font are written under `tests/artifacts/`
(gitignored); a representative screenshot is committed as `docs/studio.png`.
