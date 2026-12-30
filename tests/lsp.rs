mod common;
#[cfg(feature = "emela-0-29")]
extern crate emela_lsp_029 as emela_lsp;
use common::*;
use lsp_types::Uri;
use serde_json::{Value, json};
use std::{
    fs,
    io::{BufRead, BufReader, Read, Write},
    path::Path,
    process::{Child, ChildStdin, Stdio},
    sync::mpsc,
    thread,
    time::Duration,
};

struct Client {
    child: Child,
    input: ChildStdin,
    frames: mpsc::Receiver<Value>,
}
fn uri(path: &Path) -> Uri {
    let abs = path
        .parent()
        .unwrap()
        .canonicalize()
        .unwrap()
        .join(path.file_name().unwrap());
    emela_lsp::path_to_uri(&abs).unwrap()
}
fn range(line: u32, start: u32, end: u32) -> Value {
    json!({"start":{"line":line,"character":start},"end":{"line":line,"character":end}})
}

impl Client {
    fn spawn() -> Self {
        Self::with_flags(&[])
    }
    fn with_flags(flags: &[&str]) -> Self {
        Self::with_command(cmd(), flags)
    }
    fn with_command(mut command: std::process::Command, flags: &[&str]) -> Self {
        let mut child = command
            .args(["--lsp", "--review"])
            .args(flags)
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::inherit())
            .spawn()
            .unwrap();
        let input = child.stdin.take().unwrap();
        let mut out = BufReader::new(child.stdout.take().unwrap());
        let (tx, frames) = mpsc::channel();
        thread::spawn(move || {
            loop {
                let mut header = String::new();
                if out.read_line(&mut header).unwrap() == 0 {
                    break;
                }
                let len = header
                    .strip_prefix("Content-Length: ")
                    .unwrap()
                    .trim()
                    .parse::<usize>()
                    .unwrap();
                header.clear();
                out.read_line(&mut header).unwrap();
                assert_eq!(header, "\r\n");
                let mut bytes = vec![0; len];
                out.read_exact(&mut bytes).unwrap();
                let value: Value = serde_json::from_slice(&bytes).unwrap();
                assert_eq!(value["jsonrpc"], "2.0");
                if tx.send(value).is_err() {
                    break;
                }
            }
        });
        Self {
            child,
            input,
            frames,
        }
    }
    fn send(&mut self, message: Value) {
        let bytes = serde_json::to_vec(&message).unwrap();
        write!(self.input, "Content-Length: {}\r\n\r\n", bytes.len()).unwrap();
        self.input.write_all(&bytes).unwrap();
        self.input.flush().unwrap();
    }
    fn next(&self) -> Value {
        self.frames.recv_timeout(Duration::from_secs(20)).unwrap()
    }
    fn notify(&mut self, method: &str, params: Value) {
        self.send(json!({"jsonrpc":"2.0","method":method,"params":params}));
    }
    fn request(&mut self, id: u32, method: &str, params: Value) -> Value {
        self.send(json!({"jsonrpc":"2.0","id":id,"method":method,"params":params}));
        let res = self.next();
        assert_eq!(res["id"], id, "{res}");
        res
    }
    fn init(&mut self, compiler: bool) {
        self.init_as(compiler, "emela-owl");
    }
    fn init_as(&mut self, compiler: bool, source: &str) {
        let r=self.request(1,"initialize",json!({"processId":null,
            "initializationOptions":{"compilerDiagnostics":compiler},
            "capabilities":{"workspace":{"workspaceEdit":{"documentChanges":true}},
                "textDocument":{"publishDiagnostics":{"relatedInformation":true},"codeAction":{"codeActionLiteralSupport":{}}}}}));
        assert_eq!(r["result"]["capabilities"]["positionEncoding"], "utf-16");
        assert_eq!(r["result"]["capabilities"]["textDocumentSync"]["change"], 2);
        assert_eq!(
            r["result"]["capabilities"]["codeActionProvider"]["codeActionKinds"][0],
            "quickfix"
        );
        assert_eq!(r["result"]["serverInfo"]["name"], source);
        self.notify("initialized", json!({}));
    }
    fn open(&mut self, uri: &Uri, text: &str) {
        self.notify(
            "textDocument/didOpen",
            json!({"textDocument":{"uri":uri,"languageId":"emela","version":1,"text":text}}),
        )
    }
    fn change(&mut self, uri: &Uri, version: u32, changes: Value) {
        self.notify(
            "textDocument/didChange",
            json!({"textDocument":{"uri":uri,"version":version},"contentChanges":changes}),
        )
    }
    fn close(&mut self, uri: &Uri) {
        self.notify("textDocument/didClose", json!({"textDocument":{"uri":uri}}));
        let msg = self.next();
        assert_eq!(msg["params"]["uri"], json!(uri));
        assert_eq!(msg["params"]["diagnostics"], json!([]));
    }
    fn diagnostics(&self, uri: &Uri, version: u32) -> Value {
        let v = self.next();
        assert_eq!(v["method"], "textDocument/publishDiagnostics", "{v}");
        assert_eq!(v["params"]["uri"], json!(uri), "{v}");
        assert_eq!(v["params"]["version"], version, "{v}");
        v["params"]["diagnostics"].clone()
    }
    fn exit(&mut self, code: i32) {
        self.notify("exit", Value::Null);
        for _ in 0..250 {
            if let Some(s) = self.child.try_wait().unwrap() {
                assert_eq!(s.code(), Some(code));
                return;
            }
            thread::sleep(Duration::from_millis(20));
        }
        panic!("LSP process did not exit");
    }
    fn finish(&mut self) {
        let r = self.request(99, "shutdown", Value::Null);
        assert_eq!(r.get("result"), Some(&Value::Null));
        self.exit(0);
    }
}
impl Drop for Client {
    fn drop(&mut self) {
        let _ = self.child.kill();
        let _ = self.child.wait();
    }
}

#[test]
fn incremental_utf16_unsaved_changes_stale_versions_errors_and_clearing() {
    let tmp = tempfile::Builder::new()
        .prefix("日本 # test")
        .tempdir()
        .unwrap();
    let file = tmp.path().join("hello.emel");
    fs::write(&file, "fn old() { 1 }").unwrap();
    let uri = uri(&file);
    let mut c = Client::spawn();
    c.init(true);
    let prefix = "fn f() { (\"a🙂\", ";
    let start = prefix.encode_utf16().count() as u32;
    c.open(&uri, &format!("# 未保存\r\n{prefix}todo()) }}\r\n"));
    let d = c.diagnostics(&uri, 1);
    assert_eq!(d[0]["code"], "EL001");
    assert_eq!(d[0]["source"], "emela-owl");
    assert_eq!(d[0]["range"], range(1, start, start + 6));
    c.change(
        &uri,
        2,
        json!([{"range":range(1,start,start+6),"rangeLength":6,"text":"1"}]),
    );
    assert_eq!(c.diagnostics(&uri, 2), json!([]));
    c.change(&uri, 1, json!([{"text":"fn bad() { todo() }"}]));
    c.change(&uri, 3, json!([{"text":"fn broken() { missing() }"}]));
    let broken = c.diagnostics(&uri, 3);
    assert_eq!(broken[0]["severity"], 1, "{broken}");
    c.change(&uri, 4, json!([{"text":"fn f() { \"🙂\" }"}]));
    assert_eq!(c.diagnostics(&uri, 4), json!([]));
    c.change(&uri, 5, json!([{"range":range(0,11,11),"text":"invalid"}]));
    assert_eq!(c.diagnostics(&uri, 5)[0]["code"], "LINT_INCOMPLETE");
    c.notify(
        "textDocument/didSave",
        json!({"textDocument":{"uri":uri},"text":"fn f(){ 4 }"}),
    );
    assert_eq!(c.diagnostics(&uri, 5), json!([]));
    c.close(&uri);
    c.finish();
    assert_eq!(fs::read_to_string(file).unwrap(), "fn old() { 1 }");
}

#[test]
fn one_project_combines_new_and_modified_modules_and_invalidates_on_close() {
    let tmp = project(&[("src/lib.emel", "fn original(){ 1 }")]);
    let base = tmp.path().join("src/lib.emel");
    let other = tmp.path().join("src/store.emel");
    let (a, b) = (uri(&base), uri(&other));
    let mut c = Client::spawn();
    c.init(false);
    c.open(&a, "import Store\npub fn f(n: Int) { Store.read(n) }");
    let missing = c.diagnostics(&a, 1);
    assert_eq!(missing[0]["code"], "LINT_INCOMPLETE");
    c.open(
        &b,
        "pub fn read(n: Int) -> Int { if n>0 { n + 1 } else { n + 1 } }",
    );
    let arows = c.diagnostics(&a, 1);
    assert!(!arows.to_string().contains("LINT_INCOMPLETE"));
    let d = c.diagnostics(&b, 1);
    let branch = d
        .as_array()
        .unwrap()
        .iter()
        .find(|r| r["code"] == "EL005")
        .unwrap();
    assert_eq!(branch["relatedInformation"][0]["location"]["uri"], json!(b));
    c.change(
        &b,
        2,
        json!([{"text":"pub fn read(n: Int) -> Int { n - 4 }"}]),
    );
    c.diagnostics(&a, 1);
    assert_eq!(c.diagnostics(&b, 2), json!([]));
    c.close(&b);
    assert_eq!(c.diagnostics(&a, 1)[0]["code"], "LINT_INCOMPLETE");
    fs::write(&other, "pub fn read(n: Int) -> Int { n + 4 }").unwrap();
    c.notify(
        "workspace/didChangeWatchedFiles",
        json!({"changes":[{"uri":b,"type":1}]}),
    );
    assert!(!c.diagnostics(&a, 1).to_string().contains("LINT_INCOMPLETE"));
    c.finish();
    assert_eq!(fs::read_to_string(base).unwrap(), "fn original(){ 1 }");
}

#[test]
fn quick_fix_is_versioned_checks_the_in_memory_project_and_never_writes() {
    let tmp = tempfile::tempdir().unwrap();
    let file = tmp.path().join("new_file.emel");
    let uri = uri(&file);
    let mut c = Client::spawn();
    c.init(true);
    c.open(&uri, "fn ready(b: Bool) { if b { True } else { False } }");
    let diagnostics = c.diagnostics(&uri, 1);
    assert_eq!(diagnostics[0]["code"], "EL619");
    let query = json!({"textDocument":{"uri":uri},"range":diagnostics[0]["range"],"context":{"diagnostics":diagnostics}});
    let a = c.request(2, "textDocument/codeAction", query);
    let change = &a["result"][0]["edit"]["documentChanges"][0];
    assert_eq!(change["textDocument"]["version"], 1, "{a}");
    assert_eq!(change["edits"][0]["newText"], "b");
    assert_eq!(change["edits"][0]["range"], diagnostics[0]["range"]);
    c.change(&uri,2,json!([{"text":"fn f(a: Bool,b: Bool){ if a { if b { True } else { False } } else { b } }"}]));
    let d = c.diagnostics(&uri, 2);
    let r = c.request(
        3,
        "textDocument/codeAction",
        json!({"textDocument":{"uri":uri},"range":d[0]["range"],"context":{"diagnostics":d}}),
    );
    assert_eq!(r["result"], json!([]));
    assert!(!file.exists());
    c.finish();
}

#[test]
fn protocol_state_and_unsupported_requests() {
    let mut c = Client::spawn();
    assert_eq!(
        c.request(7, "textDocument/hover", json!({}))["error"]["code"],
        -32002
    );
    c.init(false);
    assert_eq!(
        c.request(8, "textDocument/hover", json!({}))["error"]["code"],
        -32601
    );
    assert_eq!(
        c.request(9, "initialize", json!({}))["error"]["code"],
        -32600
    );
    assert_eq!(
        c.request(10, "textDocument/codeAction", json!({}))["error"]["code"],
        -32602
    );
    c.exit(1);
}

#[test]
fn quick_fixes_match_the_diagnostic_and_respect_client_filtering() {
    let tmp = tempfile::tempdir().unwrap();
    let file = tmp.path().join("new_file.emel");
    let uri = uri(&file);
    let mut c = Client::spawn();
    c.init(true);
    let src = "# 中🙂\r\nfn more(n: Int) {\r\n  answer = n + 3\r\n  answer\r\n}\r\n\
               fn same(v: Option[Int]) { v.map(|n| n) }\r\n";
    c.open(&uri, src);
    let ds = c.diagnostics(&uri, 1);
    for (i, (code, replacement)) in [("EL207", "n + 3"), ("EL309", "v")].into_iter().enumerate() {
        let d = ds
            .as_array()
            .unwrap()
            .iter()
            .find(|d| d["code"] == code)
            .unwrap();
        let mut query = json!({"textDocument":{"uri":uri},"range":d["range"],"context":{
            "diagnostics":[d], "only":["refactor"]
        }});
        let id = 10 + i as u32 * 3;
        let denied = c.request(id, "textDocument/codeAction", query.clone());
        assert_eq!(denied["result"], json!([]));
        query["context"]["only"] = json!(["quickfix"]);
        let r = c.request(id + 1, "textDocument/codeAction", query.clone());
        assert_eq!(r["result"].as_array().unwrap().len(), 1, "{r}");
        let action = &r["result"][0];
        assert_eq!(action["diagnostics"][0]["code"], code);
        let edit = &action["edit"]["documentChanges"][0];
        assert_eq!(edit["textDocument"]["uri"], json!(uri));
        assert_eq!(edit["textDocument"]["version"], 1);
        assert_eq!(edit["edits"][0]["newText"], replacement);
        assert_eq!(edit["edits"][0]["range"]["start"], d["range"]["start"]);
        query["context"]["diagnostics"][0]["source"] = json!("another-linter");
        assert_eq!(
            c.request(id + 2, "textDocument/codeAction", query)["result"],
            json!([])
        );
    }
    assert!(!file.exists());
    c.finish();
}

#[test]
fn official_warning_does_not_pause_even_when_duplicate_compiler_errors_are_hidden() {
    let temp = tempfile::tempdir().unwrap();
    let file = temp.path().join("off.emel");
    fs::write(&file, "fn old() { 1 }").unwrap();
    let uri = uri(&file);
    let mut c = Client::with_flags(&["--official"]);
    c.init(false);
    c.open(
        &uri,
        "# 🙂\npub fn price(n: Int) { n * 2 }\nfn missing() { todo() }\n",
    );
    let rows = c.diagnostics(&uri, 1);
    let ds = rows.as_array().unwrap();
    assert!(ds.iter().any(|d| d["code"] == "EL001"));
    assert!(!rows.to_string().contains("LINT_INCOMPLETE"));
    let official = ds.iter().find(|d| d["code"] == "W3003");
    if cfg!(feature = "emela-0-29") {
        assert!(official.is_none());
    } else {
        let d = official.unwrap();
        assert_eq!(d["severity"], 2);
        assert_eq!(d["source"], "emela");
        assert_eq!(d["range"], range(1, 7, 12));
    }
    c.change(
        &uri,
        2,
        json!([{"text":"pub fn price(n: Int) -> Int { n * 2 }"}]),
    );
    assert_eq!(c.diagnostics(&uri, 2), json!([]));
    c.close(&uri);
}

#[test]
fn legacy_editor_clients_keep_their_diagnostic_source_and_actions() {
    let tmp = tempfile::tempdir().unwrap();
    let path = tmp.path().join("existing.emel");
    fs::write(&path, "fn ready(b: Bool) { b }").unwrap();
    let uri = uri(&path);
    let mut c = Client::with_command(legacy_cmd(), &[]);
    c.init_as(true, "emela-lint");
    c.open(&uri, "fn ready(b: Bool) { if b { True } else { False } }");
    let d = c.diagnostics(&uri, 1);
    assert_eq!(d[0]["source"], "emela-lint");
    let response = c.request(
        2,
        "textDocument/codeAction",
        json!({
            "textDocument":{"uri":uri},"range":d[0]["range"],"context":{"diagnostics":d}
        }),
    );
    assert!(response["result"][0]["edit"].is_object(), "{response}");
    c.finish();
}
