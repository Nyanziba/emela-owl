"""Parsing tests for the optional cross-check of bundled public argument names."""

from pathlib import Path
import sys
import tempfile
import unittest

sys.path.insert(0, str(Path(__file__).resolve().parent))
import check_labels as api


class Signatures(unittest.TestCase):
    def test_shared_signature(self):
        row = "| `one`, `two` | `fn(x: Int, text: String) -> Shape` | notes |"
        self.assertEqual(list(api.documented(row)), [("one", ["x", "text"]), ("two", ["x", "text"])])

    def test_multiple_signatures_do_not_share_the_first_label(self):
        row = "| `run`, `read` | `run[A](f: fn() -> A) -> Box[A]`, `read[A](a: Box[A]) -> A` | |"
        self.assertEqual(list(api.documented(row)), [("run", ["f"]), ("read", ["a"])])

    def test_nested_and_multiline_signatures(self):
        source = """# pub fn fake(x: Int)
pub fn fold[A, B](
  input: List[(A, B)], # comma, and closing paren )
  cb: fn(A, B) -> B fails E uses { X, Y },
) -> B
fn private() { 1 }
pub pure fn pi() -> Float
"""
        self.assertEqual(dict(api.declarations(source)), {"fold": (["input", "cb"], 2), "pi": ([], 7)})

    def test_source_and_table_must_be_in_the_same_module(self):
        with tempfile.TemporaryDirectory() as tmp:
            root = Path(tmp)
            spec = root / "spec/library/api.md"
            spec.parent.mkdir(parents=True)
            source = root / "crates/emela-core/lib/std/item.emel"
            source.parent.mkdir(parents=True)
            source.write_text("pub fn name(id: Int) -> Int\n")
            spec.write_text("### Std.Item (`std/item.emel`)\n| `name` | `name(key: Int) -> Int` | x |\n"
                            "### Other\n| `name` | `name(other: Int) -> Int` | y |\n")
            data = api.compare(root)
            self.assertEqual(data["compared"], 1)
            self.assertEqual(data["differences"][0]["actual"], ["id"])
            self.assertEqual(data["differences"][0]["documented"], ["key"])


if __name__ == "__main__":
    unittest.main()
