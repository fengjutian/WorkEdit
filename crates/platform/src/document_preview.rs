//! Read-only document views drawn by the native editor renderer.

use std::path::Path;

use codeweaver_render::{FrameScene, Rect, TextFamily, TextStyle};
use pulldown_cmark::{Event, Options, Parser, Tag, TagEnd};
use serde_yaml::Value;

use crate::theme::Palette;

struct Row {
    text: String,
    indent: usize,
    size: f32,
    monospace: bool,
}

pub struct Preview {
    title: String,
    rows: Vec<Row>,
    first: usize,
}

const ROW_HEIGHT: f32 = 32.0;
const HEADER: f32 = 56.0;

impl Preview {
    pub fn open(path: &Path, source: impl FnOnce() -> String) -> Option<Self> {
        let extension = path.extension()?.to_str()?.to_ascii_lowercase();
        let mut rows = Vec::new();
        match extension.as_str() {
            "json" | "yaml" | "yml" => {
                let source = source();
                let result = if extension == "json" {
                    serde_json::from_str::<serde_json::Value>(&source)
                        .map_err(|error| error.to_string())
                        .and_then(|value| {
                            serde_yaml::to_value(value).map_err(|error| error.to_string())
                        })
                } else {
                    serde_yaml::from_str(&source).map_err(|error| error.to_string())
                };
                match result {
                    Ok(value) => tree(&value, "根", 0, &mut rows),
                    Err(error) => {
                        push_rows(&mut rows, &format!("解析失败：{error}"), 0, 15.0, false)
                    }
                }
            }
            "md" | "markdown" => markdown(&source(), &mut rows),
            _ => return None,
        }
        Some(Self {
            title: format!(
                "{}    ·    Esc 返回编辑",
                path.file_name()?.to_string_lossy()
            ),
            rows,
            first: 0,
        })
    }

    pub fn scroll(&mut self, lines: isize) {
        self.first = self
            .first
            .saturating_add_signed(lines)
            .min(self.rows.len().saturating_sub(1));
    }

    pub fn draw(&self, scene: &mut FrameScene, viewport: Rect, theme: &Palette) {
        scene.push_quad(viewport, theme.window.editor_background, viewport);
        let header = Rect::new(0.0, 0.0, viewport.size.width, HEADER);
        scene.push_quad(header, theme.window.panel_background, viewport);
        let style = TextStyle {
            clip: viewport,
            color: theme.window.text_strong,
            font_size: 16.0,
            line_height: ROW_HEIGHT,
            family: TextFamily::SansSerif,
        };
        scene.push_text(
            &self.title,
            Rect::new(
                24.0,
                12.0,
                (viewport.size.width - 48.0).max(1.0),
                ROW_HEIGHT,
            ),
            style.clone(),
        );
        let visible = ((viewport.size.height - HEADER) / ROW_HEIGHT)
            .floor()
            .max(1.0) as usize;
        for (index, row) in self.rows.iter().skip(self.first).take(visible).enumerate() {
            let x = 24.0 + 20.0 * row.indent.min(16) as f32;
            let y = HEADER + index as f32 * ROW_HEIGHT;
            scene.push_text(
                &row.text,
                Rect::new(x, y, (viewport.size.width - x - 24.0).max(1.0), ROW_HEIGHT),
                TextStyle {
                    font_size: row.size,
                    family: if row.monospace {
                        TextFamily::Monospace
                    } else {
                        TextFamily::SansSerif
                    },
                    ..style.clone()
                },
            );
        }
    }
}

fn push_rows(rows: &mut Vec<Row>, text: &str, indent: usize, size: f32, monospace: bool) {
    for line in text.split('\n') {
        rows.push(Row {
            text: line.to_owned(),
            indent,
            size,
            monospace,
        });
    }
}

fn yaml_text(value: &Value) -> String {
    match value {
        Value::String(text) => format!("{text:?}"),
        _ => serde_yaml::to_string(value)
            .unwrap_or_default()
            .trim()
            .to_owned(),
    }
}

fn tree(value: &Value, label: &str, indent: usize, rows: &mut Vec<Row>) {
    let summary = match value {
        Value::Mapping(items) => format!("{{ {} }}", items.len()),
        Value::Sequence(items) => format!("[ {} ]", items.len()),
        Value::Tagged(tagged) => {
            tree(
                &tagged.value,
                &format!("{label} {}", tagged.tag),
                indent,
                rows,
            );
            return;
        }
        value => yaml_text(value),
    };
    push_rows(rows, &format!("{label}  {summary}"), indent, 15.0, true);
    match value {
        Value::Mapping(items) => {
            for (key, child) in items {
                tree(child, &yaml_text(key), indent + 1, rows);
            }
        }
        Value::Sequence(items) => {
            for (index, child) in items.iter().enumerate() {
                tree(child, &format!("[{index}]"), indent + 1, rows);
            }
        }
        _ => {}
    }
}

fn markdown(source: &str, rows: &mut Vec<Row>) {
    let mut text = String::new();
    let mut size = 16.0;
    let mut monospace = false;
    let mut indent: usize = 0;
    for event in Parser::new_ext(
        source,
        Options::ENABLE_STRIKETHROUGH | Options::ENABLE_TASKLISTS,
    ) {
        match event {
            Event::Start(Tag::Heading { level, .. }) => size = 30.0 - 2.0 * level as u8 as f32,
            Event::Start(Tag::CodeBlock(_)) => monospace = true,
            Event::Start(Tag::List(_) | Tag::BlockQuote(_)) => indent += 1,
            Event::End(TagEnd::List(_) | TagEnd::BlockQuote(_)) => {
                indent = indent.saturating_sub(1)
            }
            Event::Start(Tag::Item) => text.push_str("• "),
            Event::Text(value) | Event::Code(value) => text.push_str(&value),
            Event::SoftBreak => text.push(' '),
            Event::HardBreak => text.push('\n'),
            Event::TaskListMarker(checked) => text.push_str(if checked { "☑ " } else { "☐ " }),
            Event::End(
                TagEnd::Paragraph | TagEnd::Heading(_) | TagEnd::CodeBlock | TagEnd::Item,
            ) => {
                if !text.is_empty() {
                    push_rows(rows, text.trim_end(), indent, size, monospace);
                    text.clear();
                }
                size = 16.0;
                monospace = false;
            }
            Event::Rule => push_rows(rows, "────────────", indent, size, false),
            _ => {}
        }
    }
    if !text.is_empty() {
        push_rows(rows, text.trim_end(), indent, size, monospace);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn native_preview_parses_nested_values_and_markdown_blocks() {
        let examples = [
            ("data.json", r#"{"items":[42]}"#, "[0]  42"),
            ("data.yml", "items:\n  - 42\n", "[0]  42"),
            ("README.md", "# Heading\n\nA **paragraph**.", "A paragraph."),
        ];
        for (path, source, expected) in examples {
            let preview = Preview::open(Path::new(path), || source.to_owned()).unwrap();
            assert!(preview.rows.iter().any(|row| row.text == expected));
        }
        let invalid = Preview::open(Path::new("data.json"), || "{".to_owned()).unwrap();
        assert!(invalid.rows[0].text.starts_with("解析失败"));
    }
}
