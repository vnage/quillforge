//! Упрощенный Markdown. Весь HTML из документа экранируется.

fn escape(s: &str) -> String {
    s.replace('&', "&amp;")
        .replace('<', "&lt;")
        .replace('>', "&gt;")
        .replace('"', "&quot;")
}

fn pair(text: &str, mark: &str, tag: &str) -> String {
    let parts: Vec<&str> = text.split(mark).collect();
    let mut out = String::from(parts[0]);
    let mut i = 1;
    while i < parts.len() {
        if i + 1 < parts.len() {
            out += &format!("<{tag}>{}</{tag}>{}", parts[i], parts[i + 1]);
        } else {
            out += mark;
            out += parts[i];
        }
        i += 2;
    }
    out
}

fn inline(line: &str) -> String {
    let escaped = escape(line);
    let chunks: Vec<&str> = escaped.split('`').collect();
    let mut out = String::new();
    for (i, chunk) in chunks.iter().enumerate() {
        if i % 2 == 1 && i + 1 < chunks.len() {
            out += &format!("<code>{chunk}</code>");
        } else {
            if i % 2 == 1 {
                out.push('`');
            }
            out += &pair(&pair(&pair(chunk, "**", "strong"), "~~", "s"), "*", "em");
        }
    }
    out
}

pub fn render(src: &str) -> String {
    let mut out = String::new();
    let mut open: Option<&str> = None;
    let mut fence = false;
    let close = |out: &mut String, open: &mut Option<&str>| {
        if let Some(tag) = open.take() {
            *out += &format!("</{tag}>");
        }
    };
    for line in src.lines() {
        if line.trim_start().starts_with("```") {
            close(&mut out, &mut open);
            out += if fence {
                "</code></pre>"
            } else {
                "<pre><code>"
            };
            fence = !fence;
            continue;
        }
        if fence {
            out += &escape(line);
            out.push('\n');
            continue;
        }
        let t = line.trim();
        let level = t.chars().take_while(|&c| c == '#').count();
        let numbered = t
            .split_once(". ")
            .filter(|(n, _)| !n.is_empty() && n.chars().all(|c| c.is_ascii_digit()));
        let (block, body) = if t.is_empty() {
            close(&mut out, &mut open);
            continue;
        } else if (1..=6).contains(&level) && t[level..].starts_with(' ') {
            close(&mut out, &mut open);
            out += &format!("<h{level}>{}</h{level}>", inline(t[level..].trim()));
            continue;
        } else if let Some(rest) = t.strip_prefix("- ") {
            ("ul", rest)
        } else if let Some((_, rest)) = numbered {
            ("ol", rest)
        } else if let Some(rest) = t.strip_prefix("> ") {
            ("blockquote", rest)
        } else {
            ("p", t)
        };
        if open != Some(block) {
            close(&mut out, &mut open);
            out += &format!("<{block}>");
            open = Some(block);
        } else if block == "p" || block == "blockquote" {
            out.push(' ');
        }
        if block == "ul" || block == "ol" {
            out += &format!("<li>{}</li>", inline(body));
        } else {
            out += &inline(body);
        }
    }
    close(&mut out, &mut open);
    if fence {
        out += "</code></pre>";
    }
    out
}

#[cfg(test)]
mod tests {
    use super::render;

    #[test]
    fn renders_and_escapes() {
        assert_eq!(
            render("# A\n- **b**"),
            "<h1>A</h1><ul><li><strong>b</strong></li></ul>"
        );
        assert!(!render("<img src=x onerror=1>").contains("<img"));
        assert_eq!(render("2 * 3"), "<p>2 * 3</p>");
    }
}
