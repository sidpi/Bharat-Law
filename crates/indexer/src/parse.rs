//! Parsers for the generated Markdown and commit messages (ARCHITECTURE §3, §4).

#[derive(Clone, Default)]
pub struct Frontmatter {
    pub act_id: String,
    pub title: String,
    pub short_title: String,
    pub aliases: Vec<String>,
    pub enacted: String,
    pub enforced: String,
    pub status: String,
    pub amending_act: String,
    pub gazette_ref: String,
    pub source_url: String,
    pub date: String,
    pub title_hi: String,
    pub short_title_hi: String,
    pub amending_act_hi: String,
    pub summary_hi: String,
    pub hi_source: String,
    pub revision_id: String,
}

impl Frontmatter {
    fn with_defaults() -> Self {
        Self {
            status: "in_force".to_string(),
            ..Self::default()
        }
    }
}

#[derive(Clone)]
pub struct Section {
    pub id: String,
    pub section_num: String,
    pub heading: String,
    pub body_md: String,
    pub order_index: i64,
    pub heading_hi: String,
    pub body_md_hi: String,
}

#[derive(Clone, Default)]
pub struct Trailers {
    pub date: String,
    pub enforced: String,
    pub amending_act: String,
    pub gazette_ref: String,
    pub bill_url: String,
    pub status: String,
}

fn unquote(s: &str) -> String {
    let s = s.trim();
    if s.len() >= 2 {
        let bytes = s.as_bytes();
        if (bytes[0] == b'"' || bytes[0] == b'\'') && bytes[bytes.len() - 1] == bytes[0] {
            return s[1..s.len() - 1].to_string();
        }
    }
    s.to_string()
}

pub fn parse_frontmatter(text: &str) -> Frontmatter {
    let mut fm = Frontmatter::with_defaults();
    let mut last_key = String::new();
    for line in text.lines() {
        let line = line.trim();
        if let Some(item) = line.strip_prefix("- ") {
            if last_key == "aliases" {
                let alias = unquote(item);
                if !alias.is_empty() {
                    fm.aliases.push(alias);
                }
            }
            continue;
        }
        let Some((key, value)) = line.split_once(':') else {
            continue;
        };
        let key = key.trim().to_lowercase();
        let value = unquote(value);
        match key.as_str() {
            "act_id" => fm.act_id = value,
            "title" => fm.title = value,
            "short_title" => fm.short_title = value,
            "enacted" => fm.enacted = value,
            "enforced" => fm.enforced = value,
            "status" => fm.status = value,
            "amending_act" => fm.amending_act = value,
            "gazette_ref" => fm.gazette_ref = value,
            "source_url" => fm.source_url = value,
            "date" => fm.date = value,
            "title_hi" => fm.title_hi = value,
            "short_title_hi" => fm.short_title_hi = value,
            "amending_act_hi" => fm.amending_act_hi = value,
            "summary_hi" => fm.summary_hi = value,
            "hi_source" => fm.hi_source = value,
            "revision_id" => fm.revision_id = value,
            "aliases" => {
                fm.aliases.clear();
                if !value.is_empty() {
                    fm.aliases.push(value);
                }
            }
            _ => {}
        }
        last_key = key;
    }
    fm
}

fn anchor_id(line: &str) -> Option<String> {
    let rest = line.trim().strip_prefix("<a id=\"")?;
    let id = rest.split('"').next()?;
    if id.starts_with("s-") {
        Some(id.to_string())
    } else {
        None
    }
}

/// Returns `(section_num, heading)` for a `### Section|Article N. Heading` line.
fn section_header(line: &str) -> Option<(String, String)> {
    let rest = line.strip_prefix("### ")?;
    let after_kind = rest
        .strip_prefix("Section ")
        .or_else(|| rest.strip_prefix("Article "))?;
    let dot = after_kind.find('.')?;
    let num = after_kind[..dot].trim();
    if num.is_empty() {
        return None;
    }
    Some((num.to_string(), after_kind[dot + 1..].trim().to_string()))
}

fn push_section(pending: Option<Section>, out: &mut Vec<Section>) {
    if let Some(mut section) = pending {
        section.body_md = section.body_md.trim_end().to_string();
        out.push(section);
    }
}

pub fn parse_markdown(text: &str) -> (Frontmatter, Vec<Section>) {
    let lines: Vec<&str> = text.lines().collect();
    let mut body_start = 0;
    let mut fm = Frontmatter::with_defaults();
    if lines.first().map(|l| l.trim()) == Some("---") {
        if let Some(offset) = lines[1..].iter().position(|l| l.trim() == "---") {
            fm = parse_frontmatter(&lines[1..=offset].join("\n"));
            body_start = offset + 2;
        }
    }

    let mut sections = Vec::new();
    let mut current: Option<Section> = None;
    let mut pending_anchor: Option<String> = None;
    for line in lines.iter().skip(body_start) {
        if let Some(id) = anchor_id(line) {
            pending_anchor = Some(id);
            continue;
        }
        if let Some((num, heading)) = section_header(line) {
            push_section(current.take(), &mut sections);
            let id = pending_anchor
                .take()
                .unwrap_or_else(|| format!("s-{}", num.to_lowercase()));
            current = Some(Section {
                id,
                section_num: num,
                heading,
                body_md: String::new(),
                order_index: sections.len() as i64,
                heading_hi: String::new(),
                body_md_hi: String::new(),
            });
            continue;
        }
        let trimmed = line.trim();
        if trimmed.starts_with("# ") || trimmed.starts_with("## ") || trimmed == "---" {
            continue; // title, chapter and frontmatter separators are not section bodies
        }
        if trimmed.is_empty() {
            if let Some(section) = current.as_mut() {
                if !section.body_md.is_empty() {
                    section.body_md.push('\n');
                }
            }
            continue;
        }
        pending_anchor = None;
        if let Some(section) = current.as_mut() {
            if !section.body_md.is_empty() {
                section.body_md.push('\n');
            }
            section.body_md.push_str(trimmed);
        }
    }
    push_section(current, &mut sections);

    if fm.title.is_empty() {
        fm.title = lines
            .iter()
            .find_map(|l| l.strip_prefix("# ").map(str::trim))
            .unwrap_or("")
            .to_string();
    }
    (fm, sections)
}

/// Splits a commit message into its human-readable part and known trailers.
pub fn parse_message(message: &str) -> (String, Trailers) {
    let mut trailers = Trailers::default();
    let mut body = Vec::new();
    for line in message.lines() {
        let Some((key, value)) = line.split_once(':') else {
            body.push(line);
            continue;
        };
        let value = unquote(value);
        match key.trim().to_lowercase().as_str() {
            "date" => trailers.date = value,
            "enforced" => trailers.enforced = value,
            "amending-act" => trailers.amending_act = value,
            "gazette-ref" => trailers.gazette_ref = value,
            "bill-url" => trailers.bill_url = value,
            "status" => trailers.status = value,
            _ => body.push(line),
        }
    }
    (body.join("\n").trim().to_string(), trailers)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_frontmatter_sections_and_footnotes() {
        let md = "---\nact_id: coi\ntitle: Constitution of India\naliases:\n  - COI\n  - Indian Constitution\nenacted: 1949-11-26\n---\n\n# Constitution of India\n\n## CHAPTER III\n\n<a id=\"s-19\"></a>\n### Article 19. Freedom of speech\n\n(1) All citizens shall have the right.\n\n> **[Footnote 1]** Inserted in 1951.\n\n### Section 20. Next\n\nBody.\n";
        let (fm, sections) = parse_markdown(md);
        assert_eq!(fm.act_id, "coi");
        assert_eq!(fm.aliases, vec!["COI", "Indian Constitution"]);
        assert_eq!(sections.len(), 2);
        assert_eq!(sections[0].id, "s-19");
        assert_eq!(sections[0].section_num, "19");
        assert_eq!(sections[0].heading, "Freedom of speech");
        assert!(sections[0].body_md.contains("> **[Footnote 1]**"));
        assert!(!sections[0].body_md.contains("CHAPTER III"));
        assert_eq!(sections[1].id, "s-20");
        assert_eq!(sections[1].order_index, 1);
    }

    #[test]
    fn parses_trailers_without_eating_message() {
        let msg = "Amend Article 19: add clause\n\nDate: 1951-06-18\nEnforced: 1951-06-18\nAmending-Act: \"\"\nGazette-Ref: GSR 1\nBill-Url: https://example.in\nStatus: repealed\n";
        let (message, t) = parse_message(msg);
        assert_eq!(message, "Amend Article 19: add clause");
        assert_eq!(t.date, "1951-06-18");
        assert_eq!(t.gazette_ref, "GSR 1");
        assert_eq!(t.status, "repealed");
    }
}
