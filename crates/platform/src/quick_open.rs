//! The file picker opened by Ctrl+P.

use std::path::{Path, PathBuf};
use codeweaver_workspace::worktree::Worktree;
use codeweaver_render::{Color, FrameScene, Rect, TextFamily, TextStyle};
use codeweaver_ui::TextMeasurer;
use winit::keyboard::{Key, NamedKey};
use crate::rename::RenameBox;

const ROW_HEIGHT: f32 = 24.0;

pub enum Command { None, Close, Open(PathBuf) }

pub struct QuickOpen {
    input: RenameBox,
    roots: Vec<PathBuf>,
    files: Vec<PathBuf>,
    shown: Vec<usize>,
    selected: usize,
}

impl QuickOpen {
    #[cfg(test)]
    pub fn new(roots: Vec<PathBuf>) -> Self {
        Self::with_worktree(roots, &Worktree::default())
    }

    pub fn with_worktree(roots: Vec<PathBuf>, worktree: &Worktree) -> Self {
        let mut files = Vec::new();
        for root in &roots { collect(worktree, root, &mut files); }
        files.sort_by_key(|path| path.to_string_lossy().to_lowercase());
        let shown = (0..files.len()).collect();
        Self { input: RenameBox::message("快速打开"), roots, files, shown, selected: 0 }
    }

    pub fn shown(&self) -> impl Iterator<Item=&PathBuf> { self.shown.iter().filter_map(|i| self.files.get(*i)) }
    pub fn selected(&self) -> usize { self.selected }
    pub fn input(&self) -> &RenameBox { &self.input }
    pub fn place(&self, path: &Path) -> String {
        self.roots.iter().find_map(|root| path.strip_prefix(root).ok())
            .unwrap_or(path).to_string_lossy().replace('\\', "/")
    }
    fn filter(&mut self) {
        let query = self.input.text().to_lowercase();
        let roots = &self.roots;
        self.shown = self.files.iter().enumerate().filter_map(|(i, path)| {
            let relative = roots.iter().find_map(|root| path.strip_prefix(root).ok()).unwrap_or(path);
            relative.to_string_lossy().to_lowercase().contains(&query).then_some(i)
        }).collect();
        self.selected = 0;
    }
    pub fn handle<T: AsRef<str>>(&mut self, key: &Key<T>, text: Option<&str>, control: bool) -> Command {
        match key {
            Key::Named(NamedKey::Escape) => return Command::Close,
            Key::Named(NamedKey::Enter) => return self.shown.get(self.selected).and_then(|i| self.files.get(*i)).cloned().map(Command::Open).unwrap_or(Command::None),
            Key::Named(NamedKey::ArrowDown) => { if !self.shown.is_empty() { self.selected = (self.selected + 1) % self.shown.len(); } return Command::None; }
            Key::Named(NamedKey::ArrowUp) => { if !self.shown.is_empty() { self.selected = self.selected.checked_sub(1).unwrap_or(self.shown.len() - 1); } return Command::None; }
            _ => {}
        }
        self.input.handle_key(key, text, control);
        self.filter();
        Command::None
    }
}

fn collect(worktree: &Worktree, folder: &Path, out: &mut Vec<PathBuf>) {
    if out.len() >= 5000 { return; }
    let Ok(entries) = worktree.entries(folder) else { return; };
    for entry in entries.iter() {
        let path = &entry.path;
        if entry.kind.is_dir() {
            let name = path.file_name().and_then(|n| n.to_str()).unwrap_or("");
            if ![".git", "target", "node_modules", "dist", ".venv"].contains(&name) { collect(worktree, path, out); }
        } else if entry.kind.is_file() { out.push(path.clone()); }
        if out.len() >= 5000 { break; }
    }
}

pub fn draw(scene: &mut FrameScene, viewport: Rect, body: Rect, panel: &QuickOpen, measurer: &mut dyn TextMeasurer) {
    let width = 640.0_f32.min(body.size.width);
    let shown: Vec<_> = panel.shown().take(12).collect();
    let rect = Rect::new(body.origin.x + 12.0, body.origin.y + 12.0, width, 42.0 + shown.len() as f32 * ROW_HEIGHT);
    scene.push_quad(rect, Color::rgb(0.10, 0.12, 0.16), viewport);
    scene.push_text(format!("快速打开  {}", panel.input().text()), Rect::new(rect.origin.x + 12.0, rect.origin.y + 9.0, width - 24.0, 24.0), TextStyle { clip: rect, color: Color::rgb(0.88,0.90,0.95), font_size: 14.0, line_height: 20.0, family: TextFamily::SansSerif });
    for (row, path) in shown.into_iter().enumerate() {
        let y = rect.origin.y + 40.0 + row as f32 * ROW_HEIGHT;
        if row == panel.selected() { scene.push_quad(Rect::new(rect.origin.x, y, width, ROW_HEIGHT), Color::rgb(0.18,0.30,0.52), viewport); }
        let name = path.file_name().and_then(|n| n.to_str()).unwrap_or("?");
        scene.push_text(name.to_owned(), Rect::new(rect.origin.x + 12.0, y + 2.0, width * 0.4, 20.0), TextStyle { clip: rect, color: Color::rgb(0.88,0.90,0.95), font_size: 13.0, line_height: 19.0, family: TextFamily::SansSerif });
        let place = panel.place(path); let measured = measurer.measure(&place, 12.0).width;
        scene.push_text(place, Rect::new(rect.max_x() - measured - 12.0, y + 3.0, measured, 18.0), TextStyle { clip: rect, color: Color::rgb(0.52,0.57,0.66), font_size: 12.0, line_height: 17.0, family: TextFamily::SansSerif });
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::fs;

    #[test]
    fn typing_filters_files_and_enter_opens_the_pick() {
        let root = crate::testing::scratch_dir("quick-open-filter");
        fs::write(root.join("alpha.rs"), "").unwrap();
        fs::write(root.join("beta.rs"), "").unwrap();
        let mut panel = QuickOpen::new(vec![root.clone()]);

        panel.handle(&Key::Character("b"), Some("b"), false);

        let shown: Vec<_> = panel.shown().cloned().collect();
        assert_eq!(shown, vec![root.join("beta.rs")]);
        match panel.handle::<&str>(&Key::Named(NamedKey::Enter), None, false) {
            Command::Open(path) => assert_eq!(path, root.join("beta.rs")),
            _ => panic!("the picked file was not opened"),
        }
    }

    #[test]
    fn build_products_are_not_listed() {
        let root = crate::testing::scratch_dir("quick-open-ignored");
        fs::create_dir_all(root.join("target")).unwrap();
        fs::write(root.join("target/generated.rs"), "").unwrap();
        fs::write(root.join("main.rs"), "").unwrap();

        let panel = QuickOpen::new(vec![root.clone()]);
        let shown: Vec<_> = panel.shown().cloned().collect();

        assert_eq!(shown, vec![root.join("main.rs")]);
    }
}
