//! A diagnostics-only companion to the official language server, with
//! explicit quick fixes. Keep transport separate from compiler output.
mod actions;
mod diagnostics;
mod documents;

use crate::Args;
use documents::Documents;
use lsp_server::{Message, Notification, Request, Response};
use serde_json::{Value, json};
use std::{
    io::{self, Write},
    sync::mpsc::{self, RecvTimeoutError},
    thread,
    time::Duration,
};

#[derive(Default)]
struct Session {
    initialized: bool,
    shutdown: bool,
    compiler: bool,
    related: bool,
    quickfix: bool,
    dirty: bool,
    documents: Documents,
}

impl Session {
    fn request(&mut self, req: Request, args: &Args, experimental: &[String]) -> Response {
        let Request { id, method, params } = req;
        if self.shutdown {
            return Response::new_err(id, -32600, "Server is shutting down".into());
        }
        match method.as_str() {
            "initialize" if !self.initialized => {
                self.initialized = true;
                self.compiler = params["initializationOptions"]["compilerDiagnostics"]
                    .as_bool()
                    .unwrap_or(true);
                let client = &params["capabilities"];
                self.related =
                    client["textDocument"]["publishDiagnostics"]["relatedInformation"] == true;
                self.quickfix = client["workspace"]["workspaceEdit"]["documentChanges"] == true
                    && client["textDocument"]["codeAction"]["codeActionLiteralSupport"].is_object();
                let mut caps = json!({
                    "positionEncoding":"utf-16",
                    "textDocumentSync":{"openClose":true,"change":2,"save":{"includeText":true}},
                    "experimental":{"emelaRevision":crate::EMELA_REVISION,
                        "emelaOfficial":args.official_mode(),"emelaSuppressionAudit":false}
                });
                if self.quickfix {
                    caps["codeActionProvider"] = json!({"codeActionKinds":["quickfix"]});
                }
                Response::new_ok(
                    id,
                    json!({"capabilities":caps,"serverInfo":{"name":crate::cli_name(),"version":crate::long_version()}}),
                )
            }
            "initialize" => Response::new_err(id, -32600, "Server already initialized".into()),
            _ if !self.initialized => {
                Response::new_err(id, -32002, "Server not initialized".into())
            }
            "shutdown" => {
                self.shutdown = true;
                self.dirty = false;
                Response::new_ok(id, Value::Null)
            }
            "textDocument/codeAction" if self.quickfix => match serde_json::from_value(params) {
                Ok(p) => {
                    Response::new_ok(id, actions::actions(&self.documents, args, experimental, p))
                }
                Err(_) => Response::new_err(id, -32602, "Invalid code action parameters".into()),
            },
            _ => Response::new_err(id, -32601, "Method not found".into()),
        }
    }

    fn notify(&mut self, n: Notification, out: &mut impl Write) -> io::Result<()> {
        if !self.initialized || self.shutdown {
            return Ok(());
        }
        let p = n.params;
        let changed = match n.method.as_str() {
            "textDocument/didOpen" => serde_json::from_value(p)
                .ok()
                .and_then(|v| self.documents.open(v)),
            "textDocument/didChange" => serde_json::from_value(p)
                .ok()
                .and_then(|v| self.documents.change(v)),
            "textDocument/didSave" => serde_json::from_value(p)
                .ok()
                .and_then(|v| self.documents.save(v)),
            "textDocument/didClose" => {
                if let Ok(v) = serde_json::from_value::<lsp_types::DidCloseTextDocumentParams>(p)
                    && let Some(doc) = self.documents.close(&v.text_document.uri)
                {
                    Message::Notification(diagnostics::publish(&doc.uri, None, Vec::new()))
                        .write(out)?;
                    Some(())
                } else {
                    None
                }
            }
            "workspace/didChangeWatchedFiles" | "workspace/didChangeConfiguration" => Some(()),
            _ => None,
        };
        self.dirty |= changed.is_some();
        Ok(())
    }
}

pub fn run(out: &mut impl Write, args: &Args, experimental: &[String]) -> io::Result<u8> {
    // Only the reader owns stdin. The existing 64 MiB worker owns analysis
    // and all framed stdout writes. Bounded buffering provides backpressure.
    let (tx, rx) = mpsc::sync_channel(64);
    thread::Builder::new()
        .name("lint-lsp-input".into())
        .spawn(move || {
            let mut input = io::stdin().lock();
            loop {
                let message = Message::read(&mut input);
                let done = !matches!(message, Ok(Some(_)));
                if tx.send(message).is_err() || done {
                    break;
                }
            }
        })?;
    let mut state = Session::default();
    loop {
        let received = if state.dirty {
            match rx.recv_timeout(Duration::from_millis(85)) {
                Ok(event) => event,
                Err(RecvTimeoutError::Timeout) => {
                    let batch = diagnostics::check(
                        args,
                        experimental,
                        &state.documents,
                        state.compiler,
                        state.related,
                    );
                    // A newer edit may already be waiting. Discard this batch
                    // before publishing anything and check the newest version.
                    if let Ok(event) = rx.try_recv() {
                        event
                    } else {
                        for n in batch {
                            Message::Notification(n).write(out)?;
                        }
                        state.dirty = false;
                        continue;
                    }
                }
                Err(RecvTimeoutError::Disconnected) => return Ok(2),
            }
        } else {
            let Ok(event) = rx.recv() else { return Ok(2) };
            event
        };
        match received {
            Ok(Some(Message::Request(r))) => {
                Message::Response(state.request(r, args, experimental)).write(out)?
            }
            Ok(Some(Message::Notification(n))) if n.method == "exit" => {
                return Ok(u8::from(!state.shutdown));
            }
            Ok(Some(Message::Notification(n))) => state.notify(n, out)?,
            Ok(Some(Message::Response(_))) => {}
            Ok(None) => return Ok(u8::from(!state.shutdown)),
            Err(_) => {
                return Err(io::Error::new(
                    io::ErrorKind::InvalidData,
                    "Invalid LSP message",
                ));
            }
        }
    }
}
