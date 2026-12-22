use super::History;
use crate::parse::parse_commit;

#[test]
fn a_history_is_empty_until_its_first_commit() {
    let mut history = History::default();
    assert!(history.is_empty());

    history.push(parse_commit("abc\x1f\x1f\x1f1913600\x1fAnn\x1ffirst").unwrap());

    assert!(!history.is_empty());
}
