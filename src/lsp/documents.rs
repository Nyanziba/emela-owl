//! Keep client versions and client URIs even when filesystem normalization
//! gives a different spelling. Apply a batch atomically in UTF-16 units.
use emela_driver::{FileSystem, OsFs};
use emela_lsp::{Overlay, position, uri_to_path};
use line_index::{LineIndex, WideEncoding, WideLineCol};
use lsp_types::{self as lsp, Uri};
use std::{
    collections::BTreeMap,
    path::{Path, PathBuf},
};

pub(super) struct Document {
    pub uri: Uri,
    pub version: i32,
    pub text: String,
    pub index: LineIndex,
    pub synced: bool,
}

fn offset(index: &LineIndex, text: &str, pos: lsp::Position) -> Option<usize> {
    let range = index.line(pos.line)?;
    let line = text
        .get(std::ops::Range::from(range))?
        .trim_end_matches(['\r', '\n']);
    if pos.character as usize > line.len() {
        return None;
    }
    let lc = index.to_utf8(
        WideEncoding::Utf16,
        WideLineCol {
            line: pos.line,
            col: pos.character,
        },
    )?;
    if lc.col as usize > line.len() {
        return None;
    }
    let off = index.offset(lc)?;
    (text.is_char_boundary(off.into()) && position(index, off) == pos).then_some(off.into())
}

impl Document {
    fn update(&mut self, changes: Vec<lsp::TextDocumentContentChangeEvent>) -> Option<()> {
        let mut text = self.text.clone();
        let mut synced = self.synced;
        for change in changes {
            if let Some(range) = change.range {
                if !synced {
                    return None;
                }
                let index = LineIndex::new(&text);
                let start = offset(&index, &text, range.start)?;
                let end = offset(&index, &text, range.end)?;
                let selected = text.get(start..end)?;
                if change
                    .range_length
                    .is_some_and(|n| n as usize != selected.encode_utf16().count())
                {
                    return None;
                }
                text.replace_range(start..end, &change.text);
            } else {
                text = change.text;
                synced = true;
            }
        }
        if !synced {
            return None;
        }
        self.index = LineIndex::new(&text);
        self.text = text;
        Some(())
    }
}

#[derive(Default)]
pub(super) struct Documents(pub BTreeMap<PathBuf, Document>);

pub(super) fn path(uri: &Uri) -> Option<PathBuf> {
    let file = uri_to_path(uri)?;
    if !matches!(
        file.extension().and_then(|s| s.to_str()),
        Some("emel" | "emelx")
    ) && !matches!(
        file.file_name().and_then(|s| s.to_str()),
        Some("Pome.toml" | "Pome.lock")
    ) {
        return None;
    }
    Some(Overlay::new(OsFs).normalize(&file))
}

impl Documents {
    pub fn open(&mut self, params: lsp::DidOpenTextDocumentParams) -> Option<()> {
        let td = params.text_document;
        let path = path(&td.uri)?;
        let index = LineIndex::new(&td.text);
        self.0.insert(
            path,
            Document {
                uri: td.uri,
                version: td.version,
                text: td.text,
                index,
                synced: true,
            },
        );
        Some(())
    }
    pub fn change(&mut self, params: lsp::DidChangeTextDocumentParams) -> Option<()> {
        let td = params.text_document;
        let doc = self.0.get_mut(&path(&td.uri)?)?;
        if td.version <= doc.version {
            return None;
        }
        doc.version = td.version;
        doc.synced = doc.update(params.content_changes).is_some();
        Some(())
    }
    pub fn save(&mut self, params: lsp::DidSaveTextDocumentParams) -> Option<()> {
        let doc = self.0.get_mut(&path(&params.text_document.uri)?)?;
        if let Some(text) = params.text {
            doc.index = LineIndex::new(&text);
            doc.text = text;
            doc.synced = true;
        }
        Some(())
    }
    pub fn close(&mut self, uri: &Uri) -> Option<Document> {
        self.0.remove(&path(uri)?)
    }
    pub fn overlay(&self) -> Overlay<OsFs> {
        let mut overlay = Overlay::new(OsFs);
        for (path, d) in &self.0 {
            if d.synced {
                overlay.set(path.clone(), d.text.clone());
            }
        }
        overlay
    }

    pub fn groups(&self, overlay: &Overlay<OsFs>) -> BTreeMap<PathBuf, Vec<&Path>> {
        let mut groups = BTreeMap::<_, Vec<_>>::new();
        for path in self.0.keys() {
            groups
                .entry(root(overlay, path))
                .or_default()
                .push(path.as_path());
        }
        groups
    }
}

pub fn root(overlay: &Overlay<OsFs>, path: &Path) -> PathBuf {
    path.ancestors()
        .skip(1)
        .find(|dir| overlay.is_file(&dir.join("Pome.toml")))
        .unwrap_or(path)
        .to_owned()
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn surrogate_and_line_boundaries_are_checked() {
        let text = "a🙂z\r\n漢\n";
        let index = LineIndex::new(text);
        let at = |line, character| offset(&index, text, lsp::Position { line, character });
        assert_eq!(at(0, 1), Some(1));
        assert_eq!(at(0, 2), None);
        assert_eq!(at(0, 3), Some(5));
        assert_eq!(at(0, 4), Some(6));
        assert_eq!(at(0, 5), None);
        assert_eq!(at(1, 1), Some(11));
        assert_eq!(at(2, 0), Some(12));
        assert_eq!(at(3, 0), None);
        assert_eq!(at(0, u32::MAX), None);
    }
}
