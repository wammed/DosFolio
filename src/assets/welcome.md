![DosFolio](dosfolio-icon.svg)

# Welcome to DosFolio

A focused two-pane editor for **live Markdown writing** and **coding alongside reference notes**.

## Quick Start

| Action | Shortcut |
| --- | --- |
| Quick Open | `Ctrl+P` / `Cmd+P` |
| Open File | `Ctrl+O` / `Cmd+O` |
| Save File | `Ctrl+S` / `Cmd+S` |
| Toggle Preview | `Ctrl+Shift+V` / `Cmd+Shift+V` |
| Open Settings | `Ctrl+,` / `Cmd+,` |

- [x] Move tabs across panes with `⇄`
- [x] Lock a reference tab or toggle Preview between **Follow** and **Pinned**
- [ ] Open a workspace folder from the sidebar to browse files

> [!TIP]
> Double-click (or `Alt+Click`) any block in the preview pane to jump to its source line.[^1]

## Code

```rust
fn main() {
    println!("Hello from DosFolio!");
}
```

## Math (KaTeX)

Inline formula: $e^{i\pi} + 1 = 0$

$$
\int_0^\infty e^{-x^2}\,dx = \frac{\sqrt{\pi}}{2}
$$

## Diagram (Mermaid)

```mermaid
flowchart LR
    Edit["Edit Markdown"] --> Diff["Block Diff"]
    Diff --> Preview["Live Preview"]
```

[^1]: Edit `~/.config/dosfolio/config.toml` to switch between 25 built-in themes or add your own in `themes.toml`.
