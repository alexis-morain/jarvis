// The text of a file on this computer: plain text, and what docx, xlsx, pptx and OpenDocument files hold
// (they are zips of XML). PDF is not read: it would take a dependency. Everything is capped, a small zip
// can hold gigabytes.

use std::io::Read;
use std::path::Path;

use unicode_normalization::UnicodeNormalization;

use crate::local_files::{ext_name, TEXT_EXT};

/// Office files that are read, with the parts of the zip that hold their text.
const OFFICE_EXT: [&str; 6] = [".docx", ".xlsx", ".pptx", ".odt", ".ods", ".odp"];
const MAX_OFFICE_FILE: u64 = 30 * 1024 * 1024;
/// Unzipped bytes read from one file, all parts together.
const MAX_XML: u64 = 8 * 1024 * 1024;

pub fn is_office(name: &str) -> bool {
    OFFICE_EXT.contains(&ext_name(name).to_lowercase().as_str())
}

/// Whether the text of this file can be read here.
pub fn readable(name: &str) -> bool {
    is_office(name) || TEXT_EXT.contains(&ext_name(name).to_lowercase().as_str())
}

/// The text of a file, from its first `max` bytes for a plain one. None when it holds no readable text.
pub fn text_of(path: &Path, max: u64) -> Option<String> {
    let name = path.file_name()?.to_string_lossy().into_owned();
    if is_office(&name) {
        return office_text(path);
    }
    if !readable(&name) {
        return None;
    }
    let mut bytes = Vec::new();
    std::fs::File::open(path)
        .ok()?
        .take(max)
        .read_to_end(&mut bytes)
        .ok()?;
    if bytes.contains(&0) {
        return None;
    }
    Some(String::from_utf8_lossy(&bytes).into_owned())
}

fn office_text(path: &Path) -> Option<String> {
    let file = std::fs::File::open(path).ok()?;
    if file.metadata().ok()?.len() > MAX_OFFICE_FILE {
        return None;
    }
    let mut zip = zip::ZipArchive::new(file).ok()?;
    let mut parts: Vec<String> = zip
        .file_names()
        .flatten()
        .filter(|n| holds_text(n))
        .map(|n| n.to_string())
        .collect();
    // slide2 before slide10
    parts.sort_by_key(|n| (n.len(), n.clone()));
    let mut left = MAX_XML;
    let mut out = String::new();
    for part in parts {
        let Ok(f) = zip.by_name(&part) else {
            continue;
        };
        let mut xml = Vec::new();
        let _ = f.take(left).read_to_end(&mut xml);
        left = left.saturating_sub(xml.len() as u64);
        out += &xml_text(&String::from_utf8_lossy(&xml));
        out.push('\n');
        if left == 0 {
            break;
        }
    }
    (!out.trim().is_empty()).then_some(out)
}

fn holds_text(part: &str) -> bool {
    matches!(
        part,
        "word/document.xml" | "word/footnotes.xml" | "xl/sharedStrings.xml" | "content.xml"
    ) || (part.starts_with("ppt/slides/slide") && part.ends_with(".xml"))
}

/// The text between the tags, a new line at the end of each paragraph, cell text or heading.
fn xml_text(xml: &str) -> String {
    let mut out = String::new();
    let mut rest = xml;
    while let Some(open) = rest.find('<') {
        out += &unescape(&rest[..open]);
        let Some(close) = rest[open..].find('>') else {
            return out;
        };
        let tag = &rest[open + 1..open + close];
        let name = tag.split([' ', '/']).find(|s| !s.is_empty()).unwrap_or("");
        let ends = tag.starts_with('/');
        match name {
            "w:p" | "a:p" | "si" | "text:p" | "text:h" if ends => out.push('\n'),
            "w:br" | "w:cr" | "a:br" | "text:line-break" => out.push('\n'),
            "w:tab" | "text:tab" | "text:s" => out.push(' '),
            _ => {}
        }
        rest = &rest[open + close + 1..];
    }
    out
}

fn unescape(s: &str) -> String {
    if !s.contains('&') {
        return s.to_owned();
    }
    s.replace("&lt;", "<")
        .replace("&gt;", ">")
        .replace("&quot;", "\"")
        .replace("&apos;", "'")
        .replace("&amp;", "&")
}

/// Lower case, without accents, letters and digits of any alphabet only.
fn fold(s: &str) -> String {
    s.to_lowercase()
        .nfd()
        .filter(|c| !('\u{0300}'..='\u{036f}').contains(c))
        .map(|c| if c.is_alphanumeric() { c } else { ' ' })
        .collect()
}

/// The words of a request.
pub fn words(query: &str) -> Vec<String> {
    let mut out: Vec<String> = Vec::new();
    for w in fold(query).split_whitespace().take(12) {
        if !out.iter().any(|x| x == w) {
            out.push(w.to_owned());
        }
    }
    out
}

/// When the text holds every word: the line that holds the most of them, cut around the first one.
pub fn excerpt(text: &str, words: &[String], max: usize) -> Option<String> {
    let mut missing: Vec<&String> = words.iter().collect();
    let mut best: (usize, &str) = (0, "");
    for line in text.lines() {
        let folded = fold(line);
        let n = words.iter().filter(|w| folded.contains(w.as_str())).count();
        if n > 0 {
            missing.retain(|w| !folded.contains(w.as_str()));
        }
        if n > best.0 {
            best = (n, line);
        }
    }
    if words.is_empty() || !missing.is_empty() {
        return None;
    }
    let tokens: Vec<&str> = best.1.split_whitespace().collect();
    let hit = tokens
        .iter()
        .position(|t| words.iter().any(|w| fold(t).contains(w.as_str())))
        .unwrap_or(0);
    let start = hit.saturating_sub(12);
    let mut out = if start > 0 {
        "… ".to_owned()
    } else {
        String::new()
    };
    out += &tokens[start..].join(" ");
    if out.chars().count() > max {
        out = out.chars().take(max).collect();
        out.push('…');
    }
    Some(out)
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::Write;

    fn office(name: &str, part: &str, xml: &str) -> (tempfile::TempDir, std::path::PathBuf) {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join(name);
        let mut z = zip::ZipWriter::new(std::fs::File::create(&path).unwrap());
        z.start_file(part, zip::write::SimpleFileOptions::default())
            .unwrap();
        z.write_all(xml.as_bytes()).unwrap();
        z.finish().unwrap();
        (dir, path)
    }

    #[test]
    fn reads_the_paragraphs_of_a_docx() {
        let (_dir, f) = office(
            "a.docx",
            "word/document.xml",
            "<w:document><w:p w:id=\"1\"><w:r><w:t>Devis </w:t></w:r><w:r><w:t>Dupont &amp; fils</w:t></w:r></w:p><w:p><w:r><w:t>Total</w:t></w:r></w:p></w:document>",
        );
        assert_eq!(
            text_of(&f, 100).unwrap().trim(),
            "Devis Dupont & fils\nTotal"
        );
    }

    #[test]
    fn refuses_a_broken_zip_and_binary_text() {
        let dir = tempfile::tempdir().unwrap();
        let (docx, txt) = (dir.path().join("a.docx"), dir.path().join("a.txt"));
        std::fs::write(&docx, "pas un zip").unwrap();
        std::fs::write(&txt, [65, 0, 66]).unwrap();
        assert!(text_of(&docx, 100).is_none());
        assert!(text_of(&txt, 100).is_none());
        assert!(!readable("a.pdf"));
    }

    #[test]
    fn finds_words_whatever_the_accents_and_the_line() {
        let text = "Réunion du 3 mars\nLe loyer passe à 800 €\nSignature";
        assert_eq!(
            excerpt(text, &words("LOYER reunion"), 200).unwrap(),
            "Réunion du 3 mars"
        );
        assert!(excerpt(text, &words("loyer avril"), 200).is_none());
        assert!(excerpt(text, &[], 200).is_none());
        let long = format!("{} bail signé", "mot ".repeat(100));
        let cut = excerpt(&long, &words("bail"), 40).unwrap();
        assert!(cut.starts_with("… ") && cut.chars().count() == 41);
    }
}
