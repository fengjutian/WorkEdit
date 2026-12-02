//! The application menu drawn across the top of the editor.

use codeweaver_render::{Color, FrameScene, Point, Rect, TextFamily, TextStyle};

pub const LABELS: [&str; 7] = ["File", "Edit", "Selection", "View", "Go", "Run", "Terminal"];
const LEFT: f32 = 12.0;
const GAP: f32 = 8.0;

pub fn items(bar: Rect) -> Vec<(&'static str, Rect)> {
    let mut x = bar.origin.x + LEFT;
    LABELS
        .iter()
        .map(|label| {
            let width = label.chars().count() as f32 * 8.0 + 16.0;
            let rect = Rect::new(x, bar.origin.y, width, bar.size.height);
            x += width + GAP;
            (*label, rect)
        })
        .collect()
}

pub fn hit(bar: Rect, point: Point) -> Option<&'static str> {
    items(bar)
        .into_iter()
        .find(|(_, rect)| rect.contains(point))
        .map(|(label, _)| label)
}

pub fn draw(scene: &mut FrameScene, viewport: Rect, bar: Rect) {
    scene.push_quad(bar, Color::rgb(0.075, 0.086, 0.11), viewport);
    scene.push_quad(
        Rect::new(bar.origin.x, bar.max_y() - 1.0, bar.size.width, 1.0),
        Color::rgb(0.16, 0.18, 0.22),
        viewport,
    );
    for (label, rect) in items(bar) {
        scene.push_text(
            label.to_owned(),
            Rect::new(
                rect.origin.x + 8.0,
                rect.origin.y + 5.0,
                rect.size.width - 8.0,
                22.0,
            ),
            TextStyle {
                clip: viewport,
                color: Color::rgb(0.72, 0.75, 0.80),
                font_size: 13.0,
                line_height: 20.0,
                family: TextFamily::SansSerif,
            },
        );
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn labels_are_laid_out_left_to_right_and_can_be_hit() {
        let bar = Rect::new(0.0, 0.0, 800.0, 30.0);
        let laid_out = items(bar);
        assert_eq!(laid_out.len(), LABELS.len());
        assert!(
            laid_out
                .windows(2)
                .all(|pair| pair[0].1.max_x() <= pair[1].1.origin.x)
        );
        assert_eq!(hit(bar, Point { x: 20.0, y: 15.0 }), Some("File"));
        assert_eq!(hit(bar, Point { x: 790.0, y: 15.0 }), None);
    }
}
