//! Sandboxed HTML preview document builder for DosFolio (D44, Option B).
//!
//! Preserves author `<style>` blocks and inline `style` attributes for layout
//! inspection while stripping active content, external resource references,
//! forms, and link navigation. Kept completely separate from
//! `markdown::sanitize_html`.

use ammonia::Builder;

const CSP_META: &str = r#"<meta http-equiv="Content-Security-Policy" content="default-src 'none'; style-src 'unsafe-inline'; img-src 'none'; media-src 'none'; font-src 'none'; script-src 'none'">"#;

const INJECTED_STYLE: &str = r#"<style>
.df-html-media-ph {
  display: inline-flex;
  align-items: center;
  justify-content: center;
  box-sizing: border-box;
  min-width: 64px;
  min-height: 28px;
  padding: 4px 8px;
  border: 1px dashed #8a94a6;
  background: rgba(138, 148, 166, 0.14);
  color: #4a5568;
  font-family: system-ui, -apple-system, sans-serif;
  font-size: 12px;
  text-align: center;
  vertical-align: middle;
  overflow: hidden;
}
a:not([href]) {
  color: #2563eb;
  text-decoration: underline;
  cursor: default;
}
</style>"#;

/// Builds a self-contained `srcdoc` HTML document for layout preview.
///
/// Pipeline (D44 §2):
/// 1. Extract `<style>` blocks from the whole document (head and body).
/// 2. Strip `<head>...</head>` and extract `<body>...</body>` inner content.
/// 3. Replace `<img>`, `<video>`, and `<audio>` elements with placeholders.
/// 4. Sanitize the body fragment using a dedicated ammonia profile.
/// 5. Strip `href` attributes from `<a>` tags while preserving other attrs.
/// 6. Assemble `srcdoc` with CSP meta, author styles, injected styles, and body.
pub fn render_html_document(source: &str) -> String {
    let (styles, without_styles) = extract_style_blocks(source);
    let without_head = strip_head_blocks(&without_styles);
    let body = extract_body(&without_head);
    let media_replaced = replace_media_elements(body);
    let sanitized = sanitize_html_fragment(&media_replaced);
    let inert_links = strip_anchor_hrefs(&sanitized);

    let style_len: usize = styles
        .iter()
        .map(|s| s.len() + "<style></style>".len())
        .sum();
    let mut out = String::with_capacity(
        64 + CSP_META.len() + style_len + INJECTED_STYLE.len() + inert_links.len(),
    );
    out.push_str("<!doctype html><meta charset=\"utf-8\">");
    out.push_str(CSP_META);
    for css in &styles {
        out.push_str("<style>");
        out.push_str(css);
        out.push_str("</style>");
    }
    out.push_str(INJECTED_STYLE);
    out.push_str(&inert_links);
    out
}

fn is_tag_name_boundary(b: Option<u8>) -> bool {
    matches!(b, Some(b' ' | b'\t' | b'\n' | b'\r' | b'>' | b'/'))
}

fn is_close_tag_boundary(b: Option<u8>) -> bool {
    matches!(b, Some(b' ' | b'\t' | b'\n' | b'\r' | b'>'))
}

/// Finds the byte index of the next opening tag `<tag` (case-insensitive)
/// followed by a valid HTML tag-name boundary.
fn find_open_tag_start(html: &str, tag: &str) -> Option<usize> {
    let bytes = html.as_bytes();
    let tag_bytes = tag.as_bytes();
    let mut i = 0;
    while i + 1 + tag_bytes.len() <= bytes.len() {
        if bytes[i] == b'<'
            && bytes[i + 1..i + 1 + tag_bytes.len()].eq_ignore_ascii_case(tag_bytes)
            && is_tag_name_boundary(bytes.get(i + 1 + tag_bytes.len()).copied())
        {
            return Some(i);
        }
        i += 1;
    }
    None
}

/// Finds the byte index of the closing `>` for a tag starting at `tag_start`,
/// ignoring `>` characters inside quoted attribute values.
fn find_tag_end(html: &str, tag_start: usize) -> Option<usize> {
    let bytes = html.as_bytes();
    let mut i = tag_start + 1;
    let mut quote: Option<u8> = None;
    while i < bytes.len() {
        let b = bytes[i];
        match quote {
            Some(q) => {
                if b == q {
                    quote = None;
                }
            }
            None => match b {
                b'"' | b'\'' => quote = Some(b),
                b'>' => return Some(i),
                _ => {}
            },
        }
        i += 1;
    }
    None
}

/// Finds the `(start, end_inclusive)` byte offsets of the next closing tag
/// `</tag ...>` (case-insensitive).
fn find_close_tag(html: &str, tag: &str) -> Option<(usize, usize)> {
    let bytes = html.as_bytes();
    let tag_bytes = tag.as_bytes();
    let mut i = 0;
    while i + 2 + tag_bytes.len() <= bytes.len() {
        if bytes[i] == b'<'
            && bytes[i + 1] == b'/'
            && bytes[i + 2..i + 2 + tag_bytes.len()].eq_ignore_ascii_case(tag_bytes)
            && is_close_tag_boundary(bytes.get(i + 2 + tag_bytes.len()).copied())
        {
            let mut j = i + 2 + tag_bytes.len();
            while j < bytes.len() {
                if bytes[j] == b'>' {
                    return Some((i, j));
                }
                j += 1;
            }
            return None;
        }
        i += 1;
    }
    None
}

/// Extracts `<style ...>...</style>` CSS contents verbatim in document order
/// and returns the remaining markup with those `<style>` blocks removed so
/// author styles cannot duplicate or override the injected preview styles.
fn extract_style_blocks(source: &str) -> (Vec<String>, String) {
    let mut styles = Vec::new();
    let mut remaining = String::with_capacity(source.len());
    let mut rest = source;

    while let Some(start) = find_open_tag_start(rest, "style") {
        remaining.push_str(&rest[..start]);
        let Some(tag_end) = find_tag_end(rest, start) else {
            return (styles, remaining);
        };
        let open_tag = &rest[start..=tag_end];
        if open_tag.trim_end().ends_with("/>") {
            rest = &rest[tag_end + 1..];
            continue;
        }
        let inner_start = tag_end + 1;
        let inner = &rest[inner_start..];
        let Some((close_start, close_end)) = find_close_tag(inner, "style") else {
            // Unclosed <style>: drop remainder defensively.
            return (styles, remaining);
        };
        styles.push(inner[..close_start].to_string());
        rest = &inner[close_end + 1..];
    }

    remaining.push_str(rest);
    (styles, remaining)
}

/// Removes `<head ...>...</head>` sections so metadata like `<title>` does not
/// leak into the rendered body.
fn strip_head_blocks(source: &str) -> String {
    let mut out = String::with_capacity(source.len());
    let mut rest = source;

    while let Some(start) = find_open_tag_start(rest, "head") {
        let Some(tag_end) = find_tag_end(rest, start) else {
            out.push_str(&rest[..start]);
            return out;
        };
        let inner = &rest[tag_end + 1..];
        let Some((_, close_end)) = find_close_tag(inner, "head") else {
            // No closing </head>: leave intact so extract_body can still match <body>.
            out.push_str(rest);
            return out;
        };
        out.push_str(&rest[..start]);
        rest = &inner[close_end + 1..];
    }

    out.push_str(rest);
    out
}

/// Extracts the inner HTML of `<body>...</body>` when present, otherwise
/// returns the entire remaining source.
fn extract_body(source: &str) -> &str {
    let Some(start) = find_open_tag_start(source, "body") else {
        return source;
    };
    let Some(tag_end) = find_tag_end(source, start) else {
        return source;
    };
    let inner = &source[tag_end + 1..];
    if let Some((close_start, _)) = find_close_tag(inner, "body") {
        &inner[..close_start]
    } else {
        inner
    }
}

/// Iterates over attributes inside an opening HTML tag slice (`<tag ...>`).
/// Yields `(attr_name, attr_value_opt, raw_attr_slice)`.
fn parse_tag_attributes(tag: &str, tag_name_len: usize) -> Vec<(&str, Option<&str>, &str)> {
    let bytes = tag.as_bytes();
    let mut i = 1 + tag_name_len;
    let end = if bytes.last() == Some(&b'>') {
        bytes.len() - 1
    } else {
        bytes.len()
    };
    let mut attrs = Vec::new();

    while i < end {
        while i < end && bytes[i].is_ascii_whitespace() {
            i += 1;
        }
        if i >= end {
            break;
        }
        if bytes[i] == b'/' {
            i += 1;
            continue;
        }

        let attr_start = i;
        let name_start = i;
        while i < end
            && !bytes[i].is_ascii_whitespace()
            && bytes[i] != b'='
            && bytes[i] != b'>'
            && bytes[i] != b'/'
        {
            i += 1;
        }
        let name_end = i;
        if name_end == name_start {
            i += 1;
            continue;
        }
        let name = &tag[name_start..name_end];

        let mut ws = i;
        while ws < end && bytes[ws].is_ascii_whitespace() {
            ws += 1;
        }

        if ws < end && bytes[ws] == b'=' {
            let mut val_start = ws + 1;
            while val_start < end && bytes[val_start].is_ascii_whitespace() {
                val_start += 1;
            }
            if val_start >= end {
                attrs.push((name, Some(""), &tag[attr_start..val_start]));
                i = val_start;
            } else if bytes[val_start] == b'"' || bytes[val_start] == b'\'' {
                let q = bytes[val_start];
                let content_start = val_start + 1;
                let mut content_end = content_start;
                while content_end < end && bytes[content_end] != q {
                    content_end += 1;
                }
                let attr_end = if content_end < end {
                    content_end + 1
                } else {
                    content_end
                };
                attrs.push((
                    name,
                    Some(&tag[content_start..content_end]),
                    &tag[attr_start..attr_end],
                ));
                i = attr_end;
            } else {
                let mut val_end = val_start;
                while val_end < end
                    && !bytes[val_end].is_ascii_whitespace()
                    && bytes[val_end] != b'>'
                {
                    val_end += 1;
                }
                attrs.push((
                    name,
                    Some(&tag[val_start..val_end]),
                    &tag[attr_start..val_end],
                ));
                i = val_end;
            }
        } else {
            attrs.push((name, None, &tag[attr_start..name_end]));
            i = name_end;
        }
    }

    attrs
}

fn find_attr_value<'a>(
    attrs: &[(&'a str, Option<&'a str>, &'a str)],
    target: &str,
) -> Option<&'a str> {
    for (name, val, _) in attrs {
        if name.eq_ignore_ascii_case(target) {
            return Some(val.unwrap_or(""));
        }
    }
    None
}

/// Accepts non-negative numeric values with an optional `px` suffix only.
fn parse_px_dimension(raw: &str) -> Option<String> {
    let trimmed = raw.trim();
    let num = if trimmed.len() >= 2
        && trimmed.as_bytes()[trimmed.len() - 2..].eq_ignore_ascii_case(b"px")
    {
        &trimmed[..trimmed.len() - 2]
    } else {
        trimmed
    };
    if num.is_empty() || num.len() > 10 {
        return None;
    }
    let mut has_dot = false;
    let mut has_digit = false;
    for b in num.bytes() {
        if b.is_ascii_digit() {
            has_digit = true;
        } else if b == b'.' && !has_dot {
            has_dot = true;
        } else {
            return None;
        }
    }
    if !has_digit {
        return None;
    }
    Some(format!("{num}px"))
}

fn escape_html_text(input: &str) -> String {
    let mut out = String::with_capacity(input.len());
    for ch in input.chars() {
        match ch {
            '&' => out.push_str("&amp;"),
            '<' => out.push_str("&lt;"),
            '>' => out.push_str("&gt;"),
            _ => out.push(ch),
        }
    }
    out
}

fn build_media_placeholder(kind: &str, open_tag: &str) -> String {
    let attrs = parse_tag_attributes(open_tag, kind.len());
    let mut style_parts = Vec::new();
    if let Some(w) = find_attr_value(&attrs, "width").and_then(parse_px_dimension) {
        style_parts.push(format!("width:{w}"));
    }
    if let Some(h) = find_attr_value(&attrs, "height").and_then(parse_px_dimension) {
        style_parts.push(format!("height:{h}"));
    }

    let label = match kind {
        "img" => match find_attr_value(&attrs, "alt").map(str::trim) {
            Some(alt) if !alt.is_empty() => format!("Image: {}", escape_html_text(alt)),
            _ => "Image".to_string(),
        },
        "video" => "Video".to_string(),
        "audio" => "Audio".to_string(),
        _ => kind.to_string(),
    };

    if style_parts.is_empty() {
        format!(r#"<span class="df-html-media-ph" data-kind="{kind}">{label}</span>"#)
    } else {
        format!(
            r#"<span class="df-html-media-ph" data-kind="{kind}" style="{}">{label}</span>"#,
            style_parts.join(";")
        )
    }
}

/// Replaces `<img>`, `<video>...</video>`, and `<audio>...</audio>` with
/// inert placeholder `<span>` elements before ammonia sanitization.
fn replace_media_elements(html: &str) -> String {
    let mut out = String::with_capacity(html.len());
    let mut rest = html;

    loop {
        let candidates = [
            find_open_tag_start(rest, "img").map(|pos| (pos, "img")),
            find_open_tag_start(rest, "video").map(|pos| (pos, "video")),
            find_open_tag_start(rest, "audio").map(|pos| (pos, "audio")),
        ];
        let Some((start, kind)) = candidates.into_iter().flatten().min_by_key(|(pos, _)| *pos)
        else {
            out.push_str(rest);
            break;
        };

        out.push_str(&rest[..start]);
        let Some(tag_end) = find_tag_end(rest, start) else {
            // Unclosed opening tag: drop defensively.
            return out;
        };
        let open_tag = &rest[start..=tag_end];
        out.push_str(&build_media_placeholder(kind, open_tag));

        let after_open = &rest[tag_end + 1..];
        if kind == "img" {
            rest = after_open;
        } else if let Some((_, close_end)) = find_close_tag(after_open, kind) {
            rest = &after_open[close_end + 1..];
        } else {
            // Unclosed <video>/<audio>: drop remainder defensively.
            return out;
        }
    }

    out
}

/// Dedicated ammonia profile for HTML layout preview (separate from Markdown).
///
/// Does not call `filter_style_properties` because ammonia 4.2.9 panics when
/// `style` tags and `filter_style_properties` are enabled together. Safety is
/// enforced via iframe sandboxing and CSP.
fn sanitize_html_fragment(fragment: &str) -> String {
    let mut builder = Builder::default();
    builder.add_tags([
        "style",
        "section",
        "article",
        "aside",
        "header",
        "footer",
        "nav",
        "main",
        "figure",
        "figcaption",
        "hgroup",
        "address",
    ]);
    builder.rm_clean_content_tags(["style"]);
    builder.add_generic_attributes(["style", "class", "id"]);
    builder.add_tag_attributes("span", ["data-kind"]);
    builder.clean(fragment).to_string()
}

/// Strips `href` attributes from all `<a>` tags after sanitization while
/// retaining other attributes (`class`, `id`, `style`, `title`, etc.).
fn strip_anchor_hrefs(html: &str) -> String {
    let mut out = String::with_capacity(html.len());
    let mut rest = html;

    while let Some(start) = find_open_tag_start(rest, "a") {
        out.push_str(&rest[..start]);
        let Some(tag_end) = find_tag_end(rest, start) else {
            out.push_str(&rest[start..]);
            return out;
        };
        let open_tag = &rest[start..=tag_end];
        let attrs = parse_tag_attributes(open_tag, 1);
        out.push_str("<a");
        for (name, _, raw) in attrs {
            if name.eq_ignore_ascii_case("href") {
                continue;
            }
            out.push(' ');
            out.push_str(raw);
        }
        out.push('>');
        rest = &rest[tag_end + 1..];
    }

    out.push_str(rest);
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn preserves_style_blocks_inline_style_and_classes() {
        let src = r#"
<!doctype html>
<html>
<head>
  <style>.card { display: flex; color: #334455; }</style>
</head>
<body>
  <div class="card" style="gap: 12px;">Hello</div>
</body>
</html>
"#;
        let out = render_html_document(src);
        assert!(
            out.contains(".card { display: flex; color: #334455; }"),
            "{out}"
        );
        assert!(out.contains(r#"class="card""#), "{out}");
        assert!(out.contains(r#"style="gap: 12px;""#), "{out}");
        // Ensure author style appears before injected style.
        let author_pos = out.find(".card { display: flex;").unwrap();
        let injected_pos = out.find(".df-html-media-ph").unwrap();
        assert!(
            author_pos < injected_pos,
            "author style must precede injected style"
        );
        // Ensure <style> is not duplicated in body.
        assert_eq!(out.matches(".card { display: flex;").count(), 1, "{out}");
    }

    #[test]
    fn strips_script_and_external_script_contents() {
        let src = r#"
<script>alert(1);</script>
<script src="https://evil.example/a.js">fallback()</script>
<p>Safe</p>
"#;
        let out = render_html_document(src);
        assert!(!out.contains("<script"), "{out}");
        assert!(!out.contains("alert(1)"), "{out}");
        assert!(!out.contains("evil.example"), "{out}");
        assert!(!out.contains("fallback()"), "{out}");
        assert!(out.contains("<p>Safe</p>"), "{out}");
    }

    #[test]
    fn strips_external_stylesheet_link() {
        let src = r#"
<head>
  <link rel="stylesheet" href="https://example.com/site.css">
</head>
<body>
  <link rel="stylesheet" href="./local.css">
  <p>Content</p>
</body>
"#;
        let out = render_html_document(src);
        assert!(!out.contains("<link"), "{out}");
        assert!(!out.contains("site.css"), "{out}");
        assert!(!out.contains("local.css"), "{out}");
        assert!(out.contains("<p>Content</p>"), "{out}");
    }

    #[test]
    fn replaces_img_with_placeholder_and_escapes_alt() {
        let src = r#"
<img src="https://example.com/a.png" alt="Logo & <Brand>" width="320" height="180px">
<img src="b.png" width="50%" height="invalid">
"#;
        let out = render_html_document(src);
        assert!(!out.contains("<img"), "{out}");
        assert!(!out.contains("a.png"), "{out}");
        assert!(
            out.contains(
                r#"<span class="df-html-media-ph" data-kind="img" style="width:320px;height:180px">Image: Logo &amp; &lt;Brand&gt;</span>"#
            ),
            "{out}"
        );
        assert!(
            out.contains(r#"<span class="df-html-media-ph" data-kind="img">Image</span>"#),
            "{out}"
        );
    }

    #[test]
    fn replaces_video_and_audio_elements_with_placeholders() {
        let src = r#"
<video src="movie.mp4" poster="thumb.jpg" width="640" height="360">
  <source src="movie.webm" type="video/webm">
  Fallback text
</video>
<audio controls src="song.mp3">Audio fallback</audio>
<p>After</p>
"#;
        let out = render_html_document(src);
        assert!(!out.contains("<video"), "{out}");
        assert!(!out.contains("<audio"), "{out}");
        assert!(!out.contains("<source"), "{out}");
        assert!(!out.contains("thumb.jpg"), "{out}");
        assert!(!out.contains("Fallback text"), "{out}");
        assert!(!out.contains("Audio fallback"), "{out}");
        assert!(
            out.contains(
                r#"<span class="df-html-media-ph" data-kind="video" style="width:640px;height:360px">Video</span>"#
            ),
            "{out}"
        );
        assert!(
            out.contains(r#"<span class="df-html-media-ph" data-kind="audio">Audio</span>"#),
            "{out}"
        );
        assert!(out.contains("<p>After</p>"), "{out}");
    }

    #[test]
    fn strips_unclosed_video_defensively() {
        let src = r#"<p>Before</p><video src="x.mp4"><p>Leaked</p>"#;
        let out = render_html_document(src);
        assert!(out.contains("<p>Before</p>"), "{out}");
        assert!(out.contains(r#"data-kind="video""#), "{out}");
        assert!(!out.contains("Leaked"), "{out}");
    }

    #[test]
    fn removes_href_from_links_and_keeps_text_and_class() {
        let src = r#"
<a class="nav-link" id="l1" style="font-weight:bold" title="Example" href="https://example.com">Visit</a>
<a href='http://single.example' class="s">Single</a>
<a href=https://unquoted.example class="u">Unquoted</a>
"#;
        let out = render_html_document(src);
        assert!(!out.contains("href="), "{out}");
        assert!(!out.contains("example.com"), "{out}");
        assert!(out.contains(r#"class="nav-link""#), "{out}");
        assert!(out.contains(r#"id="l1""#), "{out}");
        assert!(out.contains(r#"style="font-weight:bold""#), "{out}");
        assert!(out.contains(r#"title="Example""#), "{out}");
        assert!(out.contains(">Visit</a>"), "{out}");
        assert!(out.contains(">Single</a>"), "{out}");
        assert!(out.contains(">Unquoted</a>"), "{out}");
    }

    #[test]
    fn drops_head_title_and_extracts_body_inner_only() {
        let src = r#"
<!doctype html>
<html>
  <head>
    <title>Hidden Page Title</title>
    <STYLE>main { padding: 8px; }</STYLE>
  </head>
  <BODY class="ignored-body">
    <p>Visible Body</p>
  </BODY>
</html>
"#;
        let out = render_html_document(src);
        assert!(!out.contains("Hidden Page Title"), "{out}");
        assert!(!out.contains("<title"), "{out}");
        assert!(!out.contains("ignored-body"), "{out}");
        assert!(out.contains("main { padding: 8px; }"), "{out}");
        assert!(out.contains("<p>Visible Body</p>"), "{out}");
    }

    #[test]
    fn preserves_structural_semantic_tags() {
        let src = r#"
<header>H</header>
<nav>N</nav>
<main><article><section><hgroup><h1>T</h1></hgroup><figure><figcaption>C</figcaption></figure></section></article><aside>A</aside></main>
<footer><address>Addr</address></footer>
"#;
        let out = render_html_document(src);
        for tag in [
            "<header>",
            "<nav>",
            "<main>",
            "<article>",
            "<section>",
            "<hgroup>",
            "<figure>",
            "<figcaption>",
            "<aside>",
            "<footer>",
            "<address>",
        ] {
            assert!(out.contains(tag), "missing {tag} in {out}");
        }
    }

    #[test]
    fn strips_form_input_and_event_handlers() {
        let src = r#"
<form action="https://evil.example">
  <input type="text" name="pw">
  <input type="checkbox" checked>
  <button onclick="alert(1)">Submit</button>
</form>
<div onclick="alert(2)" onmouseover="alert(3)">Text</div>
"#;
        let out = render_html_document(src);
        assert!(!out.contains("<form"), "{out}");
        assert!(!out.contains("<input"), "{out}");
        assert!(!out.contains("<button"), "{out}");
        assert!(!out.contains("onclick="), "{out}");
        assert!(!out.contains("onmouseover="), "{out}");
        assert!(out.contains("<div>Text</div>"), "{out}");
    }

    #[test]
    fn starts_with_doctype_and_csp_meta() {
        let out = render_html_document("<p>Hi</p>");
        assert!(
            out.starts_with(
                r#"<!doctype html><meta charset="utf-8"><meta http-equiv="Content-Security-Policy""#
            ),
            "{out}"
        );
        assert!(out.contains("default-src 'none'"), "{out}");
        assert!(out.contains("style-src 'unsafe-inline'"), "{out}");
        assert!(out.contains("img-src 'none'"), "{out}");
        assert!(out.contains("media-src 'none'"), "{out}");
        assert!(out.contains("font-src 'none'"), "{out}");
        assert!(out.contains("script-src 'none'"), "{out}");
    }
}
