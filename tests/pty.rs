use std::process::Command;

#[test]
fn glog_in_a_pseudo_terminal_answers_its_keys_and_restores_the_terminal() {
    let output = Command::new("python3")
        .args(["-m", "unittest", "test_pty"])
        .current_dir(concat!(env!("CARGO_MANIFEST_DIR"), "/bench"))
        .env("GLOG_BINARY", env!("CARGO_BIN_EXE_glog"))
        .output()
        .unwrap();

    assert!(output.status.success(), "{}", String::from_utf8_lossy(&output.stderr));
}
