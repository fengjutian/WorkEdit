//! The file picker opened by Ctrl+P.

use std::path::{Path, PathBuf};
use std::sync::mpsc::{self, Receiver, TryRecvError};
use std::time::{Duration, Instant};
use codeweaver_workspace::worktree::Worktree;
use codeweaver_render::{FrameScene, Rect, TextFamily, TextStyle};
use codeweaver_ui::TextMeasurer;
use winit::keyboard::{Key, NamedKey};
use crate::rename::RenameBox;
use crate::theme::Palette;

const ROW_HEIGHT: f32 = 24.0;
const REFRESH_INTERVAL: Duration = Duration::from_secs(1);
const VISIBLE_ROWS: usize = 12;

pub enum Command { None, Close, Open(PathBuf) }

pub struct QuickOpen {
    input: RenameBox,
    roots: Vec<PathBuf>,
    files: Vec<PathBuf>,
    shown: Vec<usize>,
    selected: usize,
    worktree: Worktree,
    next_refresh: Instant,
    refresh: Option<Receiver<Vec<PathBuf>>>,
}

impl QuickOpen {
    #[cfg(test)]
    pub fn new(roots: Vec<PathBuf>) -> Self {
        Self::with_worktree(roots, &Worktree::default())
    }

    pub fn with_worktree(roots: Vec<PathBuf>, worktree: &Worktree) -> Self {
        let files = list_files(worktree, &roots);
        let shown = (0..files.len()).collect();
        Self {
            input: RenameBox::message("快速打开"),
            roots,
            files,
            shown,
            selected: 0,
            worktree: worktree.clone(),
            next_refresh: Instant::now() + REFRESH_INTERVAL,
            refresh: None,
        }
    }

    /// Polls the background directory refresh. Returns true when the picker changed.
    pub fn poll_refresh(&mut self, now: Instant) -> bool {
        if let Some(refresh) = &self.refresh {
            let result = match refresh.try_recv() {
                Ok(files) => Some(files),
                Err(TryRecvError::Empty) => return false,
                Err(TryRecvError::Disconnected) => None,
            };
            self.refresh = None;
            self.next_refresh = now + REFRESH_INTERVAL;
            return result.is_some_and(|files| self.replace_files(files));
        }
        if now >= self.next_refresh {
            let roots = self.roots.clone();
            let worktree = self.worktree.clone();
            let (sender, receiver) = mpsc::channel();
            std::thread::spawn(move || {
                let _ = sender.send(list_files(&worktree, &roots));
            });
            self.refresh = Some(receiver);
        }
        false
    }

    fn replace_files(&mut self, files: Vec<PathBuf>) -> bool {
        if files == self.files {
            return false;
        }
        let old_row = self.selected;
        let selected_path = self.shown().nth(old_row).cloned();
        self.files = files;
        self.filter();
        let restored_row = selected_path
            .and_then(|path| self.shown().position(|candidate| *candidate == path));
        self.selected = restored_row.unwrap_or_else(|| old_row.min(self.shown.len().saturating_sub(1)));
        true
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

fn list_files(worktree: &Worktree, roots: &[PathBuf]) -> Vec<PathBuf> {
    let mut files = Vec::new();
    for root in roots {
        collect(worktree, root, &mut files);
    }
    files.sort_by_cached_key(|path| (path.to_string_lossy().to_lowercase(), path.clone()));
    files.dedup();
    files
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

pub fn draw(scene: &mut FrameScene, viewport: Rect, body: Rect, panel: &QuickOpen, measurer: &mut dyn TextMeasurer, theme: &Palette) {
    let width = 640.0_f32.min(body.size.width);
    let first_row = panel.selected().saturating_sub(VISIBLE_ROWS - 1);
    let shown: Vec<_> = panel.shown().skip(first_row).take(VISIBLE_ROWS).collect();
    let rect = Rect::new(body.origin.x + 12.0, body.origin.y + 12.0, width, 42.0 + shown.len() as f32 * ROW_HEIGHT);
    // The box of the picker, and the ground it stands on.
    scene.push_overlay_quad(rect, theme.window.quick_input_background, viewport);
    scene.push_overlay_text(format!("快速打开  {}", panel.input().text()), Rect::new(rect.origin.x + 12.0, rect.origin.y + 9.0, width - 24.0, 24.0), TextStyle { clip: rect, color: theme.window.quick_input_foreground, font_size: 14.0, line_height: 20.0, family: TextFamily::SansSerif });
    for (row, path) in shown.into_iter().enumerate() {
        let y = rect.origin.y + 40.0 + row as f32 * ROW_HEIGHT;
        // The row that is picked is the one that stands out.
        if first_row + row == panel.selected() { scene.push_overlay_quad(Rect::new(rect.origin.x, y, width, ROW_HEIGHT), theme.window.quick_input_list_focus_background, viewport); }
        let name = path.file_name().and_then(|n| n.to_str()).unwrap_or("?");
        scene.push_overlay_text(name.to_owned(), Rect::new(rect.origin.x + 12.0, y + 2.0, width * 0.4, 20.0), TextStyle { clip: rect, color: theme.window.quick_input_foreground, font_size: 13.0, line_height: 19.0, family: TextFamily::SansSerif });
        // The place of the file is said quietly: it is the detail of the file.
        let place = panel.place(path); let measured = measurer.measure(&place, 12.0).width;
        scene.push_overlay_text(place, Rect::new(rect.max_x() - measured - 12.0, y + 3.0, measured, 18.0), TextStyle { clip: rect, color: theme.window.description_foreground, font_size: 12.0, line_height: 17.0, family: TextFamily::SansSerif });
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
    fn an_open_picker_refreshes_and_preserves_the_selected_path() {
        let root = crate::testing::scratch_dir("quick-open-refresh");
        let selected = root.join("b.txt");
        let renamed = root.join("d.txt");
        fs::write(&selected, "").unwrap();
        fs::write(root.join("c.txt"), "").unwrap();
        let mut panel = QuickOpen::new(vec![root.clone()]);
        panel.handle(&Key::Character("txt"), Some("txt"), false);

        fs::rename(root.join("c.txt"), &renamed).unwrap();
        fs::write(root.join("a.txt"), "").unwrap();
        fs::write(root.join("ignored.md"), "").unwrap();
        refresh_now(&mut panel);
        assert_eq!(panel.shown().nth(panel.selected()), Some(&selected));
        assert_eq!(panel.shown().count(), 3);
        assert_eq!(panel.shown().last(), Some(&renamed));

        fs::remove_file(&selected).unwrap();
        refresh_now(&mut panel);
        assert_eq!(panel.shown().nth(panel.selected()), Some(&renamed));
        assert_eq!(panel.input().text(), "txt");
    }

    fn refresh_now(panel: &mut QuickOpen) {
        assert!(!panel.poll_refresh(panel.next_refresh));
        let deadline = Instant::now() + Duration::from_secs(3);
        while Instant::now() < deadline {
            if panel.poll_refresh(Instant::now()) {
                return;
            }
            std::thread::sleep(Duration::from_millis(5));
        }
        panic!("the picker did not receive an updated file list");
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
