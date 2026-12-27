//! What the desktop's message bus may send us.
#![cfg(target_os = "linux")]

use std::io::{BufRead, BufReader, Write};
use std::os::unix::net::UnixStream;
use std::time::Duration;

use futures_lite::StreamExt;
use zbus::{AuthMechanism, Guid, MessageStream, connection::Builder};

/// A signal named `member`, with `extra` header fields before those of its own.
fn signal(member: &str, flags: u8, extra: &[u8]) -> Vec<u8> {
    let mut fields = extra.to_vec();
    for (code, signature, text) in [(1u8, b'o', "/a"), (2, b's', "a.b"), (3, b's', member)] {
        fields.resize(fields.len().next_multiple_of(8), 0);
        fields.extend([code, 1, signature, 0]);
        fields.extend((text.len() as u32).to_le_bytes());
        fields.extend(text.as_bytes());
        fields.push(0);
    }
    let mut message = vec![b'l', 4, flags, 1];
    for number in [0, 1, fields.len() as u32] {
        message.extend(number.to_le_bytes());
    }
    message.extend(fields);
    message.resize(message.len().next_multiple_of(8), 0);
    message
}

/// The names of the signals that arrive when a peer sends `messages`, until one doesn't.
fn received(messages: Vec<Vec<u8>>) -> Vec<String> {
    let (ours, mut theirs) = UnixStream::pair().expect("a socket pair");
    let peer = std::thread::spawn(move || {
        let mut answers = BufReader::new(theirs.try_clone().expect("a second handle"));
        let mut line = String::new();
        for request in ["\0AUTH ANONYMOUS 7a627573\r\n", "NEGOTIATE_UNIX_FD\r\n"] {
            theirs.write_all(request.as_bytes()).expect("a request");
            answers.read_line(&mut line).expect("an answer");
        }
        theirs.write_all(b"BEGIN\r\n").expect("the start");
        for message in messages {
            theirs.write_all(&message).expect("a message");
        }
        theirs
    });
    futures_lite::future::block_on(async {
        let connection = Builder::async_io_unix_stream(ours)
            .server(Guid::generate())
            .expect("a server")
            .p2p()
            .auth_mechanism(AuthMechanism::Anonymous)
            .method_timeout(Duration::from_secs(5))
            .build()
            .await
            .expect("a connection");
        let mut stream = MessageStream::from(connection);
        let theirs = peer.join().expect("the peer");
        drop(theirs);
        let mut names = Vec::new();
        while let Some(Ok(message)) = stream.next().await {
            names.push(message.header().member().expect("a name").to_string());
        }
        names
    })
}

/// RUSTSEC-2026-0724: any program on the bus could cut us off from it with one such message.
#[test]
fn a_header_the_library_does_not_know_leaves_the_connection_open() {
    let text = [&[200, 1, b's', 0, 2, 0, 0, 0][..], b"hi\0"].concat();
    // A file descriptor that never came along, inside a variant.
    let descriptor = [201, 1, b'v', 0, 1, b'h', 0, 0, 7, 0, 0, 0].to_vec();
    // An array of structures: a string and a number of eight bytes.
    let list = [&[202, 5, b'a', b'(', b's', b't', b')', 0, 16, 0, 0, 0, 0, 0, 0, 0][..], &[1, 0, 0, 0, b'x', 0, 0, 0], &[0; 8]].concat();
    let names = received(vec![
        signal("Text", 0, &text),
        signal("Descriptor", 0, &descriptor),
        signal("List", 0, &list),
        signal("Flag", 0x80, &[]),
        signal("Last", 0, &[]),
    ]);
    assert_eq!(names, ["Text", "Descriptor", "List", "Flag", "Last"]);
}

#[test]
fn a_broken_header_is_still_refused() {
    let endless = [200, 1, b's', 0, 255, 255, 255, 255].to_vec();
    let zero = [0, 1, b'y', 0, 1].to_vec();
    let nested = [vec![200], [1, b'v', 0].repeat(80), vec![1, b'y', 0, 1]].concat();
    for broken in [endless, zero, nested] {
        assert_eq!(received(vec![signal("First", 0, &[]), signal("Broken", 0, &broken)]), ["First"]);
    }
}
