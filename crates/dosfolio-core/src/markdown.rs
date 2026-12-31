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
    options.render.r#unsafe = true;

    let raw_html = markdown_to_html(markdown, &options);
    sanitize_html(&raw_html)
}

pub fn sanitize_html(raw_html: &str) -> String {
    let mut builder = Builder::default();
    builder.add_generic_attributes(["data-sourcepos", "id", "class"]);
    builder.add_tag_attributes("span", ["data-math-style"]);
    builder.add_tag_attributes("code", ["data-math-style"]);
    builder.clean(raw_html).to_string()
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
}
