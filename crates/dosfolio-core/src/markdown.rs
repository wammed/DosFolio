//! Markdown to sanitized HTML conversion using comrak + ammonia.

use ammonia::Builder;
use comrak::{Options, markdown_to_html};

/// Renders Markdown to sanitized HTML with `data-sourcepos` attributes.
///
/// Raw HTML is enabled at the parser stage so that D27 allowlist sanitization
/// by `ammonia` explicitly governs which tags/attributes survive.
pub fn render_markdown(markdown: &str) -> String {
    let mut options = Options::default();
    options.extension.strikethrough = true;
    options.extension.table = true;
    options.extension.autolink = true;
    options.extension.tasklist = true;
    options.extension.footnotes = true;
    options.extension.alerts = true;
    options.extension.math_dollars = true;
    options.extension.math_code = true;
    options.render.sourcepos = true;
    options.render.tasklist_classes = true;
    options.render.r#unsafe = true;

    let raw_html = markdown_to_html(markdown, &options);
    sanitize_html(&raw_html)
}

pub fn sanitize_html(raw_html: &str) -> String {
    let mut builder = Builder::default();
    builder.add_generic_attributes(["data-sourcepos", "id", "class"]);
    builder.add_tag_attributes("span", ["data-math-style"]);
    builder.add_tag_attributes("code", ["data-math-style"]);
    // D27: Allow GitHub-style task list checkboxes only (`<input type="checkbox" disabled [checked]>`).
    builder.add_tags(["input"]);
    builder.add_tag_attributes("input", ["type", "disabled", "checked"]);
    builder.add_tag_attribute_values("input", "type", ["checkbox"]);
    builder.set_tag_attribute_value("input", "disabled", "");
    let cleaned = builder.clean(raw_html).to_string();
    strip_non_checkbox_inputs(&cleaned)
}

/// Removes any `<input ...>` tag emitted by ammonia that lacks `type="checkbox"`.
/// HTML `<input>` without `type` defaults to a text box, so non-checkbox inputs
/// (e.g. raw `<input type="text">` or `<input name="x">`) must be removed completely.
fn strip_non_checkbox_inputs(html: &str) -> String {
    let mut out = String::with_capacity(html.len());
    let mut rest = html;
    while let Some(pos) = rest.find("<input") {
        out.push_str(&rest[..pos]);
        let after = &rest[pos..];
        // Ensure it's the `<input` element itself (followed by whitespace, `>`, or `/`).
        let next_char = after.as_bytes().get(6).copied();
        let is_input_tag = matches!(next_char, Some(b' ' | b'\t' | b'\n' | b'\r' | b'>' | b'/'));
        if !is_input_tag {
            out.push_str("<input");
            rest = &after[6..];
            continue;
        }
        let Some(end) = after.find('>') else {
            // Unclosed tag: drop defensively.
            return out;
        };
        let tag = &after[..=end];
        if tag.contains("type=\"checkbox\"") {
            out.push_str(tag);
        }
        rest = &after[end + 1..];
    }
    out.push_str(rest);
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn emits_sourcepos_for_core_elements() {
        let md = "\
# Title

Paragraph text.

| A | B |
| - | - |
| 1 | 2 |

```rust
fn main() {}
```

> [!NOTE]
> Alert body.

Inline $x + 1$ and block:

$$
E = mc^2
$$

Here is a footnote[^1].

[^1]: Footnote body.
";
        let html = render_markdown(md);
        assert!(html.contains("data-sourcepos="), "missing data-sourcepos");
        assert!(html.contains("<h1 data-sourcepos="));
        assert!(html.contains("<table data-sourcepos="));
        assert!(html.contains("language-rust"));
        assert!(html.contains("markdown-alert-note"));
        assert!(html.contains("data-math-style=\"inline\""));
        assert!(html.contains("data-math-style=\"display\""));
        assert!(
            html.contains("footnotes") || html.contains("footnote-ref"),
            "missing footnote output: {html}"
        );
    }

    #[test]
    fn sanitizes_dangerous_html_and_preserves_safe_elements() {
        let md = "\
# Safe

<script>alert(1)</script>
<iframe src=\"https://example.com\"></iframe>
<form action=\"https://evil.example\"><input name=\"x\"><button>Go</button></form>
<p onclick=\"alert(2)\">Click me</p>
<a href=\"javascript:alert(3)\">evil</a>
[evil_md](javascript:alert(4))
<div class=\"ok\"><strong>Bold</strong></div>
";
        let html = render_markdown(md);
        assert!(!html.contains("<script"), "script tag survived: {html}");
        assert!(!html.contains("<iframe"), "iframe tag survived: {html}");
        assert!(!html.contains("<form"), "form tag survived: {html}");
        assert!(!html.contains("<input"), "input tag survived: {html}");
        assert!(!html.contains("<button"), "button tag survived: {html}");
        assert!(!html.contains("onclick="), "onclick survived: {html}");
        assert!(
            !html.to_lowercase().contains("href=\"javascript:"),
            "javascript: href survived: {html}"
        );
        assert!(html.contains("<strong>Bold</strong>"));
    }

    #[test]
    fn preserves_relative_links_and_images() {
        let md = "[doc](./other.md) and ![pic](./img/a.png) and [ext](https://example.com)";
        let html = render_markdown(md);
        assert!(
            html.contains("href=\"./other.md\""),
            "missing relative href: {html}"
        );
        assert!(
            html.contains("src=\"./img/a.png\""),
            "missing relative img src: {html}"
        );
        assert!(
            html.contains("href=\"https://example.com\""),
            "missing https href: {html}"
        );
    }

    #[test]
    fn preserves_task_list_checkboxes_and_blocks_other_inputs() {
        let md = "\
- [x] Done item
- [ ] Open item

<input type=\"text\" value=\"x\">
<input type=\"checkbox\" onclick=\"alert(1)\">
";
        let html = render_markdown(md);
        assert!(
            html.contains("class=\"task-list-item\""),
            "task-list-item class missing: {html}"
        );
        assert!(
            html.contains("<input") && html.contains("type=\"checkbox\""),
            "checkbox missing: {html}"
        );
        assert!(
            html.contains("checked="),
            "checked attribute missing: {html}"
        );
        assert!(
            html.contains("disabled="),
            "disabled attribute missing: {html}"
        );
        assert!(
            !html.contains("type=\"text\"") && !html.contains("value=\"x\""),
            "text input survived: {html}"
        );
        // Only the 2 task list checkboxes + the sanitized checkbox should remain (no 4th text input).
        assert_eq!(
            html.matches("<input").count(),
            3,
            "unexpected input count (text input may have survived): {html}"
        );
        assert!(
            !html.contains("onclick="),
            "onclick survived on checkbox: {html}"
        );
    }
}
