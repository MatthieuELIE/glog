use super::parse_commit;

#[test]
fn a_tab_in_the_subject_becomes_a_space() {
    let commit = parse_commit("abc\x1f\x1f\x1f1913600\x1fAnn\x1fa\tb").unwrap();

    assert_eq!(commit.subject, "a b");
}
