use super::parse_commit;

#[test]
fn a_tab_in_the_subject_becomes_a_space() {
    let commit = parse_commit("abc\x1f\x1f\x1f1913600\x1fAnn\x1fa\tb").unwrap();

    assert_eq!(commit.subject, "a b");
}

#[test]
fn an_invisible_format_character_in_the_author_and_the_subject_becomes_its_code_point() {
    let commit = parse_commit("abc\x1f\x1f\x1f1913600\x1fA\u{202e}n\x1fa\u{200b}b\u{200d}").unwrap();

    assert_eq!(commit.author, "A<U+202E>n");
    assert_eq!(commit.subject, "a<U+200B>b\u{200d}");
}
