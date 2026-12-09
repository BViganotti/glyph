# Studio HTTP API

Base URL: `http://127.0.0.1:<port>`. Every route requires
`X-Glyph-Token: <token>` or `?token=<token>`. Send `Content-Type:
application/json` for POSTs. The server closes the connection after each
response except SSE. No CORS preflight is supported.

## Errors

All errors are JSON:

```json
{"error": "message", "status": 400}
```

| Status | Meaning |
|---:|---|
| 400 | malformed JSON/query/geometry, invalid values |
| 401 | missing/wrong token |
| 403 | cross-origin POST |
| 404 | unknown route, glyph, or axis |
| 409 | duplicate character / conflict |
| 413 | body too large |
| 415 | wrong content type |
| 421 | bad Host |
| 422 | model validation/export failure |
| 431 | headers too large |
| 503 | connection/subscriber cap |

## GET `/api/state`

```json
{
  "revision": 4,
  "canUndo": true,
  "canRedo": false,
  "family": "Glyph Sans",
  "glyphCount": 100,
  "unitsPerEm": 1000,
  "metrics": {
    "ascender": 800, "descender": -200, "lineGap": 0,
    "xHeight": 500, "capHeight": 700,
    "underlinePosition": -110, "underlineThickness": 55
  },
  "glyphs": [
    {"gid":0,"name":".notdef","char":null,"codepoint":null,
     "advance":560,"lsb":55,"contours":18,"points":72,"mark":false}
  ],
  "axes": [
    {"tag":"wght","name":"Weight","min":100,"default":400,"max":900}
  ],
  "instances": [
    {"name":"Bold","coordinates":[{"tag":"wght","value":700}, ...]}
  ],
  "features": ["kern","liga","mark","salt"]
}
```

## GET `/api/glyph?gid=1`

Returns editable contours. Points are `[x, y]` in font units. Segment types
are `line` (`to`), `quad` (`control`, `to`) or `cubic` (`c1`, `c2`, `to`).
Open contours are never returned; all contours are closed.

```json
{
  "gid": 1, "name": "A", "advance": 600, "lsb": 20,
  "contours": [
    {"start":[20,0],"closed":true,"segments":[
      {"type":"line","to":[580,0]},
      {"type":"quad","control":[600,300],"to":[500,700]}
    ]}
  ]
}
```

## POST `/api/glyph`

Body: the same `gid`, `advance`, `lsb` and `contours` fields. The name is
preserved. The whole font is validated in a transaction; failures roll back.
Changing the point count drops that glyph's stale `gvar` tuples. Response: the
updated glyph object.

## POST `/api/glyph/new`

```json
{"char": "Ж", "name": "Zhe"}
```

`char` must be one Unicode scalar not already mapped; `name` is optional.
Response: the new glyph JSON. The new glyph has advance 500 and no contours.

## POST `/api/metrics`

Any subset of:

```json
{"unitsPerEm":1000,"ascender":800,"descender":-200,"lineGap":0,
 "xHeight":500,"capHeight":700}
```

Response: full state JSON.

## POST `/api/axis`

```json
{"tag":"wght","min":100,"default":400,"max":900,"name":"Weight"}
```

Any omitted field keeps its current value. Named instances must remain inside
the new range. Response: full state JSON.

## POST `/api/shape`

```json
{
  "text": "fi AV e\u0301",
  "size": 32,
  "width": 760,
  "lineHeight": 1.2,
  "align": "left",
  "features": ["salt"],
  "disabledFeatures": [],
  "variations": {"wght": 700, "wdth": 100, "slnt": 0},
  "rtl": false
}
```

Limits: text ≤100,000 bytes; axes ≤16; features ≤32; layout ≤2,000 lines;
distinct glyph outlines ≤512. Align is `left|center|right|justify`.

Response:

```json
{
  "script":"latn","direction":"ltr","glyphCount":12,
  "contentWidth":431.2,"height":41.5,"lineHeight":41.5,
  "lines":[
    {"index":0,"start":0,"end":2,"text":"fi","width":25.6,
     "baseline":35.2,"hardBreak":false,
     "glyphs":[
       {"gid":40,"cluster":0,"x":0,"y":35.2,
        "advance":25.6,"xOffset":0,"yOffset":0}
     ]}
  ],
  "outlines":{
    "40":{"gid":40,"advance":500,"contours":[...]}
  }
}
```

Coordinates are CSS pixels, y down. Outlines are font units for the requested
variation location; the UI scales by `size / unitsPerEm`.

## POST `/api/undo`, POST `/api/redo`

Body `{}`. Response: full state JSON. Failure when history is empty is 400.

## GET `/api/export.ttf`

Returns `font/ttf` with `Content-Disposition: attachment;
filename="GlyphSans.ttf"`. The font model is validated before serialization.

## GET `/api/events`

SSE stream. Requires token. Sends:

```
event: hello
data: {"revision":4}

: keepalive

event: state
data: {"revision":5}
```

The UI re-fetches state/glyph/shape on a state event. Subscribers are bounded
to 16 connections with bounded queues.

## curl examples

```sh
TOKEN=... # from the launcher URL
curl -s -H "X-Glyph-Token: $TOKEN" http://127.0.0.1:PORT/api/state
curl -s -H "X-Glyph-Token: $TOKEN" -H 'Content-Type: application/json' \
  -d '{"text":"fi AV","size":32,"width":600}' \
  http://127.0.0.1:PORT/api/shape
curl -s -H "X-Glyph-Token: $TOKEN" \
  -o glyph-sans.ttf http://127.0.0.1:PORT/api/export.ttf
```
