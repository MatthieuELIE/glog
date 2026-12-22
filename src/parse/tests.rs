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

#[test]
fn an_invisible_format_character_in_the_name_of_a_ref_becomes_its_code_point() {
    let refs = "HEAD -> refs/heads/a\u{202e}b, refs/heads/c\u{200b}d, refs/remotes/origin/e\u{2066}f, tag: refs/tags/v\u{feff}1";
    let commit = parse_commit(&format!("abc\x1f\x1f{refs}\x1f1913600\x1fAnn\x1fa")).unwrap();

    let names: Vec<_> = commit.refs.iter().map(|reference| reference.name.as_str()).collect();

    assert_eq!(names, ["a<U+202E>b", "c<U+200B>d", "origin/e<U+2066>f", "v<U+FEFF>1"]);
}
