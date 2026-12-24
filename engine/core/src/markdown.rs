//! What the checks need to know about a README. A line scan, not a full Markdown parser.

#[derive(Debug, Default)]
pub struct Readme {
    pub words: usize,
    pub h2: usize,
    pub quickstart_heading: bool,
    pub tagged_fences: usize,
    pub untagged_fences: usize,
    pub diagrams: usize,
    pub alerts: usize,
    pub badges: usize,
    /// Line of the first image or video that isn't a badge.
    pub first_visual: Option<usize>,
    pub theme_picture: bool,
    pub legacy_theme_hash: bool,
    pub table: bool,
    pub details: bool,
    /// The first plain sentence, for suggesting a description.
    pub intro: Option<String>,
}

const DIAGRAMS: &[&str] = &["mermaid", "geojson", "topojson", "stl"];
const QUICKSTART: &[&str] = &["install", "quick start", "quickstart", "getting started", "get started", "usage", "setup", "build"];

pub fn parse(text: &str) -> Readme {
    let mut r = Readme::default();
    let mut fence: Option<(char, usize)> = None;
    let mut intro: Option<String> = None;
    let mut intro_open = false;
    for (n, raw) in text.lines().enumerate() {
        let line = raw.trim();
        let marker = line.chars().next().filter(|c| matches!(c, '`' | '~'));
        let run = marker.map_or(0, |m| line.chars().take_while(|c| *c == m).count());
        if let Some((c, len)) = fence {
            if marker == Some(c) && run >= len && line.len() == run {
                fence = None;
            }
            continue;
        }
        if run >= 3 {
            fence = marker.map(|m| (m, run));
            let tag = line[run..].split_whitespace().next().unwrap_or("").to_ascii_lowercase();
            if DIAGRAMS.contains(&tag.as_str()) {
                r.diagrams += 1;
            } else if tag.is_empty() {
                r.untagged_fences += 1;
            } else {
                r.tagged_fences += 1;
            }
            continue;
        }
        let lower = line.to_ascii_lowercase();
        r.words += line.split_whitespace().count();
        if let Some(h) = lower.strip_prefix("## ") {
            r.h2 += 1;
            r.quickstart_heading |= QUICKSTART.iter().any(|q| h.contains(q));
        } else if lower.starts_with('#') {
            r.quickstart_heading |= QUICKSTART.iter().any(|q| lower.contains(q));
        }
        if lower.starts_with("> [!") {
            r.alerts += ["note", "tip", "important", "warning", "caution"]
                .iter()
                .any(|a| lower[4..].starts_with(&format!("{a}]"))) as usize;
        }
        for url in image_urls(line) {
            if is_badge(&url) {
                r.badges += 1;
            } else {
                r.first_visual.get_or_insert(n + 1);
            }
        }
        if lower.contains("<video")
            || lower.starts_with("https://github.com/user-attachments/assets/")
            || lower.starts_with("https://user-images.githubusercontent.com/")
        {
            r.first_visual.get_or_insert(n + 1);
        }
        r.theme_picture |= lower.contains("prefers-color-scheme");
        r.legacy_theme_hash |= lower.contains("#gh-dark-mode-only") || lower.contains("#gh-light-mode-only");
        r.details |= lower.contains("<details");
        r.table |= lower.contains("<table")
            || line.contains('|') && line.contains("---") && line.chars().all(|c| matches!(c, '|' | '-' | ':' | ' '));
        // The intro is the first paragraph of prose, which may be wrapped.
        if intro_open && !line.is_empty() {
            intro.iter_mut().for_each(|i| {
                i.push(' ');
                i.push_str(line);
            });
        } else if intro.is_none()
            && line.split_whitespace().count() >= 4
            && line.starts_with(|c: char| c.is_alphanumeric() || c == '*')
            && !line.starts_with("* ")
            && !line.starts_with("http")
        {
            intro = Some(line.into());
            intro_open = true;
        } else {
            intro_open = false;
        }
    }
    r.intro = intro.map(|i| {
        let i = plain(&i);
        i.find(". ").map_or(i.clone(), |end| i[..=end].to_string())
    });
    r
}

fn image_urls(line: &str) -> Vec<String> {
    let mut out = Vec::new();
    let mut rest = line;
    while let Some(i) = rest.find("![") {
        rest = &rest[i + 2..];
        let Some(j) = rest.find("](") else { break };
        rest = &rest[j + 2..];
        let end = rest.find([')', ' ']).unwrap_or(rest.len());
        out.push(rest[..end].to_ascii_lowercase());
        rest = &rest[end..];
    }
    let lower = line.to_ascii_lowercase();
    let mut rest = lower.as_str();
    while let Some(i) = rest.find("<img") {
        rest = &rest[i + 4..];
        let tag = &rest[..rest.find('>').unwrap_or(rest.len())];
        let url = tag.split_once("src=").map(|(_, s)| s.trim_start_matches(['"', '\'']));
        // An <img> split over lines still counts, as a picture without a known address.
        out.push(url.map_or("", |u| u.split(['"', '\'', ' ']).next().unwrap_or("")).to_string());
    }
    out
}

fn is_badge(url: &str) -> bool {
    ["shields.io", "badge", "badgen.net", "codecov.io", "coveralls.io", "scorecard.dev", "deepwiki.com"]
        .iter()
        .any(|b| url.contains(b))
}

/// Drops emphasis, code marks and link targets.
fn plain(line: &str) -> String {
    let mut out = String::new();
    let mut chars = line.chars().peekable();
    while let Some(c) = chars.next() {
        match c {
            '*' | '`' | '[' => {}
            ']' if chars.peek() == Some(&'(') => {
                for c in chars.by_ref() {
                    if c == ')' {
                        break;
                    }
                }
            }
            ']' => {}
            c => out.push(c),
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reads_a_readme() {
        let r = parse(
            "# Thing\n[![CI](https://github.com/a/b/actions/workflows/ci.yml/badge.svg)](x) ![s](shot.png)\n\n**Thing** does a [useful](http://x)\njob. More.\n\n## Install\n```sh\n# ## not a heading\nnpm i\n```\n```\nplain\n```\n```mermaid\ngraph\n```\n> [!TIP]\n> hi\n\n| a | b |\n|---|:-:|\n",
        );
        assert_eq!((r.h2, r.tagged_fences, r.untagged_fences, r.diagrams, r.alerts, r.badges), (1, 1, 1, 1, 1, 1));
        assert_eq!(r.first_visual, Some(2));
        assert!(r.quickstart_heading && r.table && !r.details);
        assert_eq!(r.intro.as_deref(), Some("Thing does a useful job."));
    }
}
