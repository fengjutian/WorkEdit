use std::ops::Range;

use tree_sitter::Node;

use crate::{Highlight, Language, Syntax};

pub(super) fn highlight_fences(
    node: Node<'_>,
    text: &str,
    visible: &Range<usize>,
    output: &mut Vec<Highlight>,
) {
    if node.end_byte() <= visible.start || node.start_byte() >= visible.end {
        return;
    }
    if node.kind() != "fenced_code_block" {
        let mut cursor = node.walk();
        for child in node.named_children(&mut cursor) {
            highlight_fences(child, text, visible, output);
        }
        return;
    }

    let mut cursor = node.walk();
    let mut children = node.named_children(&mut cursor);
    let Some(info) = children.find(|child| child.kind() == "info_string") else {
        return;
    };
    let Some(label) = text[info.byte_range()].split_whitespace().next() else {
        return;
    };
    let label = label.to_ascii_lowercase();
    let language = match label.as_str() {
        "rust" => Some(Language::Rust),
        "python" => Some(Language::Python),
        "javascript" => Some(Language::JavaScript),
        "typescript" => Some(Language::TypeScript),
        "c++" => Some(Language::Cpp),
        _ => Language::from_extension(&label),
    };
    let Some(language) = language.filter(|language| *language != Language::Markdown) else {
        return;
    };
    let Some(content) = children.find(|child| child.kind() == "code_fence_content") else {
        return;
    };
    let range = content.byte_range();
    let start = visible.start.max(range.start);
    let end = visible.end.min(range.end);
    if start >= end {
        return;
    }
    let code = &text[range.clone()];
    let mut syntax = Syntax::new();
    syntax.set_language(Some(language));
    syntax.parse_text(code, 0, code.lines().count());
    output.extend(
        syntax
            .highlights_of_text(code, start - range.start..end - range.start)
            .iter()
            .map(|highlight| Highlight {
                range: highlight.range.start + range.start..highlight.range.end + range.start,
                kind: highlight.kind,
            }),
    );
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::HighlightKind;

    #[test]
    fn highlights_known_fences_at_document_byte_offsets() {
        let text = "标题\n\n```rust\nfn main() {}\n```\n\n~~~unknown\nfn ignored() {}\n~~~\n";
        let mut syntax = Syntax::new();
        syntax.set_language(Some(Language::Markdown));
        assert!(syntax.parse_text(text, 0, text.lines().count()));
        let highlights = syntax.highlights_of_text(text, 0..text.len());
        let start = text.find("fn main").unwrap();
        assert!(highlights.iter().any(|highlight| {
            highlight.range == (start..start + 2) && highlight.kind == HighlightKind::Keyword
        }));
        let unknown = text.find("fn ignored").unwrap();
        assert!(
            highlights
                .iter()
                .all(|highlight| highlight.range.end <= unknown)
        );
    }
}
