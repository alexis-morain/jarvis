// The files the Dialogue writes: docx, xlsx and pptx are zipped XML, built here from the simple text the
// model writes (Markdown, one "## " title per slide, rows separated by ";" per sheet). The same parsers
// give the page its preview, so what is shown is what is in the file.

use std::io::{Cursor, Write};

use serde_json::{json, Value};
use zip::write::SimpleFileOptions;
use zip::{CompressionMethod, ZipWriter};

use crate::regex_once::optional_regex;

pub const KINDS: [&str; 5] = ["docx", "xlsx", "pptx", "md", "html"];

const XML: &str = "<?xml version=\"1.0\" encoding=\"UTF-8\" standalone=\"yes\"?>\n";
const MAX_ROWS: usize = 5000;
const MAX_COLS: usize = 100;
const MAX_SLIDES: usize = 100;

/// The bytes of the file of this kind.
pub fn build(kind: &str, source: &str) -> Result<Vec<u8>, String> {
    let parts = match kind {
        "docx" => docx(source),
        "xlsx" => xlsx(source),
        "pptx" => pptx(source),
        "md" => return Ok(source.as_bytes().to_vec()),
        "html" => return Ok(guard_html(source).into_bytes()),
        _ => return Err("Ce type de fichier n'est pas pris en charge.".to_owned()),
    };
    zip_parts(&parts).map_err(|e| format!("Le fichier n'a pas pu être fabriqué : {e}"))
}

/// What the page draws for a file it can't render from its source alone.
pub fn preview(kind: &str, source: &str) -> Value {
    match kind {
        "xlsx" => json!({ "sheets": sheets(source).iter().map(|s| json!({
            "name": s.name,
            "rows": s.rows.iter().map(|r| r.iter().map(Cell::shown).collect::<Vec<_>>()).collect::<Vec<_>>(),
        })).collect::<Vec<_>>() }),
        "pptx" => json!({ "slides": slides(source).iter().map(|s| json!({
            "title": plain(&s.title),
            "lines": s.lines.iter().map(|l| json!({
                "text": plain(&l.text), "bullet": l.bullet, "level": l.level,
            })).collect::<Vec<_>>(),
            "cover": s.cover,
        })).collect::<Vec<_>>() }),
        "html" => json!({ "html": guard_html(source) }),
        _ => Value::Null,
    }
}

/// A mockup opened in a browser must not fetch or send anything: its own policy comes first in the page.
pub fn guard_html(source: &str) -> String {
    const POLICY: &str = "<meta http-equiv=\"Content-Security-Policy\" content=\"default-src 'none'; style-src 'unsafe-inline'; script-src 'unsafe-inline'; img-src data:; font-src data:; media-src data:; form-action 'none'; base-uri 'none'\">";
    let head = format!("<!doctype html>\n<meta charset=\"utf-8\">\n{POLICY}\n");
    let rest = optional_regex(r"(?i)^\s*<!doctype[^>]*>\s*")
        .map(|re| re.replace(source, "").into_owned())
        .unwrap_or_else(|| source.to_owned());
    if source.starts_with(&head) {
        return source.to_owned();
    }
    head + &rest
}

fn zip_parts(parts: &[(String, String)]) -> Result<Vec<u8>, zip::result::ZipError> {
    let mut zip = ZipWriter::new(Cursor::new(Vec::new()));
    let options = SimpleFileOptions::default().compression_method(CompressionMethod::Deflated);
    for (name, body) in parts {
        zip.start_file(name.as_str(), options)?;
        zip.write_all(body.as_bytes())?;
    }
    Ok(zip.finish()?.into_inner())
}

/// Text made safe for XML: the five characters escaped, what XML forbids dropped.
fn esc(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    for c in s.chars() {
        match c {
            '&' => out.push_str("&amp;"),
            '<' => out.push_str("&lt;"),
            '>' => out.push_str("&gt;"),
            '"' => out.push_str("&quot;"),
            '\'' => out.push_str("&apos;"),
            '\t' | '\n' => out.push(c),
            c if (c as u32) < 0x20 || matches!(c as u32, 0xFFFE | 0xFFFF) => {}
            c => out.push(c),
        }
    }
    out
}

fn part(name: &str, body: String) -> (String, String) {
    (name.to_owned(), format!("{XML}{body}"))
}

fn content_types(overrides: &[(String, &str)]) -> (String, String) {
    let list: String = overrides
        .iter()
        .map(|(name, kind)| format!("<Override PartName=\"{name}\" ContentType=\"application/vnd.openxmlformats-officedocument.{kind}+xml\"/>"))
        .collect();
    part(
        "[Content_Types].xml",
        format!("<Types xmlns=\"http://schemas.openxmlformats.org/package/2006/content-types\"><Default Extension=\"rels\" ContentType=\"application/vnd.openxmlformats-package.relationships+xml\"/><Default Extension=\"xml\" ContentType=\"application/xml\"/>{list}</Types>"),
    )
}

/// Relationships, numbered rId1, rId2… in the given order.
fn rels(name: &str, list: &[(&str, String)]) -> (String, String) {
    let body: String = list
        .iter()
        .enumerate()
        .map(|(i, (kind, target))| format!("<Relationship Id=\"rId{}\" Type=\"http://schemas.openxmlformats.org/officeDocument/2006/relationships/{kind}\" Target=\"{target}\"/>", i + 1))
        .collect();
    part(
        name,
        format!("<Relationships xmlns=\"http://schemas.openxmlformats.org/package/2006/relationships\">{body}</Relationships>"),
    )
}

// ---------- Markdown ----------

#[derive(Debug, PartialEq)]
struct Run {
    text: String,
    bold: bool,
    italic: bool,
    code: bool,
}

/// Bold, italic and code of one line; a link becomes "label (address)".
fn runs(line: &str) -> Vec<Run> {
    let c: Vec<char> = line.chars().collect();
    let mut out: Vec<Run> = Vec::new();
    let (mut text, mut bold, mut italic) = (String::new(), false, false);
    let mut i = 0;
    let find = |from: usize, what: char| (from..c.len()).find(|&j| c[j] == what);
    let double =
        |from: usize| (from..c.len().saturating_sub(1)).any(|j| c[j] == '*' && c[j + 1] == '*');
    macro_rules! flush {
        () => {
            if !text.is_empty() {
                out.push(Run {
                    text: std::mem::take(&mut text),
                    bold,
                    italic,
                    code: false,
                });
            }
        };
    }
    while i < c.len() {
        let next = c.get(i + 1).copied();
        match c[i] {
            '\\' if next.is_some_and(|n| n.is_ascii_punctuation()) => {
                text.extend(next);
                i += 2;
                continue;
            }
            '`' => {
                if let Some(end) = find(i + 1, '`') {
                    flush!();
                    out.push(Run {
                        text: c[i + 1..end].iter().collect(),
                        bold,
                        italic,
                        code: true,
                    });
                    i = end + 1;
                    continue;
                }
                text.push('`');
            }
            '*' if next == Some('*') && (bold || double(i + 2)) => {
                flush!();
                bold = !bold;
                i += 2;
                continue;
            }
            '*' if italic && i > 0 && !c[i - 1].is_whitespace() => {
                flush!();
                italic = false;
            }
            '*' if !italic
                && next.is_some_and(|n| !n.is_whitespace() && n != '*')
                && find(i + 2, '*').is_some() =>
            {
                flush!();
                italic = true;
            }
            '[' => {
                let link = find(i + 1, ']')
                    .filter(|&j| c.get(j + 1) == Some(&'('))
                    .and_then(|j| find(j + 2, ')').map(|k| (j, k)));
                if let Some((j, k)) = link {
                    let label: String = c[i + 1..j].iter().collect();
                    let url: String = c[j + 2..k].iter().collect();
                    text.push_str(&label);
                    if url != label {
                        text.push_str(&format!(" ({url})"));
                    }
                    i = k + 1;
                    continue;
                }
                text.push('[');
            }
            other => text.push(other),
        }
        i += 1;
    }
    flush!();
    out
}

/// The line without its Markdown marks.
fn plain(line: &str) -> String {
    runs(line).into_iter().map(|r| r.text).collect()
}

#[derive(Debug, PartialEq)]
enum Block {
    Heading(usize, String),
    Para(String),
    Quote(String),
    Item {
        ordered: bool,
        level: usize,
        text: String,
        list: usize,
    },
    Table(Vec<Vec<String>>),
    Code(String),
}

fn item_of(line: &str) -> Option<(bool, usize, String)> {
    let re = optional_regex(r"^(\s*)(?:([-*+•])|(\d{1,3})[.)])\s+(.*)$")?;
    let c = re.captures(line)?;
    let indent: usize = c[1].chars().map(|x| if x == '\t' { 2 } else { 1 }).sum();
    Some((
        c.get(3).is_some(),
        (indent / 2).min(2),
        c[4].trim().to_owned(),
    ))
}

fn cells_of(line: &str) -> Vec<String> {
    let t = line.trim().trim_start_matches('|').trim_end_matches('|');
    t.replace("\\|", "\u{1}")
        .split('|')
        .map(|x| x.trim().replace('\u{1}', "|"))
        .collect()
}

fn blocks(source: &str) -> Vec<Block> {
    let lines: Vec<&str> = source.lines().collect();
    let mut out: Vec<Block> = Vec::new();
    let mut para: Vec<&str> = Vec::new();
    let mut list = 0usize;
    let mut i = 0;
    let end = |para: &mut Vec<&str>, out: &mut Vec<Block>| {
        if !para.is_empty() {
            out.push(Block::Para(para.join(" ")));
            para.clear();
        }
    };
    while i < lines.len() {
        let t = lines[i].trim();
        if t.starts_with("```") {
            end(&mut para, &mut out);
            i += 1;
            while i < lines.len() && !lines[i].trim().starts_with("```") {
                out.push(Block::Code(lines[i].to_owned()));
                i += 1;
            }
        } else if t.is_empty() || t == "---" || t == "***" {
            end(&mut para, &mut out);
        } else if t.starts_with('#') && t.trim_start_matches('#').starts_with(' ') {
            end(&mut para, &mut out);
            let level = t.len() - t.trim_start_matches('#').len();
            out.push(Block::Heading(
                level.min(6),
                t.trim_start_matches('#').trim().to_owned(),
            ));
        } else if t.starts_with('|') {
            end(&mut para, &mut out);
            let mut rows: Vec<Vec<String>> = Vec::new();
            while i < lines.len() && lines[i].trim().starts_with('|') {
                let row = cells_of(lines[i]);
                // the "|---|:--:|" line under the header is not a row
                let rule = row
                    .iter()
                    .all(|x| !x.is_empty() && x.chars().all(|c| c == '-' || c == ':'));
                if !rule {
                    rows.push(row);
                }
                i += 1;
            }
            out.push(Block::Table(rows));
            continue;
        } else if let Some((ordered, level, text)) = item_of(lines[i]) {
            end(&mut para, &mut out);
            // a new numbered list starts again at 1
            if !matches!(out.last(), Some(Block::Item { .. })) {
                list += 1;
            }
            out.push(Block::Item {
                ordered,
                level,
                text,
                list,
            });
        } else if let Some(q) = t.strip_prefix('>') {
            end(&mut para, &mut out);
            out.push(Block::Quote(q.trim().to_owned()));
        } else {
            para.push(t);
        }
        i += 1;
    }
    end(&mut para, &mut out);
    out
}

// ---------- docx ----------

fn w_runs(line: &str, all_bold: bool) -> String {
    runs(line)
        .iter()
        .map(|r| {
            let mut p = String::new();
            if r.code {
                p += "<w:rFonts w:ascii=\"Consolas\" w:hAnsi=\"Consolas\" w:cs=\"Consolas\"/>";
            }
            if r.bold || all_bold {
                p += "<w:b/>";
            }
            if r.italic {
                p += "<w:i/>";
            }
            let p = if p.is_empty() {
                p
            } else {
                format!("<w:rPr>{p}</w:rPr>")
            };
            format!(
                "<w:r>{p}<w:t xml:space=\"preserve\">{}</w:t></w:r>",
                esc(&r.text)
            )
        })
        .collect()
}

fn w_para(props: &str, body: &str) -> String {
    let props = if props.is_empty() {
        String::new()
    } else {
        format!("<w:pPr>{props}</w:pPr>")
    };
    format!("<w:p>{props}{body}</w:p>")
}

fn w_table(rows: &[Vec<String>]) -> String {
    let cols = rows.iter().map(Vec::len).max().unwrap_or(1).max(1);
    let width = 9000 / cols;
    let grid: String = (0..cols)
        .map(|_| format!("<w:gridCol w:w=\"{width}\"/>"))
        .collect();
    let body: String = rows
        .iter()
        .enumerate()
        .map(|(n, row)| {
            let cells: String = (0..cols)
                .map(|i| {
                    let text = row.get(i).map(String::as_str).unwrap_or("");
                    let shade = if n == 0 { "<w:shd w:val=\"clear\" w:color=\"auto\" w:fill=\"EDE9FE\"/>" } else { "" };
                    format!("<w:tc><w:tcPr><w:tcW w:w=\"{width}\" w:type=\"dxa\"/>{shade}</w:tcPr>{}</w:tc>", w_para("<w:spacing w:after=\"0\"/>", &w_runs(text, n == 0)))
                })
                .collect();
            format!("<w:tr>{cells}</w:tr>")
        })
        .collect();
    let borders: String = ["top", "left", "bottom", "right", "insideH", "insideV"]
        .iter()
        .map(|s| format!("<w:{s} w:val=\"single\" w:sz=\"4\" w:space=\"0\" w:color=\"BFBFBF\"/>"))
        .collect();
    // Word wants a paragraph between two tables and after the last one
    format!("<w:tbl><w:tblPr><w:tblW w:w=\"5000\" w:type=\"pct\"/><w:tblBorders>{borders}</w:tblBorders><w:tblCellMar><w:left w:w=\"100\" w:type=\"dxa\"/><w:right w:w=\"100\" w:type=\"dxa\"/></w:tblCellMar></w:tblPr><w:tblGrid>{grid}</w:tblGrid>{body}</w:tbl><w:p/>")
}

const W: &str = "xmlns:w=\"http://schemas.openxmlformats.org/wordprocessingml/2006/main\"";

fn docx(source: &str) -> Vec<(String, String)> {
    let blocks = blocks(source);
    let mut body = String::new();
    // every numbered list gets its own numbering, so that it starts at 1
    let mut ordered: Vec<usize> = Vec::new();
    for b in &blocks {
        body += &match b {
            Block::Heading(n, t) => w_para(
                &format!("<w:pStyle w:val=\"Heading{}\"/>", (*n).min(3)),
                &w_runs(t, false),
            ),
            Block::Para(t) => w_para("", &w_runs(t, false)),
            Block::Quote(t) => w_para("<w:pStyle w:val=\"Quote\"/>", &w_runs(t, false)),
            Block::Code(t) => w_para(
                "<w:pStyle w:val=\"Code\"/>",
                &format!("<w:r><w:t xml:space=\"preserve\">{}</w:t></w:r>", esc(t)),
            ),
            Block::Item {
                ordered: o,
                level,
                text,
                list,
            } => {
                let id = if *o {
                    if !ordered.contains(list) {
                        ordered.push(*list);
                    }
                    2 + ordered.iter().position(|x| x == list).unwrap_or(0)
                } else {
                    1
                };
                w_para(&format!("<w:pStyle w:val=\"ListParagraph\"/><w:numPr><w:ilvl w:val=\"{level}\"/><w:numId w:val=\"{id}\"/></w:numPr>"), &w_runs(text, false))
            }
            Block::Table(rows) => w_table(rows),
        };
    }
    let document = format!("<w:document {W}><w:body>{body}<w:sectPr><w:pgSz w:w=\"11906\" w:h=\"16838\"/><w:pgMar w:top=\"1418\" w:right=\"1418\" w:bottom=\"1418\" w:left=\"1418\" w:header=\"708\" w:footer=\"708\" w:gutter=\"0\"/></w:sectPr></w:body></w:document>");

    let style = |id: &str, name: &str, ppr: &str, rpr: &str| {
        format!("<w:style w:type=\"paragraph\" w:styleId=\"{id}\"><w:name w:val=\"{name}\"/><w:basedOn w:val=\"Normal\"/><w:next w:val=\"Normal\"/><w:qFormat/><w:pPr>{ppr}</w:pPr><w:rPr>{rpr}</w:rPr></w:style>")
    };
    let heading = |n: usize, size: usize| {
        style(
            &format!("Heading{n}"),
            &format!("heading {n}"),
            &format!("<w:keepNext/><w:spacing w:before=\"240\" w:after=\"120\"/><w:outlineLvl w:val=\"{}\"/>", n - 1),
            &format!("<w:b/><w:color w:val=\"4C1D95\"/><w:sz w:val=\"{size}\"/>"),
        )
    };
    let styles = format!(
        "<w:styles {W}><w:docDefaults><w:rPrDefault><w:rPr><w:rFonts w:ascii=\"Calibri\" w:hAnsi=\"Calibri\" w:cs=\"Calibri\" w:eastAsia=\"Calibri\"/><w:sz w:val=\"22\"/></w:rPr></w:rPrDefault><w:pPrDefault><w:pPr><w:spacing w:after=\"160\" w:line=\"264\" w:lineRule=\"auto\"/></w:pPr></w:pPrDefault></w:docDefaults><w:style w:type=\"paragraph\" w:default=\"1\" w:styleId=\"Normal\"><w:name w:val=\"Normal\"/><w:qFormat/></w:style>{}{}{}{}{}{}</w:styles>",
        heading(1, 36),
        heading(2, 28),
        heading(3, 24),
        style("Quote", "Quote", "<w:ind w:left=\"567\"/>", "<w:i/><w:color w:val=\"555555\"/>"),
        style("Code", "Code", "<w:spacing w:after=\"0\"/><w:ind w:left=\"284\"/>", "<w:rFonts w:ascii=\"Consolas\" w:hAnsi=\"Consolas\" w:cs=\"Consolas\"/><w:sz w:val=\"19\"/>"),
        style("ListParagraph", "List Paragraph", "<w:spacing w:after=\"60\"/>", ""),
    );

    let levels = |format: &str, texts: [&str; 3]| -> String {
        (0..3)
            .map(|l| format!("<w:lvl w:ilvl=\"{l}\"><w:start w:val=\"1\"/><w:numFmt w:val=\"{format}\"/><w:lvlText w:val=\"{}\"/><w:lvlJc w:val=\"left\"/><w:pPr><w:ind w:left=\"{}\" w:hanging=\"360\"/></w:pPr></w:lvl>", texts[l], 720 * (l + 1)))
            .collect()
    };
    let mut numbering = format!("<w:numbering {W}><w:abstractNum w:abstractNumId=\"0\">{}</w:abstractNum><w:abstractNum w:abstractNumId=\"1\">{}</w:abstractNum><w:num w:numId=\"1\"><w:abstractNumId w:val=\"0\"/></w:num>",
        levels("bullet", ["•", "◦", "▪"]),
        levels("decimal", ["%1.", "%2.", "%3."]),
    );
    for i in 0..ordered.len() {
        numbering += &format!("<w:num w:numId=\"{}\"><w:abstractNumId w:val=\"1\"/><w:lvlOverride w:ilvl=\"0\"><w:startOverride w:val=\"1\"/></w:lvlOverride></w:num>", 2 + i);
    }
    numbering += "</w:numbering>";

    vec![
        content_types(&[
            (
                "/word/document.xml".to_owned(),
                "wordprocessingml.document.main",
            ),
            ("/word/styles.xml".to_owned(), "wordprocessingml.styles"),
            (
                "/word/numbering.xml".to_owned(),
                "wordprocessingml.numbering",
            ),
        ]),
        rels(
            "_rels/.rels",
            &[("officeDocument", "word/document.xml".to_owned())],
        ),
        part("word/document.xml", document),
        part("word/styles.xml", styles),
        part("word/numbering.xml", numbering),
        rels(
            "word/_rels/document.xml.rels",
            &[
                ("styles", "styles.xml".to_owned()),
                ("numbering", "numbering.xml".to_owned()),
            ],
        ),
    ]
}

// ---------- xlsx ----------

#[derive(Debug, PartialEq)]
enum Cell {
    Empty,
    Text(String),
    /// The value and its style: 0 plain, 2 percent, 3 date, 4 euros.
    Number(f64, u8),
    Bool(bool),
    Formula(String),
}

impl Cell {
    fn shown(&self) -> String {
        match self {
            Cell::Empty => String::new(),
            Cell::Text(t) => t.clone(),
            Cell::Number(n, 2) => format!("{} %", (n * 10_000.0).round() / 100.0),
            Cell::Number(n, 3) => chrono::NaiveDate::from_ymd_opt(1899, 12, 30)
                .and_then(|d| d.checked_add_signed(chrono::Duration::days(*n as i64)))
                .map(|d| d.format("%d/%m/%Y").to_string())
                .unwrap_or_default(),
            Cell::Number(n, 4) => format!("{n} €"),
            Cell::Number(n, _) => n.to_string(),
            Cell::Bool(b) => if *b { "VRAI" } else { "FAUX" }.to_owned(),
            Cell::Formula(f) => format!("={f}"),
        }
    }
}

struct Sheet {
    name: String,
    rows: Vec<Vec<Cell>>,
}

/// A formula that reaches outside the file (network, other program, other file) stays as text:
/// its content may come from a page or a mail.
fn risky(formula: &str) -> bool {
    let f = formula.to_uppercase();
    f.contains('|')
        || f.contains('[')
        || f.contains("://")
        || f.contains("\\\\")
        || [
            "WEBSERVICE",
            "FILTERXML",
            "HYPERLINK",
            "IMPORT",
            "IMAGE(",
            "RTD(",
            "CALL(",
            "REGISTER",
            "DDE",
            "EXEC(",
            "STOCKHISTORY",
        ]
        .iter()
        .any(|x| f.contains(x))
}

fn cell_of(raw: &str) -> Cell {
    let t = raw.trim();
    if t.is_empty() {
        return Cell::Empty;
    }
    if let Some(rest) = t.strip_prefix('\'') {
        return Cell::Text(rest.to_owned());
    }
    if let Some(f) = t.strip_prefix('=') {
        return if f.is_empty() || risky(f) {
            Cell::Text(t.to_owned())
        } else {
            Cell::Formula(f.to_owned())
        };
    }
    match t.to_uppercase().as_str() {
        "VRAI" | "TRUE" => return Cell::Bool(true),
        "FAUX" | "FALSE" => return Cell::Bool(false),
        _ => {}
    }
    if let Ok(d) = chrono::NaiveDate::parse_from_str(t, "%Y-%m-%d") {
        if let Some(zero) = chrono::NaiveDate::from_ymd_opt(1899, 12, 30) {
            let days = (d - zero).num_days();
            if t.len() == 10 && days > 0 {
                return Cell::Number(days as f64, 3);
            }
        }
    }
    let (body, style) = if let Some(x) = t.strip_suffix('%') {
        (x, 2)
    } else if let Some(x) = t.strip_suffix('€') {
        (x, 4)
    } else {
        (t, 0)
    };
    // "1 234,5" is a number; "0612…" and long codes stay as written
    let n: String = body
        .chars()
        .filter(|c| !matches!(c, ' ' | '\u{a0}' | '\u{202f}'))
        .collect();
    let spaced = optional_regex(r"^-?\d{1,3}([ \u{a0}\u{202f}]\d{3})*([.,]\d+)?$");
    let grouped = !body.trim().contains([' ', '\u{a0}', '\u{202f}'])
        || spaced.is_some_and(|re| re.is_match(body.trim()));
    let valid =
        optional_regex(r"^-?(0|[1-9]\d{0,14})([.,]\d+)?$").is_some_and(|re| re.is_match(&n));
    match n.replace(',', ".").parse::<f64>() {
        Ok(v) if valid && grouped => Cell::Number(if style == 2 { v / 100.0 } else { v }, style),
        _ => Cell::Text(t.to_owned()),
    }
}

/// Cells separated by ";", a cell between quotes may hold one.
fn split_row(line: &str) -> Vec<String> {
    let mut out = vec![String::new()];
    let mut quoted = false;
    let mut chars = line.chars().peekable();
    while let Some(c) = chars.next() {
        let at_start = out.last().is_some_and(|s| s.trim().is_empty());
        let Some(cell) = out.last_mut() else { break };
        match c {
            '"' if quoted && chars.peek() == Some(&'"') => {
                cell.push('"');
                chars.next();
            }
            '"' if quoted => quoted = false,
            '"' if at_start => {
                cell.clear();
                quoted = true;
            }
            ';' if !quoted => out.push(String::new()),
            c => cell.push(c),
        }
    }
    out
}

/// A sheet name Excel accepts, different from the ones before.
fn sheet_name(raw: &str, before: &[Sheet]) -> String {
    let clean: String = raw
        .chars()
        .filter(|c| !matches!(c, '[' | ']' | ':' | '*' | '?' | '/' | '\\') && !c.is_control())
        .take(28)
        .collect();
    let clean = clean.trim().trim_matches('\'').to_owned();
    let base = if clean.is_empty() {
        format!("Feuille {}", before.len() + 1)
    } else {
        clean
    };
    let mut name = base.clone();
    let mut n = 2;
    while before
        .iter()
        .any(|s| s.name.to_lowercase() == name.to_lowercase())
    {
        name = format!("{base} {n}");
        n += 1;
    }
    name
}

fn sheets(source: &str) -> Vec<Sheet> {
    let mut out: Vec<Sheet> = Vec::new();
    for line in source.lines() {
        let t = line.trim();
        if let Some(name) = t.strip_prefix("## ") {
            let name = sheet_name(name, &out);
            out.push(Sheet {
                name,
                rows: Vec::new(),
            });
            continue;
        }
        if t.starts_with("```") {
            continue;
        }
        if out.is_empty() {
            if t.is_empty() {
                continue;
            }
            out.push(Sheet {
                name: "Feuille 1".to_owned(),
                rows: Vec::new(),
            });
        }
        if let Some(s) = out.last_mut() {
            if s.rows.len() < MAX_ROWS {
                s.rows.push(
                    split_row(t)
                        .iter()
                        .take(MAX_COLS)
                        .map(|c| cell_of(c))
                        .collect(),
                );
            }
        }
    }
    for s in &mut out {
        while s
            .rows
            .last()
            .is_some_and(|r| r.iter().all(|c| *c == Cell::Empty))
        {
            s.rows.pop();
        }
    }
    if out.is_empty() {
        out.push(Sheet {
            name: "Feuille 1".to_owned(),
            rows: Vec::new(),
        });
    }
    out.truncate(30);
    out
}

fn column(mut i: usize) -> String {
    let mut out = Vec::new();
    loop {
        out.push(b'A' + (i % 26) as u8);
        if i < 26 {
            break;
        }
        i = i / 26 - 1;
    }
    out.iter().rev().map(|&b| b as char).collect()
}

const S: &str = "xmlns=\"http://schemas.openxmlformats.org/spreadsheetml/2006/main\"";
const R: &str = "xmlns:r=\"http://schemas.openxmlformats.org/officeDocument/2006/relationships\"";

fn sheet_xml(sheet: &Sheet) -> String {
    let cols = sheet.rows.iter().map(Vec::len).max().unwrap_or(0);
    let widths: String = (0..cols)
        .map(|i| {
            let longest = sheet
                .rows
                .iter()
                .filter_map(|r| r.get(i))
                .map(|c| match c {
                    Cell::Formula(_) => 12,
                    c => c.shown().chars().count(),
                })
                .max()
                .unwrap_or(0);
            format!(
                "<col min=\"{n}\" max=\"{n}\" width=\"{}\" customWidth=\"1\"/>",
                (longest + 3).clamp(10, 60),
                n = i + 1
            )
        })
        .collect();
    let widths = if widths.is_empty() {
        widths
    } else {
        format!("<cols>{widths}</cols>")
    };
    let rows: String = sheet
        .rows
        .iter()
        .enumerate()
        .map(|(y, row)| {
            let cells: String = row
                .iter()
                .enumerate()
                .map(|(x, cell)| {
                    let at = format!("{}{}", column(x), y + 1);
                    // the first row is the header
                    let head = if y == 0 { " s=\"1\"" } else { "" };
                    match cell {
                        Cell::Empty => String::new(),
                        Cell::Text(t) => format!("<c r=\"{at}\" t=\"inlineStr\"{head}><is><t xml:space=\"preserve\">{}</t></is></c>", esc(t)),
                        Cell::Number(n, 0) => format!("<c r=\"{at}\"{head}><v>{n}</v></c>"),
                        Cell::Number(n, style) => format!("<c r=\"{at}\" s=\"{style}\"><v>{n}</v></c>"),
                        Cell::Bool(b) => format!("<c r=\"{at}\" t=\"b\"{head}><v>{}</v></c>", u8::from(*b)),
                        Cell::Formula(f) => format!("<c r=\"{at}\"{head}><f>{}</f></c>", esc(f)),
                    }
                })
                .collect();
            format!("<row r=\"{}\">{cells}</row>", y + 1)
        })
        .collect();
    format!("<worksheet {S}><sheetViews><sheetView workbookViewId=\"0\"><pane ySplit=\"1\" topLeftCell=\"A2\" activePane=\"bottomLeft\" state=\"frozen\"/></sheetView></sheetViews><sheetFormatPr defaultRowHeight=\"15\"/>{widths}<sheetData>{rows}</sheetData></worksheet>")
}

fn xlsx(source: &str) -> Vec<(String, String)> {
    let sheets = sheets(source);
    let mut types = vec![
        ("/xl/workbook.xml".to_owned(), "spreadsheetml.sheet.main"),
        ("/xl/styles.xml".to_owned(), "spreadsheetml.styles"),
    ];
    let mut links: Vec<(&str, String)> = Vec::new();
    let mut list = String::new();
    let mut parts = Vec::new();
    for (i, s) in sheets.iter().enumerate() {
        let n = i + 1;
        types.push((
            format!("/xl/worksheets/sheet{n}.xml"),
            "spreadsheetml.worksheet",
        ));
        links.push(("worksheet", format!("worksheets/sheet{n}.xml")));
        list += &format!(
            "<sheet name=\"{}\" sheetId=\"{n}\" r:id=\"rId{n}\"/>",
            esc(&s.name)
        );
        parts.push(part(&format!("xl/worksheets/sheet{n}.xml"), sheet_xml(s)));
    }
    links.push(("styles", "styles.xml".to_owned()));
    let styles = format!("<styleSheet {S}><numFmts count=\"1\"><numFmt numFmtId=\"164\" formatCode=\"#,##0.00\\ &quot;€&quot;\"/></numFmts><fonts count=\"2\"><font><sz val=\"11\"/><name val=\"Calibri\"/></font><font><b/><sz val=\"11\"/><name val=\"Calibri\"/></font></fonts><fills count=\"3\"><fill><patternFill patternType=\"none\"/></fill><fill><patternFill patternType=\"gray125\"/></fill><fill><patternFill patternType=\"solid\"><fgColor rgb=\"FFEDE9FE\"/></patternFill></fill></fills><borders count=\"1\"><border><left/><right/><top/><bottom/><diagonal/></border></borders><cellStyleXfs count=\"1\"><xf/></cellStyleXfs><cellXfs count=\"5\"><xf xfId=\"0\"/><xf xfId=\"0\" fontId=\"1\" fillId=\"2\" applyFont=\"1\" applyFill=\"1\"/><xf xfId=\"0\" numFmtId=\"10\" applyNumberFormat=\"1\"/><xf xfId=\"0\" numFmtId=\"14\" applyNumberFormat=\"1\"/><xf xfId=\"0\" numFmtId=\"164\" applyNumberFormat=\"1\"/></cellXfs><cellStyles count=\"1\"><cellStyle name=\"Normal\" xfId=\"0\" builtinId=\"0\"/></cellStyles></styleSheet>");
    parts.extend([
        content_types(&types),
        rels("_rels/.rels", &[("officeDocument", "xl/workbook.xml".to_owned())]),
        // no stored results: the app computes the formulas when it opens the file
        part("xl/workbook.xml", format!("<workbook {S} {R}><sheets>{list}</sheets><calcPr calcId=\"0\" fullCalcOnLoad=\"1\"/></workbook>")),
        part("xl/styles.xml", styles),
        rels("xl/_rels/workbook.xml.rels", &links),
    ]);
    parts
}

// ---------- pptx ----------

struct Line {
    text: String,
    bullet: bool,
    level: usize,
}

struct Slide {
    title: String,
    lines: Vec<Line>,
    cover: bool,
}

fn slides(source: &str) -> Vec<Slide> {
    let mut out: Vec<Slide> = Vec::new();
    for raw in source.lines() {
        let t = raw.trim();
        if t.is_empty() || t == "---" || t.starts_with("```") {
            continue;
        }
        if let Some(title) = t.strip_prefix("## ") {
            out.push(Slide {
                title: title.trim().to_owned(),
                lines: Vec::new(),
                cover: false,
            });
        } else if let Some(title) = t.strip_prefix("# ") {
            out.push(Slide {
                title: title.trim().to_owned(),
                lines: Vec::new(),
                cover: true,
            });
        } else {
            if out.is_empty() {
                out.push(Slide {
                    title: String::new(),
                    lines: Vec::new(),
                    cover: false,
                });
            }
            let line = match item_of(raw) {
                Some((_, level, text)) => Line {
                    text,
                    bullet: true,
                    level,
                },
                None => Line {
                    text: t.trim_start_matches('#').trim().to_owned(),
                    bullet: false,
                    level: 0,
                },
            };
            if let Some(s) = out.last_mut() {
                if s.lines.len() < 30 {
                    s.lines.push(line);
                }
            }
        }
    }
    out.truncate(MAX_SLIDES);
    if out.is_empty() {
        out.push(Slide {
            title: String::new(),
            lines: Vec::new(),
            cover: true,
        });
    }
    out
}

const P: &str = "xmlns:a=\"http://schemas.openxmlformats.org/drawingml/2006/main\" xmlns:r=\"http://schemas.openxmlformats.org/officeDocument/2006/relationships\" xmlns:p=\"http://schemas.openxmlformats.org/presentationml/2006/main\"";
const TREE: &str =
    "<p:nvGrpSpPr><p:cNvPr id=\"1\" name=\"\"/><p:cNvGrpSpPr/><p:nvPr/></p:nvGrpSpPr><p:grpSpPr/>";

fn a_runs(line: &str, size: usize, color: &str, all_bold: bool) -> String {
    runs(line)
        .iter()
        .map(|r| {
            let b = if r.bold || all_bold { " b=\"1\"" } else { "" };
            let i = if r.italic { " i=\"1\"" } else { "" };
            format!("<a:r><a:rPr lang=\"fr-FR\" sz=\"{size}\"{b}{i} dirty=\"0\"><a:solidFill><a:schemeClr val=\"{color}\"/></a:solidFill></a:rPr><a:t>{}</a:t></a:r>", esc(&r.text))
        })
        .collect()
}

/// A rectangle or a text box; sizes are in EMU.
fn shape(id: usize, name: &str, at: [usize; 4], fill: &str, text: &str) -> String {
    let [x, y, w, h] = at;
    let fill = if fill.is_empty() {
        "<a:noFill/>".to_owned()
    } else {
        format!("<a:solidFill><a:schemeClr val=\"{fill}\"/></a:solidFill>")
    };
    let body = if text.is_empty() {
        String::new()
    } else {
        format!("<p:txBody><a:bodyPr wrap=\"square\" anchor=\"t\"><a:normAutofit/></a:bodyPr><a:lstStyle/>{text}</p:txBody>")
    };
    format!("<p:sp><p:nvSpPr><p:cNvPr id=\"{id}\" name=\"{name}\"/><p:cNvSpPr/><p:nvPr/></p:nvSpPr><p:spPr><a:xfrm><a:off x=\"{x}\" y=\"{y}\"/><a:ext cx=\"{w}\" cy=\"{h}\"/></a:xfrm><a:prstGeom prst=\"rect\"><a:avLst/></a:prstGeom>{fill}</p:spPr>{body}</p:sp>")
}

fn slide_xml(s: &Slide) -> String {
    let size = match s.lines.len() {
        0..=6 => 2400,
        7..=10 => 2000,
        _ => 1600,
    };
    let body: String = s
        .lines
        .iter()
        .map(|l| {
            let props = if l.bullet {
                let indent = 342_900;
                format!("<a:pPr marL=\"{}\" indent=\"-{indent}\"><a:spcBef><a:spcPts val=\"600\"/></a:spcBef><a:buClr><a:schemeClr val=\"accent1\"/></a:buClr><a:buChar char=\"•\"/></a:pPr>", indent * (l.level + 1))
            } else {
                "<a:pPr><a:spcBef><a:spcPts val=\"600\"/></a:spcBef><a:buNone/></a:pPr>".to_owned()
            };
            let size = if l.level == 0 { size } else { size - 200 };
            format!("<a:p>{props}{}</a:p>", a_runs(&l.text, size, "dk1", false))
        })
        .collect();
    let mut shapes = String::new();
    if s.cover {
        shapes += &shape(2, "Bande", [0, 0, 228_600, 6_858_000], "accent1", "");
        shapes += &shape(
            3,
            "Titre",
            [914_400, 1_828_800, 10_363_200, 1_900_000],
            "",
            &format!("<a:p>{}</a:p>", a_runs(&s.title, 4400, "dk2", true)),
        );
        if !body.is_empty() {
            shapes += &shape(
                4,
                "Sous-titre",
                [914_400, 3_900_000, 10_363_200, 2_000_000],
                "",
                &body,
            );
        }
    } else {
        shapes += &shape(
            2,
            "Titre",
            [762_000, 457_200, 10_668_000, 900_000],
            "",
            &format!("<a:p>{}</a:p>", a_runs(&s.title, 3200, "dk2", true)),
        );
        shapes += &shape(
            3,
            "Trait",
            [853_440, 1_417_320, 1_097_280, 54_864],
            "accent1",
            "",
        );
        if !body.is_empty() {
            shapes += &shape(
                4,
                "Contenu",
                [762_000, 1_737_360, 10_668_000, 4_572_000],
                "",
                &body,
            );
        }
    }
    format!("<p:sld {P}><p:cSld><p:spTree>{TREE}{shapes}</p:spTree></p:cSld><p:clrMapOvr><a:masterClrMapping/></p:clrMapOvr></p:sld>")
}

fn theme() -> String {
    let colors: String = [
        ("dk1", "1F1B2E"),
        ("lt1", "FFFFFF"),
        ("dk2", "4C1D95"),
        ("lt2", "F5F3FF"),
        ("accent1", "7C4DFF"),
        ("accent2", "EC608E"),
        ("accent3", "FF9240"),
        ("accent4", "2E9E83"),
        ("accent5", "3B82F6"),
        ("accent6", "A855F7"),
        ("hlink", "2563EB"),
        ("folHlink", "7C3AED"),
    ]
    .iter()
    .map(|(n, c)| format!("<a:{n}><a:srgbClr val=\"{c}\"/></a:{n}>"))
    .collect();
    let font = "<a:latin typeface=\"Calibri\"/><a:ea typeface=\"\"/><a:cs typeface=\"\"/>";
    let fill = "<a:solidFill><a:schemeClr val=\"phClr\"/></a:solidFill>".repeat(3);
    let line =
        "<a:ln w=\"9525\"><a:solidFill><a:schemeClr val=\"phClr\"/></a:solidFill></a:ln>".repeat(3);
    let effect = "<a:effectStyle><a:effectLst/></a:effectStyle>".repeat(3);
    format!("<a:theme xmlns:a=\"http://schemas.openxmlformats.org/drawingml/2006/main\" name=\"Nemos\"><a:themeElements><a:clrScheme name=\"Nemos\">{colors}</a:clrScheme><a:fontScheme name=\"Nemos\"><a:majorFont>{font}</a:majorFont><a:minorFont>{font}</a:minorFont></a:fontScheme><a:fmtScheme name=\"Nemos\"><a:fillStyleLst>{fill}</a:fillStyleLst><a:lnStyleLst>{line}</a:lnStyleLst><a:effectStyleLst>{effect}</a:effectStyleLst><a:bgFillStyleLst>{fill}</a:bgFillStyleLst></a:fmtScheme></a:themeElements></a:theme>")
}

fn pptx(source: &str) -> Vec<(String, String)> {
    let slides = slides(source);
    let mut types = vec![
        (
            "/ppt/presentation.xml".to_owned(),
            "presentationml.presentation.main",
        ),
        (
            "/ppt/slideMasters/slideMaster1.xml".to_owned(),
            "presentationml.slideMaster",
        ),
        (
            "/ppt/slideLayouts/slideLayout1.xml".to_owned(),
            "presentationml.slideLayout",
        ),
        ("/ppt/theme/theme1.xml".to_owned(), "theme"),
    ];
    let mut links: Vec<(&str, String)> = vec![
        ("slideMaster", "slideMasters/slideMaster1.xml".to_owned()),
        ("theme", "theme/theme1.xml".to_owned()),
    ];
    let mut ids = String::new();
    let mut parts = Vec::new();
    for (i, s) in slides.iter().enumerate() {
        let n = i + 1;
        types.push((format!("/ppt/slides/slide{n}.xml"), "presentationml.slide"));
        links.push(("slide", format!("slides/slide{n}.xml")));
        ids += &format!("<p:sldId id=\"{}\" r:id=\"rId{}\"/>", 256 + i, links.len());
        parts.push(part(&format!("ppt/slides/slide{n}.xml"), slide_xml(s)));
        parts.push(rels(
            &format!("ppt/slides/_rels/slide{n}.xml.rels"),
            &[("slideLayout", "../slideLayouts/slideLayout1.xml".to_owned())],
        ));
    }
    let map = "bg1=\"lt1\" tx1=\"dk1\" bg2=\"lt2\" tx2=\"dk2\" accent1=\"accent1\" accent2=\"accent2\" accent3=\"accent3\" accent4=\"accent4\" accent5=\"accent5\" accent6=\"accent6\" hlink=\"hlink\" folHlink=\"folHlink\"";
    parts.extend([
        content_types(&types),
        rels("_rels/.rels", &[("officeDocument", "ppt/presentation.xml".to_owned())]),
        part("ppt/presentation.xml", format!("<p:presentation {P}><p:sldMasterIdLst><p:sldMasterId id=\"2147483648\" r:id=\"rId1\"/></p:sldMasterIdLst><p:sldIdLst>{ids}</p:sldIdLst><p:sldSz cx=\"12192000\" cy=\"6858000\"/><p:notesSz cx=\"6858000\" cy=\"9144000\"/></p:presentation>")),
        rels("ppt/_rels/presentation.xml.rels", &links),
        part("ppt/slideMasters/slideMaster1.xml", format!("<p:sldMaster {P}><p:cSld><p:bg><p:bgPr><a:solidFill><a:schemeClr val=\"bg1\"/></a:solidFill><a:effectLst/></p:bgPr></p:bg><p:spTree>{TREE}</p:spTree></p:cSld><p:clrMap {map}/><p:sldLayoutIdLst><p:sldLayoutId id=\"2147483649\" r:id=\"rId1\"/></p:sldLayoutIdLst></p:sldMaster>")),
        rels("ppt/slideMasters/_rels/slideMaster1.xml.rels", &[
            ("slideLayout", "../slideLayouts/slideLayout1.xml".to_owned()),
            ("theme", "../theme/theme1.xml".to_owned()),
        ]),
        part("ppt/slideLayouts/slideLayout1.xml", format!("<p:sldLayout {P} type=\"blank\"><p:cSld name=\"Vide\"><p:spTree>{TREE}</p:spTree></p:cSld><p:clrMapOvr><a:masterClrMapping/></p:clrMapOvr></p:sldLayout>")),
        rels("ppt/slideLayouts/_rels/slideLayout1.xml.rels", &[("slideMaster", "../slideMasters/slideMaster1.xml".to_owned())]),
        part("ppt/theme/theme1.xml", theme()),
    ]);
    parts
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::Read;

    /// Every tag closes in order, and no bare "<" or "&" is left in the text.
    fn well_formed(xml: &str) -> bool {
        let Some(tag) = optional_regex(
            r#"<(/?)([A-Za-z_][\w:.-]*)((?:\s+[\w:.-]+="[^"<]*")*)\s*(/?)>|<\?[^>]*\?>"#,
        ) else {
            return false;
        };
        let mut open: Vec<String> = Vec::new();
        for c in tag.captures_iter(xml) {
            let Some(name) = c.get(2) else { continue };
            if &c[1] == "/" {
                if open.pop().as_deref() != Some(name.as_str()) {
                    return false;
                }
            } else if &c[4] != "/" {
                open.push(name.as_str().to_owned());
            }
        }
        let text = tag.replace_all(xml, "");
        let bare = text
            .replace("&amp;", "")
            .replace("&lt;", "")
            .replace("&gt;", "")
            .replace("&quot;", "")
            .replace("&apos;", "");
        open.is_empty() && !bare.contains('<') && !bare.contains('&')
    }

    fn unzip(bytes: Vec<u8>) -> Vec<(String, String)> {
        let mut zip = zip::ZipArchive::new(Cursor::new(bytes)).unwrap();
        (0..zip.len())
            .map(|i| {
                let mut f = zip.by_index(i).unwrap();
                let mut body = String::new();
                f.read_to_string(&mut body).unwrap();
                (f.name().unwrap().into_owned(), body)
            })
            .collect()
    }

    fn body<'a>(parts: &'a [(String, String)], name: &str) -> &'a str {
        &parts.iter().find(|p| p.0 == name).unwrap().1
    }

    #[test]
    fn builds_valid_packages() {
        let source = "# Titre <A & B>\n\nUn **gras**, un *italique*\u{1}.\n\n- un\n  - deux\n\n1. a\n2. b\n\n| x | y |\n|---|---|\n| 1 | 2 |\n\n## Fin\n> cité\n```\nlet a = 1 < 2;\n```";
        for kind in ["docx", "xlsx", "pptx"] {
            let parts = unzip(build(kind, source).unwrap());
            assert!(parts.iter().any(|p| p.0 == "[Content_Types].xml"));
            for (name, xml) in &parts {
                assert!(well_formed(xml), "{kind}/{name}: {xml}");
            }
            // every relationship points to a part of the package
            for (name, xml) in parts.iter().filter(|p| p.0.ends_with(".rels")) {
                let base = name.replace("_rels/", "").replace(".rels", "");
                for c in optional_regex(r#"Target="([^"]+)""#)
                    .unwrap()
                    .captures_iter(xml)
                {
                    let mut path: Vec<&str> = base.split('/').collect();
                    path.pop();
                    for s in c[1].split('/') {
                        if s == ".." {
                            path.pop();
                        } else {
                            path.push(s);
                        }
                    }
                    let path = path.join("/");
                    assert!(parts.iter().any(|p| p.0 == path), "{kind}/{name} -> {path}");
                }
            }
        }
    }

    #[test]
    fn writes_headings_lists_and_tables() {
        let parts =
            unzip(build("docx", "# T\n**b**\n\n- x\n\n1. y\n\n| a |\n|---|\n| c |").unwrap());
        let d = body(&parts, "word/document.xml");
        assert!(d.contains("Heading1") && d.contains("<w:b/>") && d.contains("<w:tbl>"));
        assert!(d.contains("<w:numId w:val=\"1\"/>") && d.contains("<w:numId w:val=\"2\"/>"));
    }

    #[test]
    fn types_the_cells() {
        assert_eq!(cell_of("12,5"), Cell::Number(12.5, 0));
        assert_eq!(cell_of("1 234"), Cell::Number(1234.0, 0));
        assert_eq!(cell_of("20 %"), Cell::Number(0.2, 2));
        assert_eq!(cell_of("0612345678"), Cell::Text("0612345678".to_owned()));
        assert_eq!(cell_of("12 34"), Cell::Text("12 34".to_owned()));
        assert_eq!(
            cell_of("=SUM(B2:B3)"),
            Cell::Formula("SUM(B2:B3)".to_owned())
        );
        assert_eq!(
            cell_of("=WEBSERVICE(\"x\")"),
            Cell::Text("=WEBSERVICE(\"x\")".to_owned())
        );
        assert_eq!(
            cell_of("=cmd|' /C calc'!A0"),
            Cell::Text("=cmd|' /C calc'!A0".to_owned())
        );
        assert_eq!(cell_of("2026-01-01").shown(), "01/01/2026");
        assert_eq!(split_row("a;\"b;c\";d"), ["a", "b;c", "d"]);
        assert_eq!(column(0), "A");
        assert_eq!(column(27), "AB");
        let parts = unzip(build("xlsx", "## A/B\nn;t\n1;=A2*2\n## A/B\nx").unwrap());
        assert!(body(&parts, "xl/workbook.xml").contains("name=\"AB 2\""));
        assert!(body(&parts, "xl/worksheets/sheet1.xml").contains("<f>A2*2</f>"));
    }

    #[test]
    fn one_slide_per_title() {
        let parts = unzip(build("pptx", "# Deck\nsous-titre\n## Un\n- a\n## Deux\n- b").unwrap());
        assert!(parts.iter().any(|p| p.0 == "ppt/slides/slide3.xml"));
        assert!(!parts.iter().any(|p| p.0 == "ppt/slides/slide4.xml"));
        assert_eq!(
            preview("pptx", "## Un\n- **a**")["slides"][0]["lines"][0]["text"],
            "a"
        );
    }

    #[test]
    fn a_mockup_gets_its_own_policy_once() {
        let once = guard_html("<!DOCTYPE html><html><body>x</body></html>");
        assert!(once.starts_with("<!doctype html>\n<meta charset=\"utf-8\">\n<meta http-equiv"));
        assert_eq!(once.matches("<!").count(), 1);
        assert_eq!(guard_html(&once), once);
    }

    #[test]
    fn reads_inline_marks() {
        let r = runs("a **b** *c* 2 * 3 [n](https://x.test)");
        assert!(r.iter().any(|x| x.bold && x.text == "b"));
        assert!(r.iter().any(|x| x.italic && x.text == "c"));
        assert_eq!(
            plain("2 * 3 [n](https://x.test)"),
            "2 * 3 n (https://x.test)"
        );
    }
}
