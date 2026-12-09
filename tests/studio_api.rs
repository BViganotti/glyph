//! Acceptance: the Studio REST API supports the full edit/shape/export flow.

mod support;

use glyph_font::Font;
use glyph_studio::Json;
use support::studio;

fn object(value: &Json) -> std::collections::BTreeMap<String, Json> {
    value.as_object().expect("object").clone()
}

#[test]
fn rest_flow_reads_edits_shapes_and_exports() {
    let server = studio::start();
    let state = studio::request(&server, "GET", "/api/state", None);
    assert_eq!(state.status, 200);
    let state = state.json();
    let glyphs = state
        .get("glyphs")
        .and_then(Json::as_array)
        .expect("glyphs");
    let a = glyphs
        .iter()
        .find(|glyph| glyph.get("name").and_then(Json::as_str) == Some("A"))
        .expect("A glyph");
    let gid = a.get("gid").and_then(Json::as_i64).expect("gid");
    let original_revision = state
        .get("revision")
        .and_then(Json::as_i64)
        .expect("revision");

    let glyph_response =
        studio::request(&server, "GET", &format!("/api/glyph?gid={gid}"), None);
    assert_eq!(glyph_response.status, 200);
    let mut glyph = object(&glyph_response.json());
    let advance = glyph
        .get("advance")
        .and_then(Json::as_i64)
        .expect("advance");
    glyph.insert("advance".into(), Json::number((advance + 17) as f64));
    let body = Json::Object(glyph).to_string().expect("encode glyph");
    let edited = studio::request(&server, "POST", "/api/glyph", Some(&body));
    assert_eq!(edited.status, 200, "{:?}", edited.body);
    assert_eq!(
        edited.json().get("advance").and_then(Json::as_i64),
        Some(advance + 17)
    );

    let state = studio::request(&server, "GET", "/api/state", None).json();
    assert!(
        state.get("revision").and_then(Json::as_i64).unwrap_or(0) > original_revision,
        "revision must advance"
    );

    let shape = studio::request(
        &server,
        "POST",
        "/api/shape",
        Some(r#"{"text":"fi AV To e\u0301","size":32,"width":600,"features":["liga"]}"#),
    );
    assert_eq!(shape.status, 200, "{:?}", shape.body);
    let shape = shape.json();
    let lines = shape.get("lines").and_then(Json::as_array).expect("lines");
    assert!(!lines.is_empty());
    let outlines = shape
        .get("outlines")
        .and_then(Json::as_object)
        .expect("outlines");
    assert!(!outlines.is_empty());
    assert!(shape.get("glyphCount").and_then(Json::as_i64).unwrap_or(0) >= 8);

    let export = studio::request(&server, "GET", "/api/export.ttf", None);
    assert_eq!(export.status, 200);
    assert!(export.body.len() > 10_000);
    let parsed = Font::parse(&export.body).expect("exported font parses");
    assert_eq!(
        parsed.glyphs.len() as i64,
        state
            .get("glyphCount")
            .and_then(Json::as_i64)
            .expect("count")
    );
    assert!(export
        .header("content-type")
        .unwrap_or("")
        .contains("font/ttf"));
}

#[test]
fn rest_flow_updates_metrics_axes_and_glyphs() {
    let server = studio::start();
    let metrics = studio::request(
        &server,
        "POST",
        "/api/metrics",
        Some(r#"{"ascender":790,"descender":-210,"xHeight":510}"#),
    );
    assert_eq!(metrics.status, 200, "{:?}", metrics.body);
    let state = metrics.json();
    assert_eq!(
        state
            .get("metrics")
            .and_then(|m| m.get("ascender"))
            .and_then(Json::as_f64),
        Some(790.0)
    );

    let undo = studio::request(&server, "POST", "/api/undo", Some("{}"));
    assert_eq!(undo.status, 200, "{:?}", undo.body);
    assert_eq!(
        undo.json()
            .get("metrics")
            .and_then(|m| m.get("ascender"))
            .and_then(Json::as_f64),
        Some(800.0)
    );
    let redo = studio::request(&server, "POST", "/api/redo", Some("{}"));
    assert_eq!(redo.status, 200, "{:?}", redo.body);
    assert_eq!(
        redo.json()
            .get("metrics")
            .and_then(|m| m.get("ascender"))
            .and_then(Json::as_f64),
        Some(790.0)
    );

    let axis = studio::request(
        &server,
        "POST",
        "/api/axis",
        Some(r#"{"tag":"wght","max":950,"name":"Weight"}"#),
    );
    assert_eq!(axis.status, 200, "{:?}", axis.body);

    let before = studio::request(&server, "GET", "/api/state", None)
        .json()
        .get("glyphCount")
        .and_then(Json::as_i64)
        .expect("count");
    let new_glyph =
        studio::request(&server, "POST", "/api/glyph/new", Some(r#"{"char":"Ж"}"#));
    assert_eq!(new_glyph.status, 200, "{:?}", new_glyph.body);
    let after = studio::request(&server, "GET", "/api/state", None)
        .json()
        .get("glyphCount")
        .and_then(Json::as_i64)
        .expect("count");
    assert_eq!(after, before + 1);

    let invalid = studio::request(
        &server,
        "POST",
        "/api/metrics",
        Some(r#"{"descender":9000}"#),
    );
    assert_eq!(invalid.status, 400);
    assert!(invalid.json().get("error").is_some());
}

#[test]
fn rest_rejects_unauthenticated_and_cross_origin_requests() {
    let server = studio::start();
    let unauth = studio::raw(
        &server,
        &format!(
            "GET /api/state HTTP/1.1\r\nHost: 127.0.0.1:{}\r\n\r\n",
            server.port
        ),
    );
    assert_eq!(unauth.status, 401);
    let bad_token = studio::raw(
        &server,
        &format!(
            "GET /api/state HTTP/1.1\r\nHost: 127.0.0.1:{}\r\nX-Glyph-Token: nope\r\n\r\n",
            server.port
        ),
    );
    assert_eq!(bad_token.status, 401);
    let cross_origin = studio::raw(
        &server,
        &format!(
            "POST /api/metrics HTTP/1.1\r\nHost: 127.0.0.1:{}\r\nOrigin: https://evil.example\r\nX-Glyph-Token: {}\r\nContent-Type: application/json\r\nContent-Length: 2\r\n\r\n{{}}",
            server.port, server.token
        ),
    );
    assert_eq!(cross_origin.status, 403);
}

#[test]
fn rest_edge_cases_have_explicit_statuses() {
    let server = studio::start();
    assert_eq!(
        studio::request(&server, "GET", "/api/glyph?gid=9999", None).status,
        404
    );
    assert_eq!(
        studio::request(&server, "GET", "/api/glyph?gid=notanumber", None).status,
        400
    );
    assert_eq!(
        studio::request(&server, "POST", "/api/glyph", Some("{not json")).status,
        400
    );
    assert_eq!(
        studio::request(&server, "POST", "/api/glyph/new", Some(r#"{"char":""}"#)).status,
        400
    );
    assert_eq!(
        studio::request(&server, "POST", "/api/glyph/new", Some(r#"{"char":"ab"}"#)).status,
        400
    );
    assert_eq!(
        studio::request(&server, "POST", "/api/axis", Some(r#"{"tag":"zzzz"}"#)).status,
        404
    );
    assert_eq!(
        studio::request(&server, "GET", "/api/nope", None).status,
        404
    );
    let method = studio::raw(
        &server,
        &format!(
            "DELETE /api/state HTTP/1.1\r\nHost: 127.0.0.1:{}\r\nX-Glyph-Token: {}\r\n\r\n",
            server.port, server.token
        ),
    );
    assert_eq!(method.status, 405);
    let no_type = studio::raw(
        &server,
        &format!(
            "POST /api/metrics HTTP/1.1\r\nHost: 127.0.0.1:{}\r\nX-Glyph-Token: {}\r\nContent-Length: 2\r\n\r\n{{}}",
            server.port, server.token
        ),
    );
    assert_eq!(no_type.status, 415);
    let query_token = studio::raw(
        &server,
        &format!(
            "GET /api/health?token={} HTTP/1.1\r\nHost: 127.0.0.1:{}\r\n\r\n",
            server.token, server.port
        ),
    );
    assert_eq!(query_token.status, 200);
    assert!(String::from_utf8_lossy(&query_token.body).contains("\"ok\":true"));
    let get_with_body = studio::raw(
        &server,
        &format!(
            "GET /api/state HTTP/1.1\r\nHost: 127.0.0.1:{}\r\nX-Glyph-Token: {}\r\nContent-Length: 2\r\n\r\n{{}}",
            server.port, server.token
        ),
    );
    assert_eq!(get_with_body.status, 400);
}
