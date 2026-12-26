#[cfg(target_os = "linux")]
mod linux {
    use std::fs;

    use super::super::*;

    #[test]
    fn a_unit_runs_the_program_it_names() {
        let text = unit(Path::new("/opt/my \"apps\"/100%/farhand"));
        assert!(text.contains("ExecStart=\"/opt/my \\\"apps\\\"/100%%/farhand\" --background\n"));
    }

    #[test]
    fn it_can_be_turned_on_and_off_again() {
        let folder = std::env::temp_dir().join(format!("farhand-unit-{}", std::process::id()));
        let program = Path::new("/usr/bin/farhand");
        fs::create_dir_all(&folder).unwrap();
        here::change(&folder, program, false).unwrap();
        for _ in 0..2 {
            here::change(&folder, program, true).unwrap();
        }
        let link = folder.join("graphical-session.target.wants/farhand.service");
        assert_eq!(fs::read_to_string(&link).unwrap(), unit(program));
        here::change(&folder, program, false).unwrap();
        assert!(!link.exists() && !folder.join("farhand.service").exists());
        fs::remove_dir_all(folder).unwrap();
    }
}

#[cfg(windows)]
#[test]
fn a_switch_in_the_task_manager_counts() {
    use windows_registry::{CURRENT_USER, Type};

    use super::here::{SWITCHES, change, starts};

    let name = "farhand-test";
    change(name, true).unwrap();
    assert!(starts(name));
    let switches = CURRENT_USER.create(SWITCHES).unwrap();
    for (first, on) in [(3, false), (2, true)] {
        let switch = [first, 0, 0, 0, 1, 2, 3, 4, 5, 6, 7, 8];
        switches.set_bytes(name, Type::Bytes, &switch).unwrap();
        assert_eq!(starts(name), on);
    }
    switches
        .set_bytes(name, Type::Bytes, &[3, 0, 0, 0])
        .unwrap();
    change(name, true).unwrap();
    assert!(starts(name));
    change(name, false).unwrap();
    assert!(!starts(name));
}
