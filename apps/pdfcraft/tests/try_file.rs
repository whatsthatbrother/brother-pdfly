//! The program started again to try a file (#7191): it answers on its standard output and opens no window.

use std::io::Write as _;
use std::process::{Command, Stdio};

#[test]
fn started_to_try_a_file_the_app_answers_and_ends() {
    let mut helper = Command::new(env!("CARGO_BIN_EXE_brother-pdfly"))
        .arg("--try-file")
        .env_remove("DISPLAY")
        .env_remove("WAYLAND_DISPLAY")
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .spawn()
        .unwrap();
    // Scripts on, no safe view, no password; then a file that is no PDF, which the app reports itself.
    let mut input = helper.stdin.take().unwrap();
    input.write_all(&[0; 7]).and_then(|()| input.write_all(b"no PDF")).unwrap();
    drop(input);
    let answer = helper.wait_with_output().unwrap();
    assert!(answer.status.success(), "{answer:?}");
    assert_eq!(String::from_utf8_lossy(&answer.stdout).lines().collect::<Vec<_>>(), ["trial: begun", "trial: done"]);
}
