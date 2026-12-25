use std::io::Cursor;

use super::*;

fn parse(input: &str) -> HttpRequest {
    parse_request(&mut Cursor::new(input.as_bytes()))
        .expect("parse succeeds")
        .expect("not EOF")
}

#[test]
fn request_line_and_headers_parse_with_lowercased_names() {
    let req = parse("POST /mcp HTTP/1.1\r\nHost: x\r\nContent-Type: application/json\r\n\r\n");
    assert_eq!(req.method, "POST");
    assert_eq!(req.path, "/mcp");
    assert_eq!(req.headers.get("host"), Some(&"x".to_string()));
    assert_eq!(
        req.headers.get("content-type"),
        Some(&"application/json".to_string())
    );
    assert!(req.body.is_empty());
}

#[test]
fn content_length_body_is_read_exactly() {
    let req = parse("POST /mcp HTTP/1.1\r\nContent-Length: 5\r\n\r\nhello");
    assert_eq!(req.body, b"hello");
}

#[test]
fn missing_content_length_defaults_to_an_empty_body() {
    let req = parse("GET /mcp HTTP/1.1\r\n\r\n");
    assert!(req.body.is_empty());
}

#[test]
fn oversize_body_is_rejected() {
    let head = format!(
        "POST /mcp HTTP/1.1\r\nContent-Length: {}\r\n\r\n",
        MAX_BODY_BYTES + 1
    );
    let err = parse_request(&mut Cursor::new(head.as_bytes()))
        .expect_err("body over the limit must be rejected");
    assert_eq!(err.kind(), io::ErrorKind::InvalidData);
}

#[test]
fn chunked_transfer_encoding_is_rejected() {
    let input = "POST /mcp HTTP/1.1\r\nTransfer-Encoding: chunked\r\n\r\n5\r\nhello\r\n0\r\n\r\n";
    let err = parse_request(&mut Cursor::new(input.as_bytes()))
        .expect_err("chunked bodies must be rejected");
    assert_eq!(err.kind(), io::ErrorKind::InvalidData);
}

#[test]
fn malformed_content_length_is_rejected_not_treated_as_empty() {
    let input = "POST /mcp HTTP/1.1\r\nContent-Length: abc\r\n\r\n{}";
    let err = parse_request(&mut Cursor::new(input.as_bytes()))
        .expect_err("an unparseable length must fail closed");
    assert_eq!(err.kind(), io::ErrorKind::InvalidData);
}

#[test]
fn clean_eof_between_requests_is_none() {
    let result = parse_request(&mut Cursor::new(b"".as_slice())).expect("EOF is not an error");
    assert!(result.is_none());
}

#[test]
fn write_response_formats_status_headers_and_body() {
    let mut out = Vec::new();
    write_response(
        &mut out,
        200,
        "application/json",
        b"{}",
        &[("Mcp-Session-Id", "abc")],
    )
    .unwrap();
    let text = String::from_utf8(out).unwrap();
    assert!(text.starts_with("HTTP/1.1 200 OK\r\n"));
    assert!(text.contains("Content-Type: application/json\r\n"));
    assert!(text.contains("Content-Length: 2\r\n"));
    assert!(text.contains("Connection: keep-alive\r\n"));
    assert!(text.contains("Mcp-Session-Id: abc\r\n"));
    assert!(text.ends_with("{}"));
}

#[test]
fn origin_is_local_accepts_loopback_hosts_and_rejects_others() {
    assert!(origin_is_local("http://localhost:6809"));
    assert!(origin_is_local("http://127.0.0.1:6809"));
    assert!(origin_is_local("http://[::1]:6809"));
    assert!(!origin_is_local("http://evil.example"));
}

#[test]
fn protocol_version_header_overrides_the_session_version() {
    let sessions = Arc::new(Mutex::new(SessionStore::default()));
    let id = sessions
        .lock()
        .unwrap()
        .create(Instant::now(), ProtocolVersion::March2025)
        .expect("session admitted");
    let request = |headers: &str| {
        parse(&format!(
            "POST /mcp HTTP/1.1\r\nMcp-Session-Id: {id}\r\n{headers}\r\n"
        ))
    };

    let version = |headers: &str| {
        request_version(&request(headers), &sessions).map(|(version, _session)| version)
    };

    assert_eq!(version(""), Ok(ProtocolVersion::March2025));
    assert_eq!(
        version("MCP-Protocol-Version: 2025-06-18\r\n"),
        Ok(ProtocolVersion::June2025)
    );
    assert_eq!(
        version("MCP-Protocol-Version: 1999-01-01\r\n"),
        Err((400, &b"unsupported MCP-Protocol-Version"[..]))
    );
}

#[test]
fn request_version_rejects_missing_and_unknown_sessions() {
    let sessions = Arc::new(Mutex::new(SessionStore::default()));
    let no_session = parse("POST /mcp HTTP/1.1\r\nMCP-Protocol-Version: 2025-06-18\r\n\r\n");
    assert_eq!(
        request_version(&no_session, &sessions).err(),
        Some((400, &b""[..]))
    );
    let unknown = parse("POST /mcp HTTP/1.1\r\nMcp-Session-Id: nope\r\n\r\n");
    assert_eq!(
        request_version(&unknown, &sessions).err(),
        Some((404, &b""[..]))
    );
}

#[test]
fn close_response_advertises_connection_close() {
    let mut out = Vec::new();
    write_close_response(&mut out, 503, "text/plain", b"busy").unwrap();
    let text = String::from_utf8(out).unwrap();

    assert!(text.starts_with("HTTP/1.1 503 Service Unavailable\r\n"));
    assert!(text.contains("Connection: close\r\n"));
}

/// Server-side read timeout for the stalled-body test: short, so the test
/// waits well under a second instead of the production `CONTROL_IO_TIMEOUT`.
const STALL_READ_TIMEOUT: std::time::Duration = std::time::Duration::from_millis(200);
/// Client-side bound on waiting for the server to close; a server that never
/// closes fails the test instead of hanging it.
const STALL_CLIENT_TIMEOUT: std::time::Duration = std::time::Duration::from_secs(5);

#[test]
fn authorized_body_that_stalls_past_the_read_timeout_closes_without_a_response() {
    use crate::control::tools::MockBackend;
    use std::net::TcpListener;

    let listener = TcpListener::bind("127.0.0.1:0").expect("bind");
    let mut client = TcpStream::connect(listener.local_addr().unwrap()).expect("connect");
    client.set_read_timeout(Some(STALL_CLIENT_TIMEOUT)).unwrap();
    let (stream, _) = listener.accept().expect("accept");
    stream.set_read_timeout(Some(STALL_READ_TIMEOUT)).unwrap();
    let server = std::thread::spawn(move || {
        let token = BearerToken::new("t").unwrap();
        let mut mcp = Mcp::new(Box::new(MockBackend::new(Vec::new())));
        let sessions = Arc::new(Mutex::new(SessionStore::default()));
        serve_connection(stream, &mut mcp, &sessions, Some(&token));
    });
    // Announces 100 bytes, sends a few, and keeps the socket open.
    let request = format!(
        "POST {MCP_PATH} HTTP/1.1\r\nHost: 127.0.0.1\r\n\
         Authorization: Bearer t\r\nContent-Length: 100\r\n\r\n{{\"jsonrpc\""
    );
    client.write_all(request.as_bytes()).unwrap();
    let mut response = Vec::new();
    client
        .read_to_end(&mut response)
        .expect("server closes, not the client timeout");
    assert_eq!(String::from_utf8_lossy(&response), "", "no status line");
    server.join().unwrap();
}
