use super::*;

/// Set in this test binary when it stands in for the helper: what it does with the file.
const STAND_IN: &str = "PDFCRAFT_TRIAL_STAND_IN";

fn stand_in(does: &str) -> Command {
    let mut command = Command::new(std::env::current_exe().unwrap());
    command.args(["--exact", "trial::tests::stand_in_helper", "--nocapture"]).env(STAND_IN, does);
    command
}

/// Not a test of its own: the helper process of the tests below.
#[test]
fn stand_in_helper() {
    let Some(does) = std::env::var_os(STAND_IN) else { return };
    match does.to_str().unwrap() {
        "answers" => answer(std::io::stdin().lock(), std::io::stdout()).unwrap(),
        "ends before it has the file" => std::process::exit(3),
        does => {
            std::io::stdin().lock().read_exact(&mut [0u8; 7]).unwrap();
            println!("\n{BEGUN}");
            match does {
                "dies" => std::process::abort(),
                "opens and sleeps" => {
                    println!("{OPENED}");
                    std::thread::sleep(Duration::from_secs(60));
                }
                _ => std::thread::sleep(Duration::from_secs(60)),
            }
        }
    }
}

fn pdf() -> Arc<Vec<u8>> {
    Session::new().create_from_text("Doc", "Hello").unwrap()
}

fn try_in(does: &str, bytes: &Arc<Vec<u8>>, patience: Duration, cancelled: impl Fn() -> bool) -> Trial {
    try_with(stand_in(does), &Session::new().open_context(), bytes, Some("a password"), patience, cancelled)
}

#[test]
fn a_file_that_opens_passes_and_so_does_one_that_is_no_pdf() {
    for bytes in [pdf(), Arc::new(b"no PDF at all".to_vec())] {
        assert_eq!(try_in("answers", &bytes, PATIENCE, || false), Trial::Passed);
    }
}

/// The process ends in a way no `catch_unwind` holds back, and this one goes on.
#[test]
fn a_file_that_ends_the_helper_is_told_from_a_helper_that_never_had_it() {
    // Larger than a pipe holds: the helper ends while the file is still being sent.
    let large = Arc::new(vec![b' '; 4 << 20]);
    assert!(matches!(try_in("dies", &large, PATIENCE, || false), Trial::Stopped(_)));
    assert!(matches!(try_in("ends before it has the file", &large, PATIENCE, || false), Trial::Unknown(_)));
}

#[test]
fn a_slow_helper_a_slow_page_or_a_cancelled_open_holds_nothing_up() {
    let start = Instant::now();
    assert!(matches!(try_in("sleeps", &pdf(), Duration::from_millis(200), || false), Trial::Unknown(_)));
    assert!(matches!(try_in("sleeps", &pdf(), PATIENCE, || true), Trial::Unknown(_)));
    assert!(matches!(try_in("opens and sleeps", &pdf(), PATIENCE, || false), Trial::Unknown(_)));
    assert!(start.elapsed() < PATIENCE);
}

/// The helper opens the file as the app will: with its password, so what is inside is tried too.
#[test]
fn the_helper_is_told_the_password_and_how_the_file_opens() {
    let context = Session::new().open_context().with_safe_view(true);
    let head = head(&context, Some("pass"));
    assert_eq!(head[..3], [0, 1, 1]);
    assert_eq!(&head[7..], b"pass");
}
