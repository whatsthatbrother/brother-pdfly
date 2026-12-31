//! Day 88: a timestamp from a server over HTTP, for a signature (sign_document's
//! timestamp_server, PAdES B-T) and for the whole document (doc_timestamp). The server runs on
//! this machine and signs with a test authority's certificate.

use std::io::{BufRead as _, BufReader, Read as _, Write as _};
use std::net::TcpListener;

use pdfcraft_automation::{Automation, Content};
use pdfcraft_engine::sign as pdfcraft_sign;
use pdfcraft_sign::der;
use pdfcraft_sign::{Certificate, DigitalId, Name, Time};
use serde_json::{Value, json};

fn ok(a: &mut Automation, tool: &str, args: Value) -> Value {
    match a.call(tool, &args) {
        Ok(mut c) => match c.remove(0) {
            Content::Json(v) => v,
            other => panic!("{tool}: expected JSON, got {other:?}"),
        },
        Err(e) => panic!("{tool} {args}: {e}"),
    }
}

/// A one-page PDF.
fn page_pdf() -> Vec<u8> {
    let objs =
        ["<< /Type /Catalog /Pages 2 0 R >>", "<< /Type /Pages /Kids [3 0 R] /Count 1 /MediaBox [0 0 300 400] >>", "<< /Type /Page /Parent 2 0 R >>"];
    let mut bytes = b"%PDF-1.7\n".to_vec();
    let mut offsets = Vec::new();
    for (i, o) in objs.iter().enumerate() {
        offsets.push(bytes.len());
        bytes.extend_from_slice(format!("{} 0 obj\n{o}\nendobj\n", i + 1).as_bytes());
    }
    let xref = bytes.len();
    bytes.extend_from_slice(format!("xref\n0 {}\n0000000000 65535 f \n", objs.len() + 1).as_bytes());
    for o in offsets {
        bytes.extend_from_slice(format!("{o:010} 00000 n \n").as_bytes());
    }
    bytes.extend_from_slice(format!("trailer\n<< /Size {} /Root 1 0 R >>\nstartxref\n{xref}\n%%EOF\n", objs.len() + 1).as_bytes());
    bytes
}

/// A timestamp authority's ID: self-signed, valid from 2023 for twenty years, time stamping its only use.
fn tsa_id() -> DigitalId {
    let key = pdfcraft_sign::PrivateKey::generate_p256().unwrap();
    let name = Name::build("Test TSA", "", "Brother Pdfly Tests", "", "US");
    let alg = key.preferred_digest();
    let sig_alg = key.signature_algorithm(alg);
    let from = Time { year: 2023, month: 1, day: 1, hour: 0, minute: 0, second: 0 };
    let until = Time { year: 2043, ..from };
    let eku = der::seq(&[&der::oid("2.5.29.37"), &der::boolean(true), &der::octets(&der::seq(&[&der::oid("1.3.6.1.5.5.7.3.8")]))]);
    let tbs = der::seq(&[
        &der::explicit(0, &der::int(2)),
        &der::uint(&[0x31]),
        &sig_alg,
        &name.raw,
        &der::seq(&[&from.encode(), &until.encode()]),
        &name.raw,
        &key.public_key().spki(),
        &der::explicit(3, &der::seq(&[&eku])),
    ]);
    let signature = key.sign(alg, &tbs).unwrap();
    let certificate = Certificate::parse(&der::seq(&[&tbs, &sig_alg, &der::bit_string(&signature)])).unwrap();
    DigitalId { key, certificate, chain: Vec::new(), friendly_name: None }
}

/// A timestamp server answering `requests` requests on this machine; returns its address.
fn tsa_server(id: DigitalId, requests: usize) -> String {
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let url = format!("http://{}/tsr", listener.local_addr().unwrap());
    std::thread::spawn(move || {
        for serial in 0..requests as u64 {
            let (stream, _) = listener.accept().unwrap();
            let mut reader = BufReader::new(stream.try_clone().unwrap());
            let mut length = 0usize;
            loop {
                let mut line = String::new();
                reader.read_line(&mut line).unwrap();
                if line == "\r\n" || line.is_empty() {
                    break;
                }
                if let Some(v) = line.to_ascii_lowercase().strip_prefix("content-length:") {
                    length = v.trim().parse().unwrap();
                }
            }
            let mut request = vec![0; length];
            reader.read_exact(&mut request).unwrap();
            let q = pdfcraft_sign::timestamp::parse_request(&request).unwrap();
            let answer = pdfcraft_sign::timestamp::respond(
                pdfcraft_sign::timestamp::TimestampSigner {
                    key: &id.key,
                    certificate: &id.certificate,
                    chain: &id.chain,
                    digest: pdfcraft_sign::DigestAlg::Sha256,
                },
                pdfcraft_sign::timestamp::TimestampIssuance {
                    query: &q,
                    policy: "1.2.3.4",
                    generation_time: Time { year: 2026, month: 12, day: 31, hour: 12, minute: 0, second: 0 },
                    serial: serial + 1,
                },
            )
            .unwrap();
            let mut stream = stream;
            let _ = write!(
                stream,
                "HTTP/1.1 200 OK\r\nContent-Type: application/timestamp-reply\r\nContent-Length: {}\r\nConnection: close\r\n\r\n",
                answer.len()
            );
            let _ = stream.write_all(&answer);
        }
    });
    url
}

#[test]
fn signatures_and_documents_get_a_timestamp_from_a_server() {
    let dir = std::env::temp_dir().join(format!("pdfcraft-automation-tsa-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    std::fs::write(dir.join("a.pdf"), page_pdf()).unwrap();
    let tsa = tsa_id();
    std::fs::write(dir.join("tsa.cer"), &tsa.certificate.raw).unwrap();
    let mut a = Automation::new().with_root(&dir).unwrap().with_clock(|| 1_798_000_000);
    ok(&mut a, "sign_id_create", json!({ "name": "Ada", "password": "secret12", "path": "ada.p12", "key": "p256" }));
    ok(&mut a, "sign_trust", json!({ "paths": ["tsa.cer"] }));
    let server = tsa_server(tsa, 2);

    // A signature with the server's timestamp in it.
    let doc = ok(&mut a, "doc_open", json!({ "path": "a.pdf" }))["doc"].as_u64().unwrap();
    ok(&mut a, "sign_document", json!({ "doc": doc, "id": "ada.p12", "password": "secret12", "out": "signed.pdf", "timestamp_server": server }));
    let list = ok(&mut a, "sign_list", json!({ "doc": doc }));
    let sig = &list["signatures"][0];
    assert_eq!(sig["timestamp"], true, "{list}");
    assert!(sig["timestamp_time"].as_str().is_some_and(|t| t.starts_with("2026.12.31")), "{list}");

    // Then the document's own timestamp over it all.
    let stamped = ok(&mut a, "doc_timestamp", json!({ "doc": doc, "server": server, "out": "stamped.pdf" }));
    assert!(stamped["trusted_time"].as_str().is_some_and(|t| t.starts_with("2026.12.31")), "{stamped}");
    let list = ok(&mut a, "sign_list", json!({ "doc": doc }));
    assert_eq!(list["count"], 2, "{list}");
    let bytes = std::fs::read(dir.join("stamped.pdf")).unwrap();
    assert!(bytes.windows(12).any(|w| w == b"ETSI.RFC3161"), "a document timestamp, by its sub-filter");
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn a_bad_or_silent_server_writes_nothing() {
    let dir = std::env::temp_dir().join(format!("pdfcraft-automation-tsa-bad-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    std::fs::write(dir.join("a.pdf"), page_pdf()).unwrap();
    let mut a = Automation::new().with_root(&dir).unwrap();
    ok(&mut a, "sign_id_create", json!({ "name": "Ada", "password": "secret12", "path": "ada.p12", "key": "p256" }));
    let doc = ok(&mut a, "doc_open", json!({ "path": "a.pdf" }))["doc"].as_u64().unwrap();
    // Nothing listens on this port once the listener is dropped.
    let closed = { TcpListener::bind("127.0.0.1:0").unwrap().local_addr().unwrap() };
    for server in ["ftp://tsa.example/", "https://user:pw@tsa.example/", &format!("http://{closed}/")] {
        let signing =
            a.call("sign_document", &json!({ "doc": doc, "id": "ada.p12", "password": "secret12", "out": "signed.pdf", "timestamp_server": server }));
        assert!(signing.is_err(), "{server}");
        let stamping = a.call("doc_timestamp", &json!({ "doc": doc, "server": server, "out": "stamped.pdf" }));
        assert!(stamping.is_err(), "{server}");
    }
    assert!(!dir.join("signed.pdf").exists() && !dir.join("stamped.pdf").exists(), "nothing written");
    assert_eq!(ok(&mut a, "sign_list", json!({ "doc": doc }))["count"], 0);
    let _ = std::fs::remove_dir_all(&dir);
}
