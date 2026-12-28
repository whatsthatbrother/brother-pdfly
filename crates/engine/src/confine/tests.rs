use super::*;

/// Set in this test binary when it is the process that is confined.
const CONFINED: &str = "PDFCRAFT_CONFINE_CHILD";

/// Runs the test `name` again in a process of its own; `None` in that process.
fn apart(name: &str) -> Option<std::process::Output> {
    if std::env::var_os(CONFINED).is_some() {
        return None;
    }
    let mut command = std::process::Command::new(std::env::current_exe().unwrap());
    let command = command.args(["--exact", &format!("confine::tests::{name}"), "--nocapture"]).env(CONFINED, "1");
    Some(command.output().unwrap())
}

#[test]
fn a_helper_that_takes_too_much_ends_and_one_at_rest_does_not() {
    if let Some(output) = apart("a_helper_that_takes_too_much_ends_and_one_at_rest_does_not") {
        assert_eq!(output.status.code(), Some(TOO_MUCH), "{output:?}");
        assert!(String::from_utf8_lossy(&output.stdout).contains("rested"));
        return;
    }
    let watch = Watch::start(256 << 20).unwrap();
    let held = vec![1u8; 512 << 20];
    // Its file is counted on top.
    watch.tell(Work::On(512 << 20));
    std::thread::sleep(LOOK_EVERY * 4);
    watch.tell(Work::Done);
    std::thread::sleep(LOOK_EVERY * 4);
    println!("rested");
    watch.tell(Work::On(0));
    std::thread::sleep(Duration::from_secs(20));
    drop(held);
}

#[cfg(target_os = "linux")]
#[test]
fn a_confined_helper_reads_fonts_and_neither_writes_nor_connects() {
    if let Some(output) = apart("a_confined_helper_reads_fonts_and_neither_writes_nor_connects") {
        assert!(output.status.success(), "{output:?}");
        return;
    }
    let dir = std::env::temp_dir();
    let mine = dir.join(format!("pdfcraft-confined-{}", std::process::id()));
    std::fs::write(&mine, "private").unwrap();
    let listener = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
    // On a thread of its own, as only the calling thread and its children are confined.
    let confined = std::thread::spawn({
        let (mine, address) = (mine.clone(), listener.local_addr().unwrap());
        move || {
            if !give_up_rights() {
                println!("this kernel has no Landlock");
                return;
            }
            let refused = |result: std::io::Result<()>| result.unwrap_err().kind() == std::io::ErrorKind::PermissionDenied;
            assert!(refused(std::fs::read(&mine).map(drop)), "reads a private file");
            assert!(refused(std::fs::write(&mine, "x")), "writes");
            assert!(refused(std::process::Command::new("/bin/true").status().map(drop)), "starts a program");
            // An older kernel leaves the network open: it is refused or works, but nothing else fails.
            let connected = std::net::TcpStream::connect(address);
            assert!(connected.as_ref().err().is_none_or(|e| e.kind() == std::io::ErrorKind::PermissionDenied), "{connected:?}");
            assert!(std::fs::read_dir("/usr/share").is_ok());
        }
    })
    .join();
    std::fs::remove_file(&mine).unwrap();
    confined.unwrap();
}
