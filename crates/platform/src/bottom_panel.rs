use codeweaver_render::{Color, FrameScene, Point, Rect, TextFamily, TextStyle};
use serde::{Deserialize, Serialize};

pub const HEADER: f32 = 30.0;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Tab {
    Problems,
    Output,
    Terminal,
    DebugConsole,
}

const TABS: [Tab; 4] = [Tab::Problems, Tab::Output, Tab::Terminal, Tab::DebugConsole];

#[derive(Deserialize, Serialize)]
pub struct Preferences {
    pub tab: Tab,
    pub hidden: bool,
    pub height: Option<f32>,
}

impl Tab {
    pub fn label(self) -> &'static str {
        match self {
            Self::Problems => "问题",
            Self::Output => "输出",
            Self::Terminal => "终端",
            Self::DebugConsole => "调试控制台",
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Action {
    Select(Tab),
    Hide,
}

fn buttons(panel: Rect) -> impl Iterator<Item = (Action, Rect)> {
    let close = panel.size.width.min(32.0);
    let width = ((panel.size.width - close) / TABS.len() as f32).min(112.0);
    TABS.into_iter().enumerate().map(move |(index, tab)| {
        (Action::Select(tab), Rect::new(panel.origin.x + index as f32 * width, panel.origin.y, width, HEADER))
    }).chain(std::iter::once((
        Action::Hide,
        Rect::new(panel.max_x() - close, panel.origin.y, close, HEADER),
    )))
}

pub fn hit(panel: Rect, point: Point) -> Option<Action> {
    buttons(panel).find_map(|(action, rect)| rect.contains(point).then_some(action))
}

pub fn content(panel: Rect) -> Rect {
    Rect::new(panel.origin.x, panel.origin.y + HEADER, panel.size.width,
        (panel.size.height - HEADER).max(0.0))
}

pub fn draw(scene: &mut FrameScene, panel: Rect, active: Tab, problems: usize) {
    let header = Rect::new(panel.origin.x, panel.origin.y, panel.size.width, HEADER);
    scene.push_quad(header, Color::rgb(0.11, 0.13, 0.17), header);
    for (action, rect) in buttons(panel) {
        let selected = action == Action::Select(active);
        if selected {
            scene.push_quad(Rect::new(rect.origin.x, rect.max_y() - 2.0, rect.size.width, 2.0),
                Color::rgb(0.30, 0.58, 0.96), header);
        }
        let label = match action {
            Action::Select(Tab::Problems) if problems > 0 => format!("问题 {problems}"),
            Action::Select(tab) => tab.label().to_owned(),
            Action::Hide => "×".to_owned(),
        };
        scene.push_text(label, Rect::new(rect.origin.x + 7.0, rect.origin.y + 6.0,
            (rect.size.width - 10.0).max(1.0), 18.0), TextStyle {
            clip: rect,
            color: if selected { Color::rgb(0.90, 0.93, 0.98) } else { Color::rgb(0.62, 0.68, 0.77) },
            font_size: 12.0,
            line_height: 18.0,
            family: TextFamily::SansSerif,
        });
    }
}
