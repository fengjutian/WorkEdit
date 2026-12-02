use std::path::{Path, PathBuf};

use codeweaver_render::{FrameScene, Point, Rect, TextFamily, TextStyle};

use crate::theme::Palette;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Action {
    Preview,
    Copy,
    Cut,
    Paste,
    CopyPath,
    NewFile,
    NewFolder,
    Rename,
    Delete,
}

impl Action {
    fn label(self) -> &'static str {
        match self {
            Self::Preview => "预览文件",
            Self::Copy => "复制",
            Self::Cut => "剪切",
            Self::Paste => "粘贴",
            Self::CopyPath => "复制路径",
            Self::NewFile => "新建文件",
            Self::NewFolder => "新建文件夹",
            Self::Rename => "重命名",
            Self::Delete => "删除",
        }
    }
}

#[derive(Clone, Debug)]
pub struct ExplorerMenu {
    pub path: PathBuf,
    pub origin: Point,
    actions: Vec<Action>,
    selected: usize,
}

impl ExplorerMenu {
    pub fn new(path: PathBuf, origin: Point) -> Self {
        let mut actions = Vec::new();
        if path.is_dir() {
            actions.extend([Action::NewFile, Action::NewFolder]);
        } else {
            actions.push(Action::Preview);
        }
        actions.extend([Action::Rename, Action::Delete]);
        actions.extend([Action::Copy, Action::Cut, Action::Paste, Action::CopyPath]);
        Self { path, origin, actions, selected: 0 }
    }

    pub fn target_directory(&self) -> &Path {
        if self.path.is_dir() {
            &self.path
        } else {
            self.path.parent().unwrap_or(&self.path)
        }
    }

    pub fn select_next(&mut self) {
        self.selected = (self.selected + 1).min(self.actions.len().saturating_sub(1));
    }

    pub fn select_previous(&mut self) {
        self.selected = self.selected.saturating_sub(1);
    }

    pub fn selected(&self) -> Action {
        self.actions[self.selected]
    }

    pub fn hit(&self, point: Point, viewport: Rect) -> Option<Action> {
        let rect = menu_rect(self, viewport);
        if !rect.contains(point) {
            return None;
        }
        let row = ((point.y - rect.origin.y - 4.0) / 25.0).floor() as usize;
        self.actions.get(row).copied()
    }
}

fn menu_rect(menu: &ExplorerMenu, viewport: Rect) -> Rect {
    let width = 190.0;
    let height = menu.actions.len() as f32 * 25.0 + 8.0;
    let x = menu.origin.x.min((viewport.size.width - width - 4.0).max(4.0));
    let y = menu.origin.y.min((viewport.size.height - height - 4.0).max(4.0));
    Rect::new(x, y, width, height)
}

pub fn draw(scene: &mut FrameScene, viewport: Rect, menu: &ExplorerMenu, theme: &Palette) {
    let rect = menu_rect(menu, viewport);
    // The ground of the menu: it opens over the tree of files, so it is a
    // block of colour of its own.
    scene.push_overlay_quad(rect, theme.window.menu_background, viewport);
    // The line along the top of the menu.
    scene.push_overlay_quad(
        Rect::new(rect.origin.x, rect.origin.y, rect.size.width, 1.0),
        theme.window.menu_border,
        viewport,
    );
    for (index, action) in menu.actions.iter().enumerate() {
        let row = Rect::new(rect.origin.x + 4.0, rect.origin.y + 4.0 + index as f32 * 25.0, rect.size.width - 8.0, 25.0);
        if index == menu.selected {
            // The thing that is picked is the one that stands out.
            scene.push_overlay_quad(row, theme.window.menu_selection_background, rect);
        }
        scene.push_overlay_text(action.label(), Rect::new(row.origin.x + 10.0, row.origin.y + 3.0, row.size.width - 20.0, 20.0), TextStyle {
            clip: rect,
            color: theme.window.menu_foreground,
            font_size: 13.0,
            line_height: 19.0,
            family: TextFamily::SansSerif,
        });
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_file_has_only_file_actions() {
        let menu = ExplorerMenu::new(PathBuf::from("src/main.rs"), Point { x: 10.0, y: 10.0 });
        assert_eq!(menu.actions, vec![Action::Preview, Action::Rename, Action::Delete,
            Action::Copy, Action::Cut, Action::Paste, Action::CopyPath]);
    }

    #[test]
    fn keyboard_selection_moves_through_the_menu() {
        let root = PathBuf::from(env!("CARGO_MANIFEST_DIR"));
        let mut menu = ExplorerMenu::new(root, Point { x: 10.0, y: 10.0 });
        assert_eq!(menu.selected(), Action::NewFile);
        menu.select_next();
        assert_eq!(menu.selected(), Action::NewFolder);
        menu.select_previous();
        assert_eq!(menu.selected(), Action::NewFile);
    }
}
