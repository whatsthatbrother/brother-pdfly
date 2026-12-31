//! Against a server on this machine: what is sent, and what of an answer is taken.

use std::io::{BufRead as _, BufReader, Read as _, Write as _};
use std::net::TcpListener;
use std::sync::mpsc;

/// A one-request HTTP server answering `status` and `body`; returns its address and what it got
/// (the request's headers, lower-cased, and its body).
fn server(status: u16, body: Vec<u8>, extra: &'static str) -> (String, mpsc::Receiver<(String, Vec<u8>)>) {
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let url = format!("http://{}/tsr", listener.local_addr().unwrap());
    let (tx, rx) = mpsc::channel();
    std::thread::spawn(move || {
        let (stream, _) = listener.accept().unwrap();
        let mut reader = BufReader::new(stream.try_clone().unwrap());
        let mut head = String::new();
        let mut length = 0usize;
        loop {
            let mut line = String::new();
            reader.read_line(&mut line).unwrap();
            if line == "\r\n" || line.is_empty() {
                break;
            }
            let lower = line.to_ascii_lowercase();
            if let Some(v) = lower.strip_prefix("content-length:") {
                length = v.trim().parse().unwrap();
            }
            head.push_str(&lower);
        }
        let mut got = vec![0; length];
        reader.read_exact(&mut got).unwrap();
        let mut stream = stream;
        let _ = write!(
            stream,
            "HTTP/1.1 {status} X\r\nContent-Type: application/timestamp-reply\r\n{extra}Content-Length: {}\r\nConnection: close\r\n\r\n",
            body.len()
        );
        let _ = stream.write_all(&body);
        let _ = tx.send((head, got));
    });
    (url, rx)
}

#[test]
fn the_request_is_posted_as_a_timestamp_query_and_the_answer_returned() {
    let (url, got) = server(200, b"answer".to_vec(), "");
    assert_eq!(pdfcraft_tsa::ask(&url, b"query").unwrap(), b"answer");
    let (head, body) = got.recv().unwrap();
    assert!(head.starts_with("post /tsr "), "{head}");
    assert!(head.contains("content-type: application/timestamp-query"), "{head}");
    assert!(!head.contains("cookie"), "{head}");
    assert_eq!(body, b"query", "the hash request alone is sent");
}

#[test]
fn errors_redirects_and_oversized_answers_are_refused() {
    let (url, _got) = server(500, b"no".to_vec(), "");
    assert!(pdfcraft_tsa::ask(&url, b"q").unwrap_err().contains("500"));
    // A redirect is not followed: the request would reach a server nobody named.
    let (url, _got) = server(302, Vec::new(), "Location: http://example.invalid/\r\n");
    assert!(pdfcraft_tsa::ask(&url, b"q").unwrap_err().contains("302"));
    let (url, _got) = server(200, vec![0; pdfcraft_tsa::MAX_ANSWER as usize + 10], "");
    assert!(pdfcraft_tsa::ask(&url, b"q").unwrap_err().contains("larger"));
    let (url, _got) = server(200, Vec::new(), "");
    assert!(pdfcraft_tsa::ask(&url, b"q").unwrap_err().contains("empty"));
}

#[test]
fn only_plain_web_addresses_name_a_server() {
    assert!(pdfcraft_tsa::check_url("https://tsa.example/tsr").is_ok());
    assert!(pdfcraft_tsa::check_url("http://10.0.0.1:8080").is_ok());
    for bad in ["ftp://x", "tsa.example", "https://", "https://user:pw@tsa.example/", "https://a b/", "file:///etc/passwd"] {
        assert!(pdfcraft_tsa::check_url(bad).is_err(), "{bad}");
    }
    assert!(pdfcraft_tsa::ask("file:///etc/passwd", b"q").is_err(), "nothing is sent to a bad address");
}
