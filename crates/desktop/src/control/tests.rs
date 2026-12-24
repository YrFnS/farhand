use super::*;

#[test]
fn a_device_is_found_by_the_start_of_its_name() {
    let names = ["Pixel 9", "Pixel Tablet", "Desk", "desk lamp"];
    let find = |said| find(&names, |name| name, said).copied();
    assert_eq!(find("DESK"), Ok("Desk"));
    assert_eq!(find("pixel t"), Ok("Pixel Tablet"));
    assert!(find("pixel").unwrap_err().contains("Pixel 9, Pixel Tablet"));
    assert!(find("laptop").is_err());
}

#[test]
fn nonsense_gets_an_answer_and_no_action() {
    struct Pipe(std::io::Cursor<Vec<u8>>, Vec<u8>);
    impl Read for Pipe {
        fn read(&mut self, buf: &mut [u8]) -> std::io::Result<usize> {
            self.0.read(buf)
        }
    }
    impl Write for Pipe {
        fn write(&mut self, buf: &[u8]) -> std::io::Result<usize> {
            self.1.write(buf)
        }
        fn flush(&mut self) -> std::io::Result<()> {
            Ok(())
        }
    }
    let handler: Handler = Box::new(|_| panic!("it was no request"));
    let mut pipe = Pipe(
        std::io::Cursor::new(u32::MAX.to_le_bytes().to_vec()),
        vec![],
    );
    serve(&mut pipe, &handler);
    let answer: Answer = read_frame(&mut pipe.1.as_slice(), LIMIT).unwrap();
    assert!(!answer.ok);
}

#[cfg(unix)]
#[test]
fn a_second_farhand_talks_to_the_first() {
    use std::fs;
    use std::os::unix::fs::PermissionsExt;

    let folder = std::env::temp_dir().join(format!("farhand-control-{}", std::process::id()));
    fs::create_dir_all(&folder).unwrap();
    assert_eq!(channel::ask_in(&folder, &Request::Status), Ok(None));

    let first = Instance::claim_in(&folder).unwrap().unwrap();
    // What a crash leaves behind doesn't stop the next start.
    fs::write(folder.join("farhand.sock"), "").unwrap();
    first
        .listen(Box::new(|request| Answer::yes(format!("{request:?}"))))
        .unwrap();
    assert!(Instance::claim_in(&folder).unwrap().is_none());
    let mode = fs::metadata(folder.join("farhand.sock"))
        .unwrap()
        .permissions()
        .mode();
    assert_eq!(mode & 0o777, 0o600);

    let answer = channel::ask_in(&folder, &Request::Stop).unwrap().unwrap();
    assert_eq!(answer, Answer::yes("Stop"));
    drop(first);
    assert_eq!(channel::ask_in(&folder, &Request::Stop), Ok(None));
    assert!(Instance::claim_in(&folder).unwrap().is_some());
    fs::remove_dir_all(folder).unwrap();
}

#[cfg(unix)]
#[test]
fn a_stop_waits_for_nobody() {
    use std::os::unix::net::UnixStream;
    use std::sync::mpsc::channel;
    use std::time::{Duration, Instant};

    let folder = std::env::temp_dir().join(format!("farhand-stop-{}", std::process::id()));
    std::fs::create_dir_all(&folder).unwrap();
    let first = Instance::claim_in(&folder).unwrap().unwrap();
    let (asked, is_asked) = channel();
    first
        .listen(Box::new(move |request| {
            if request == Request::Status {
                asked.send(()).unwrap();
                std::thread::sleep(Duration::from_secs(3));
            }
            Answer::yes("done")
        }))
        .unwrap();
    // One that says nothing, and one whose answer takes its time.
    let _silent = UnixStream::connect(folder.join("farhand.sock")).unwrap();
    let slow = {
        let folder = folder.clone();
        std::thread::spawn(move || channel::ask_in(&folder, &Request::Status))
    };
    is_asked.recv_timeout(Duration::from_secs(5)).unwrap();
    let start = Instant::now();
    let answer = channel::ask_in(&folder, &Request::Stop).unwrap().unwrap();
    assert!(answer.ok);
    assert!(
        start.elapsed() < Duration::from_secs(1),
        "{:?}",
        start.elapsed()
    );
    assert!(slow.join().unwrap().unwrap().is_some());
    std::fs::remove_dir_all(folder).unwrap();
}
