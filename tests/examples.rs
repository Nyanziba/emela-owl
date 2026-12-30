mod common;
use common::*;
use std::path::Path;

#[test]
fn checkout_demo_exercises_every_rule_once_and_the_corrected_code_is_clean() {
    let examples = Path::new(env!("CARGO_MANIFEST_DIR")).join("examples");
    let before = path(&examples.join("before"), &["--review"], 1);
    let mut actual = ids(&before);
    actual.sort_unstable();
    assert_eq!(
        actual,
        [
            "EL001", "EL002", "EL003", "EL004", "EL005", "EL006", "EL101", "EL102", "EL103",
            "EL104"
        ]
    );
    assert_eq!(before["summary"]["blocking"], 6);
    assert_eq!(before["summary"]["review"], 4);
    let after = path(&examples.join("after"), &["--deny-review"], 0);
    assert_eq!(after["files"], 2);
    assert!(ids(&after).is_empty());
    assert_eq!(after["skipped"]["EL103"], 0);
}
