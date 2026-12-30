mod common;
use common::*;
use std::fs;

const BEFORE: &str = include_str!("../examples/simplify.emel");

const FIXED_FUNCTIONS: &str = r#"# 送料を3加え、発送条件と割引の有無を確認する例です。📦
pub fn add_shipping(price: Int) -> Int {
  price + 3
}

fn ready(packed: Bool) { packed }

fn can_ship(paid: Bool) { paid }

fn discount(amount: Option[Int]) -> Option[Int] {
  amount
}

fn bulk(items: Int) -> Bool { (items > 3) }

"#;

#[test]
fn preview_then_apply_crlf_permissions_and_idempotence() {
    let temp = project(&[("src/lib.emel", &BEFORE.replace('\n', "\r\n"))]);
    let root = temp.path();
    let file = root.join("src/lib.emel");
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        fs::set_permissions(&file, fs::Permissions::from_mode(0o640)).unwrap();
    }
    let initial = snapshots(root);
    let report = path(root, &["--review"], 0);
    assert_eq!(ids(&report), ["EL207", "EL619", "EL619", "EL309", "EL619"]);
    assert!(report.get("fixes").is_none());
    let dry = path(root, &["--fix-dry-run", "--deny-review", "--limit", "1"], 1);
    let changes = &dry["fixes"];
    assert_eq!(changes["changes"], 5);
    assert_eq!(changes["before"], 5);
    assert_eq!(changes["after"], 0);
    assert_eq!(changes["applied"], false);
    assert_eq!(changes["files"][0], "src/lib.emel");
    assert!(
        changes["patch"]
            .as_str()
            .unwrap()
            .contains("--- a/src/lib.emel")
    );
    assert_eq!(initial, snapshots(root));
    let result = path(root, &["--fix", "--deny-review"], 0);
    assert!(ids(&result).is_empty());
    assert_eq!(result["fixes"]["applied"], true);
    assert_eq!(result["fixes"]["written"], changes["files"]);
    assert_eq!(result["fixes"]["patch"], changes["patch"]);
    assert_eq!(
        fs::read_to_string(&file).unwrap(),
        format!(
            "{FIXED_FUNCTIONS}@test{}",
            BEFORE.split_once("@test").unwrap().1
        )
        .replace('\n', "\r\n")
    );
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        assert_eq!(file.metadata().unwrap().permissions().mode() & 0o777, 0o640);
    }
    let fixed = snapshots(root);
    let again = path(root, &["--fix"], 0);
    assert_eq!(again["fixes"]["changes"], 0);
    assert_eq!(fixed, snapshots(root));
}

#[test]
fn test_sources_effects_comments_and_unproven_expressions_are_left_intact() {
    let input = r#"fn other(b: Bool) { b }
fn call(b: Bool) { if other(b) { True } else { False } }
fn reason(b: Bool) { if b { True } else { False } } # user note
fn quotient(a: Int, b: Int) {
  r = a / b
  r
}
fn commented(n: Int) {
  r = n + 2
  # keep this explanation and the named binding
  r
}
@test
fn behavior() {
  assert if other(True) { True } else { False }
}
"#;
    let temp = project(&[
        ("src/lib.emel", input),
        (
            "test/example.emel",
            "fn helper(b: Bool) { if b { True } else { False } }\n",
        ),
    ]);
    let base = snapshots(temp.path());
    let r = path(temp.path(), &["--fix", "--only", "EL207,EL619"], 0);
    assert!(ids(&r).len() >= 5);
    assert_eq!(r["fixes"]["changes"], 0);
    assert_eq!(snapshots(temp.path()), base);
}

#[test]
fn edited_subset_is_verified_against_rules_not_selected_for_display() {
    let temp = project(&[(
        "src/lib.emel",
        "fn branch(a: Bool, b: Bool) { if a { if b { True } else { False } } else { b } }",
    )]);
    let base = snapshots(temp.path());
    let r = path(temp.path(), &["--fix", "--only", "EL619"], 2);
    assert!(ids(&r).contains(&"FIX001"));
    assert!(
        r["diagnostics"][0]["message"]
            .as_str()
            .unwrap()
            .contains("EL005")
    );
    assert_eq!(snapshots(temp.path()), base);
}

#[test]
fn explicit_only_and_ignore_control_changes_across_files() {
    let temp = project(&[
        (
            "src/lib.emel",
            "fn valid(b: Bool) { if b { True } else { False } }\n",
        ),
        (
            "src/second.emel",
            "fn target(n: Int) {\n  changed = n + 3\n  changed\n}\n",
        ),
        ("src/third.emel", "fn also(b: Bool) { !(!b) }\n"),
    ]);
    let root = temp.path();
    let some = path(root, &["--fix", "--ignore", "EL207"], 0);
    assert_eq!(some["fixes"]["changes"], 2);
    assert_eq!(some["fixes"]["written"].as_array().unwrap().len(), 2);
    assert!(
        fs::read_to_string(root.join("src/second.emel"))
            .unwrap()
            .contains("changed")
    );
    let only = path(root, &["--fix", "--only", "EL207"], 0);
    assert_eq!(only["fixes"]["changes"], 1);
    assert_eq!(only["fixes"]["written"][0], "src/second.emel");
}

#[test]
fn invalid_input_and_conflicting_modes_cannot_write() {
    let temp = project(&[
        ("src/lib.emel", BEFORE),
        ("src/error.emel", "fn broken(){ missing() }"),
    ]);
    let before = snapshots(temp.path());
    for args in [
        &["--fix"][..],
        &["--fix", "--fix-dry-run"],
        &["--fix", "--diff", "HEAD"],
        &["--fix", "--baseline", "no.json"],
        &["--fix-dry-run", "--sarif"],
    ] {
        path(temp.path(), args, 2);
    }
    assert_eq!(snapshots(temp.path()), before);
    stdin(BEFORE, &["--fix"], 2);
    stdin(BEFORE, &["--fix-dry-run"], 2);
}

#[cfg(unix)]
#[test]
fn symlinks_and_linked_directories_are_not_edit_targets() {
    use std::os::unix::fs::symlink;
    let temp = project(&[("src/lib.emel", BEFORE)]);
    let root = temp.path();
    let file = root.join("src/lib.emel");
    symlink(&file, root.join("linked.emel")).unwrap();
    symlink(root.join("src"), root.join("alias")).unwrap();
    for path_name in ["linked.emel", "alias/lib.emel"] {
        let r = path(&root.join(path_name), &["--fix"], 2);
        assert!(ids(&r).contains(&"FIX001"));
    }
    assert_eq!(fs::read_to_string(&file).unwrap(), BEFORE);
    assert!(root.join("linked.emel").is_symlink());
}

#[cfg(any(unix, windows))]
#[test]
fn hard_links_are_not_edit_targets() {
    let temp = project(&[("src/lib.emel", BEFORE)]);
    let file = temp.path().join("src/lib.emel");
    let alias = temp.path().join("hard.emel");
    fs::hard_link(&file, &alias).unwrap();
    let r = path(&file, &["--fix"], 2);
    assert!(ids(&r).contains(&"FIX001"));
    assert_eq!(fs::read_to_string(&file).unwrap(), BEFORE);
    assert_eq!(fs::read_to_string(&alias).unwrap(), BEFORE);
}

#[test]
fn explicit_file_target_never_edits_imports_or_siblings() {
    let src = "import Helper\npub fn f(n: Int) { Helper.add(n) }\nfn keep(b: Bool) { if b { True } else { False } }\n";
    let imported = "pub fn add(n: Int) {\n  result = n + 4\n  result\n}\n";
    let temp = project(&[("src/lib.emel", src), ("src/helper.emel", imported)]);
    let root = temp.path();
    let r = path(&root.join("src/lib.emel"), &["--fix"], 0);
    assert_eq!(r["fixes"]["written"], serde_json::json!(["src/lib.emel"]));
    assert_eq!(
        fs::read_to_string(root.join("src/helper.emel")).unwrap(),
        imported
    );
    assert_eq!(ids(&r), ["EL207"]);
}
