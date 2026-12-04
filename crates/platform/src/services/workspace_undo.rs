//! Undo across files: one edit touches several files, one Ctrl+Z takes all of them back.
//!
//! The editor's own undo stack is one stack per document, and one edit is one
//! step. An edit that spans files is different: a find and replace over the
//! workspace touches several files, and taking it back should also be a single
//! Ctrl+Z that puts **all** of them back.
//!
//! [`WorkspaceUndo`] is the stack that holds such cross-file edits. [`UndoGroup`]
//! is one cross-file edit (one undo unit), and every [`DocumentUndo`] inside it
//! is the record of one file.
//!
//! # The order of the entries in a group
//!
//! When one edit changes the files A and B, the rollback has to go in **the
//! reverse of the order the edit was applied in**: the file that was changed
//! last is taken back first. Cross-file changes often depend on that order (a
//! line written in one file may be a line number in another), and the offsets
//! do not line up when the order is wrong.
//!
//! [`UndoGroup`] takes care of that: the entries of a group are already sorted
//! in rollback order, and the caller applies them in the order
//! [`UndoGroup::steps`] gives.
//!
//! # This module does not touch the window
//!
//! The module only keeps the records; it does not own the buffers. Writing the
//! inverse transaction back into the document is the job of the caller
//! ([`UndoApplier`]). That way it can be unit tested and does not depend on the
//! state of the window.

use std::{
    ops::Range,
    path::{Path, PathBuf},
    sync::Arc,
};

use codeweaver_text::{Buffer, BufferVersion, TextEdit, TextOffset, Transaction};

/// The text of a file before and after one cross-file edit.
///
/// Edits inside a buffer do not need it: the buffer knows its own text, and the
/// inverse transaction is enough. Edits that reach the disk do need it — when
/// the file is not in the editor, these two texts are the only thing that says
/// which of them has to be written back. It also answers the question of
/// whether the record is still current: when the text of the file does not
/// match it, someone has touched the file since this edit.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct FileContent {
    /// The text before the edit.
    pub before: String,
    /// The text after the edit.
    pub after: String,
}

impl FileContent {
    /// The text before and after the edit.
    pub fn new(before: impl Into<String>, after: impl Into<String>) -> Self {
        Self {
            before: before.into(),
            after: after.into(),
        }
    }
}

/// 一个文件在一次跨文件编辑里留下的账。
///
/// 它记两头的账：逆事务把文件退回这次编辑之前的样子，正向事务把这次编辑
/// 再做一遍。两头都要有：撤销只需要逆事务，重做需要正向事务，而逆事务
/// 推不出正向事务（它只知道自己换掉了什么，不知道换上去的是什么）。
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct DocumentUndo {
    /// 这个文件在编辑器的路径。
    pub path: PathBuf,
    /// 退回这次编辑要用的逆事务。
    pub inverse: Transaction,
    /// 这次编辑本身：把这次编辑再做一遍要用的正向事务。
    pub transaction: Transaction,
    /// 编辑之前的光标。
    pub carets_from: Vec<TextOffset>,
    /// 编辑之后的光标。
    pub carets_to: Vec<TextOffset>,
    /// 这个文件改前改后的文本。
    ///
    /// 没有它的时候，这份账只管缓冲区里的文件：文件被关掉又打开，逆事务就
    /// 落不进任何地方了。
    pub content: Option<FileContent>,
}

impl DocumentUndo {
    /// 一个文件在一次跨文件编辑里留下的账。
    pub fn new(
        path: impl Into<PathBuf>,
        inverse: Transaction,
        transaction: Transaction,
        carets_from: Vec<TextOffset>,
        carets_to: Vec<TextOffset>,
    ) -> Self {
        Self {
            path: path.into(),
            inverse,
            transaction,
            carets_from,
            carets_to,
            content: None,
        }
    }

    /// 一份连着改前改后文本的账。
    pub fn with_content(
        path: impl Into<PathBuf>,
        inverse: Transaction,
        transaction: Transaction,
        carets_from: Vec<TextOffset>,
        carets_to: Vec<TextOffset>,
        content: FileContent,
    ) -> Self {
        Self {
            path: path.into(),
            inverse,
            transaction,
            carets_from,
            carets_to,
            content: Some(content),
        }
    }
}

/// 一个撤销单元现在是什么状态。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum GroupState {
    /// 这次编辑还在文档里：组里带的是这次编辑本身。
    Applied,
    /// 这次编辑已经被退回去了：组里带的是逆事务。
    Undone,
}

/// 一次跨文件的编辑，也就是工作区撤销栈里的一步。
///
/// 一个组是一次编辑，不管它改了几个文件：用户按一次 Ctrl+Z，这一组里的
/// 文件全退回去。
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct UndoGroup {
    /// 组里的文件，按这一次要走的顺序排好。
    entries: Vec<Arc<DocumentUndo>>,
    /// 这一组现在是什么状态。
    state: GroupState,
    /// 这一组做完的时候，编辑器里的样子。
    mark: Option<UndoMark>,
}

impl UndoGroup {
    /// 一次跨文件的编辑。
    ///
    /// `entries` 按当初**应用**的顺序排：先改的 A 在前，后改的 B 在后。
    /// 撤销的时候这个顺序会被倒过来（见 [`WorkspaceUndo::undo`]）。
    pub fn new(entries: Vec<DocumentUndo>) -> Self {
        Self::with_mark(entries, None)
    }

    /// 一次跨文件的编辑，外加它做完时编辑器里的样子。
    ///
    /// 标记是给「谁是最新的那一次」这个问题用的：用户在批量编辑之后又在某个
    /// 文档里改过，那么 Ctrl+Z 应该先退那次改动，而不是这一组。没有标记的组
    /// 永远当最新的处理。
    pub fn with_mark(entries: Vec<DocumentUndo>, mark: Option<UndoMark>) -> Self {
        Self {
            entries: entries.into_iter().map(Arc::new).collect(),
            state: GroupState::Applied,
            mark,
        }
    }

    /// 这一组做完时编辑器里的样子。
    pub fn mark(&self) -> Option<&UndoMark> {
        self.mark.as_ref()
    }

    /// 这一组现在是什么状态。
    pub fn state(&self) -> GroupState {
        self.state
    }

    /// 组里的文件，按这一次要走的顺序排好。
    pub fn entries(&self) -> &[Arc<DocumentUndo>] {
        &self.entries
    }

    /// 这次编辑动了几个文件。
    pub fn len(&self) -> usize {
        self.entries.len()
    }

    /// 这次编辑没有动任何文件。
    pub fn is_empty(&self) -> bool {
        self.entries.is_empty()
    }

    /// 这一组要走的一步一步。
    ///
    /// 顺序就是该走的顺序：撤销拿到的组是回退顺序（后改的文件先退），
    /// 重做拿到的组是应用顺序（先改的文件先做）。
    ///
    /// 事务也跟着方向走：撤销时是逆事务，重做时是正向事务。
    /// 光标是这一步走完之后文档应该有的光标。
    pub fn steps(&self) -> impl Iterator<Item = DocumentStep<'_>> {
        let state = self.state;
        self.entries.iter().map(move |entry| match state {
            GroupState::Applied => DocumentStep {
                entry: entry.as_ref(),
                path: entry.path.as_path(),
                transaction: &entry.transaction,
                carets: &entry.carets_to,
                undoing: false,
            },
            GroupState::Undone => DocumentStep {
                entry: entry.as_ref(),
                path: entry.path.as_path(),
                transaction: &entry.inverse,
                carets: &entry.carets_from,
                undoing: true,
            },
        })
    }

    /// 同一个组的另一个状态：条目的顺序倒过来，方向也倒过来。
    ///
    /// 应用顺序和回退顺序互为反面，所以倒一次就够了。
    fn flipped(&self) -> Self {
        let mut entries = self.entries.clone();
        entries.reverse();
        let state = match self.state {
            GroupState::Applied => GroupState::Undone,
            GroupState::Undone => GroupState::Applied,
        };
        Self {
            entries,
            state,
            mark: self.mark.clone(),
        }
    }
}

/// 一组跨文件编辑做完的时候，编辑器里的样子。
///
/// 撤销栈要知道这一组是不是**最新的**那一次编辑：用户在批量编辑之后又在
/// 某个文档里改过，那么 Ctrl+Z 应该先退那次改动，而不是这一组。这个标记记的
/// 就是每个打开的文档在那时的撤销栈深度——深度变了，就是有人动过它。
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct UndoMark {
    /// 每个打开的文档，和它那时候的撤销栈深度。
    pub depths: Vec<(PathBuf, usize)>,
}

impl UndoMark {
    /// 一组文档的深度。
    pub fn new(depths: Vec<(PathBuf, usize)>) -> Self {
        Self { depths }
    }

    /// 这个文档在那时的撤销栈深度。
    ///
    /// 没有记过的文档是刚打开的：它的深度是零。
    pub fn depth_of(&self, path: &Path) -> Option<usize> {
        self.depths
            .iter()
            .find(|(known, _)| known == path)
            .map(|(_, depth)| *depth)
    }
}

/// 一组里的一步：一个文件要写回去的东西。
#[derive(Clone, Copy, Debug)]
pub struct DocumentStep<'a> {
    /// 这个文件留下的那份账。
    ///
    /// 账上有两头的信息：逆事务和正向事务，还有改前改后的文本。往回退的时候
    /// 需要的是逆事务，往回做的时候需要的是正向事务，要认出当前该用哪一个，
    /// 就得看见这份账本身。
    pub entry: &'a DocumentUndo,
    /// 这个文件。
    pub path: &'a Path,
    /// 要应用的事务。
    pub transaction: &'a Transaction,
    /// 这一步走完之后，这个文件应该有的光标。
    pub carets: &'a [TextOffset],
    /// 这一步是把文件退回去，还是把文件改回去。
    pub undoing: bool,
}

/// 把一组里的事务写回文档。
///
/// 工作区撤销栈只管账，文本住在文档里。谁把事务写回去，由调用方实现。
pub trait UndoApplier {
    /// 把一步写回它的文档。
    ///
    /// `step.transaction` 是这一步要应用的事务（撤销时是逆事务，重做时是正向
    /// 事务），`step.carets` 是这一步走完之后文档应该有的光标。
    fn apply(&mut self, step: &DocumentStep<'_>) -> Result<(), String>;
}

impl<F> UndoApplier for F
where
    F: FnMut(&DocumentStep<'_>) -> Result<(), String>,
{
    fn apply(&mut self, step: &DocumentStep<'_>) -> Result<(), String> {
        (*self)(step)
    }
}

/// 工作区级别的撤销栈：改了一个以上文件的编辑都在这里。
///
/// 栈里的一步是一整个跨文件编辑，不是单个文件的一步。
/// 用户按一次 Ctrl+Z，这一组里的文件全退回去。
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct WorkspaceUndo {
    /// 还在文档里的编辑。
    undo: Vec<UndoGroup>,
    /// 已经退回去、还能再做回来的编辑。
    redo: Vec<UndoGroup>,
}

impl WorkspaceUndo {
    /// 一个空栈。
    pub fn new() -> Self {
        Self::default()
    }

    /// 压入一个撤销单元。
    ///
    /// 压入新单元时清空 redo 栈：文档里的文本已经不是 redo 那边以为的样子
    /// 了，那条分支不能再走。这和编辑器自己的 undo 栈是一个道理。
    pub fn push(&mut self, group: UndoGroup) {
        // A new change invalidates the redo branch.
        self.redo.clear();
        self.undo.push(group);
    }

    /// 取出最近的一次跨文件编辑，把它变成「已经退回去」的样子。
    ///
    /// 拿到的组里，每个文件带的是逆事务，文件的顺序是**回退顺序**：
    /// 当初后改的文件先退。调用方照着 [`UndoGroup::steps`] 的顺序应用，
    /// 这一组就整个退回去了。
    pub fn undo(&mut self) -> Option<UndoGroup> {
        let group = self.undo.pop()?;
        let undone = group.flipped();
        self.redo.push(undone.clone());
        Some(undone)
    }

    /// 取出最近一次退回去的编辑，把它变成「又做回来了」的样子。
    ///
    /// 拿到的组里，每个文件带的是正向事务，文件的顺序是**应用顺序**。
    pub fn redo(&mut self) -> Option<UndoGroup> {
        let group = self.redo.pop()?;
        let applied = group.flipped();
        self.undo.push(applied.clone());
        Some(applied)
    }

    /// 撤销最近的一次跨文件编辑，把每个文件都写回去。
    ///
    /// 这就是一次 Ctrl+Z 在跨文件编辑上的样子：组里的文件一个不落。
    ///
    /// 写到一半写不进去时，这一组会被从 redo 栈里拿走：退了一半的编辑已经
    /// 不能原样再做一遍了，硬做只会把还没退的文件改得更乱。
    pub fn undo_with<A: UndoApplier>(
        &mut self,
        applier: &mut A,
    ) -> Result<Option<UndoGroup>, String> {
        let Some(group) = self.undo() else {
            return Ok(None);
        };
        for step in group.steps() {
            if let Err(error) = applier.apply(&step) {
                self.redo.pop();
                return Err(error);
            }
        }
        Ok(Some(group))
    }

    /// 把最近一次退回去的编辑再做一遍，把每个文件都写回去。
    pub fn redo_with<A: UndoApplier>(
        &mut self,
        applier: &mut A,
    ) -> Result<Option<UndoGroup>, String> {
        let Some(group) = self.redo() else {
            return Ok(None);
        };
        for step in group.steps() {
            if let Err(error) = applier.apply(&step) {
                self.undo.pop();
                return Err(error);
            }
        }
        Ok(Some(group))
    }

    /// 栈顶的那一组，还没退回去的那一组。
    ///
    /// 调用方靠它认出「最新的那一次编辑」是谁。
    pub fn peek(&self) -> Option<&UndoGroup> {
        self.undo.last()
    }

    /// 有没有可以退回去的跨文件编辑。
    pub fn can_undo(&self) -> bool {
        !self.undo.is_empty()
    }

    /// 有没有可以再做回来的跨文件编辑。
    pub fn can_redo(&self) -> bool {
        !self.redo.is_empty()
    }

    /// 还能退回去几步。
    pub fn depth(&self) -> usize {
        self.undo.len()
    }

    /// 还能再做回来几步。
    pub fn redo_depth(&self) -> usize {
        self.redo.len()
    }
}

/// 一次查找替换的命中：哪个文件、哪个位置、换成什么。
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct EditMatch {
    /// 命中所在的文件。
    pub path: PathBuf,
    /// 命中在文件里的位置。
    pub range: Range<TextOffset>,
    /// 换成什么。
    pub replacement: String,
}

impl EditMatch {
    /// 一次查找替换的命中。
    pub fn new(
        path: impl Into<PathBuf>,
        range: Range<TextOffset>,
        replacement: impl Into<String>,
    ) -> Self {
        Self {
            path: path.into(),
            range,
            replacement: replacement.into(),
        }
    }
}

/// 一个文件上的编辑计划。
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct FileEditPlan {
    /// 这个文件。
    pub path: PathBuf,
    /// 这些编辑，按它们要用的顺序排好。
    pub edits: Vec<TextEdit>,
}

impl FileEditPlan {
    /// 一个文件上的编辑计划。
    pub fn new(path: impl Into<PathBuf>, edits: Vec<TextEdit>) -> Self {
        Self {
            path: path.into(),
            edits,
        }
    }

    /// 这些编辑的事务。
    ///
    /// `base_version` 是编辑进文件之前那个文件的版本：拿旧版本算出来的
    /// 事务会被 buffer 拒掉，而不是把文档改坏。
    pub fn transaction(&self, base_version: BufferVersion) -> Transaction {
        Transaction::new(base_version, self.edits.clone())
    }
}

/// 一次改了一个以上文件的编辑。
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct BulkEdit {
    /// 这次编辑动了哪些文件，按应用的顺序排好。
    pub plans: Vec<FileEditPlan>,
}

impl BulkEdit {
    /// 一次改了一个以上文件的编辑。
    pub fn new(plans: Vec<FileEditPlan>) -> Self {
        Self { plans }
    }

    /// 把这次编辑变成**一个**撤销单元。
    ///
    /// 一次 BulkEdit 只占工作区撤销栈里的一步：这就是「一个 Ctrl+Z 全退」
    /// 的由来——不管这次编辑动了几个文件，栈里都只有一步。
    ///
    /// 每个文件的逆事务由调用方填：模块手上没有各个文件的 buffer，算不出
    /// 逆事务——逆事务里装着被换掉的原文，只有真正把编辑写进 buffer 的人
    /// 拿得到。`entry` 对每个文件问一次，答出来的是这个文件应用之后的账；
    /// 答 `None` 表示这个文件最后没有改动，不进这个撤销单元。
    ///
    /// 组的顺序就是计划的顺序：先改的文件先退（回退时倒过来）。
    pub fn into_undo_group<F>(&self, mut entry: F) -> UndoGroup
    where
        F: FnMut(&FileEditPlan) -> Option<DocumentUndo>,
    {
        let entries = self.plans.iter().filter_map(|plan| entry(plan)).collect();
        UndoGroup::new(entries)
    }
}

/// 把一组命中整理成一次跨文件的编辑计划。
///
/// 同一个文件里的命中按位置排好：buffer 的事务要求编辑不重叠而且有序，
/// 乱序的编辑会被 buffer 拒掉。文件的顺序是命中第一次出现的顺序。
pub fn plan_bulk_edit(matches: &[EditMatch]) -> BulkEdit {
    let mut plans: Vec<FileEditPlan> = Vec::new();
    for hit in matches {
        let edit = TextEdit::new(hit.range.clone(), hit.replacement.clone());
        match plans.iter_mut().find(|plan| plan.path == hit.path) {
            Some(plan) => plan.edits.push(edit),
            None => plans.push(FileEditPlan::new(hit.path.clone(), vec![edit])),
        }
    }
    for plan in &mut plans {
        plan.edits
            .sort_by_key(|edit| (edit.range.start, edit.range.end));
    }
    BulkEdit::new(plans)
}

/// 规划一次跨文件的查找替换。
///
/// `files` 是要搜的文件和它们的文本。没有命中的文件不进计划。
pub fn plan_replace(
    files: &[(PathBuf, String)],
    query: &str,
    replacement: &str,
    case_sensitive: bool,
) -> BulkEdit {
    let mut matches = Vec::new();
    for (path, text) in files {
        let buffer = Buffer::new(text.as_str());
        for range in buffer.find_all(query, case_sensitive) {
            matches.push(EditMatch::new(path.clone(), range, replacement));
        }
    }
    plan_bulk_edit(&matches)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// 记下写回文档的东西。
    #[derive(Default)]
    struct Recorder {
        steps: Vec<(PathBuf, Transaction, Vec<TextOffset>)>,
    }

    impl UndoApplier for Recorder {
        fn apply(&mut self, step: &DocumentStep<'_>) -> Result<(), String> {
            self.steps.push((
                step.path.to_path_buf(),
                step.transaction.clone(),
                step.carets.to_vec(),
            ));
            Ok(())
        }
    }

    fn transaction(replacement: &str) -> Transaction {
        Transaction::new(
            0,
            vec![TextEdit::new(TextOffset(0)..TextOffset(1), replacement)],
        )
    }

    /// 一个动了这些文件的组。
    fn group(paths: &[&str]) -> UndoGroup {
        UndoGroup::new(
            paths
                .iter()
                .map(|path| {
                    DocumentUndo::new(
                        PathBuf::from(path),
                        transaction("back"),
                        transaction("forward"),
                        vec![TextOffset(0)],
                        vec![TextOffset(1)],
                    )
                })
                .collect(),
        )
    }

    #[test]
    fn a_change_goes_back_and_comes_again() {
        let mut stack = WorkspaceUndo::new();
        let pushed = group(&["a.rs"]);
        stack.push(pushed.clone());

        assert!(stack.can_undo());
        assert_eq!(stack.depth(), 1);

        let undone = stack.undo().expect("there is a change to take back");
        assert_eq!(undone.state(), GroupState::Undone);
        assert!(stack.can_redo());
        assert_eq!(stack.redo_depth(), 1);

        let applied = stack.redo().expect("there is a change to make again");
        assert_eq!(applied.state(), GroupState::Applied);
        assert_eq!(
            applied, pushed,
            "the change comes back exactly as it went in"
        );
        assert_eq!(stack.depth(), 1);
        assert!(!stack.can_redo());
    }

    #[test]
    fn one_undo_takes_every_file_back() {
        let mut stack = WorkspaceUndo::new();
        stack.push(group(&["a.rs", "b.rs"]));

        let mut recorder = Recorder::default();
        let undone = stack
            .undo_with(&mut recorder)
            .expect("every file is written back")
            .expect("there is a change to take back");

        assert_eq!(
            recorder.steps.len(),
            2,
            "one undo writes every file of the change back"
        );
        assert_eq!(recorder.steps[0].0, PathBuf::from("b.rs"));
        assert_eq!(recorder.steps[1].0, PathBuf::from("a.rs"));
        assert_eq!(undone.state(), GroupState::Undone);
    }

    #[test]
    fn the_files_are_taken_back_in_the_reverse_order() {
        // A changed after B was changed, so B has to be taken back first:
        // the offsets of A were written against the text of B.
        let mut stack = WorkspaceUndo::new();
        stack.push(group(&["a.rs", "b.rs"]));

        let mut recorder = Recorder::default();
        stack
            .undo_with(&mut recorder)
            .expect("every file is written back");

        let order: Vec<_> = recorder
            .steps
            .iter()
            .map(|(path, _, _)| path.to_path_buf())
            .collect();
        assert_eq!(
            order,
            vec![PathBuf::from("b.rs"), PathBuf::from("a.rs")],
            "the file that was changed last is taken back first"
        );
    }

    #[test]
    fn a_rollback_writes_the_inverse_transaction() {
        let mut stack = WorkspaceUndo::new();
        stack.push(group(&["a.rs"]));

        let mut recorder = Recorder::default();
        stack
            .undo_with(&mut recorder)
            .expect("the file is written back");

        assert_eq!(
            recorder.steps[0].1,
            transaction("back"),
            "the rollback writes the inverse, not the change itself"
        );
        assert_eq!(
            recorder.steps[0].2,
            vec![TextOffset(0)],
            "the caret goes back to where it was before the change"
        );
    }

    #[test]
    fn a_redo_makes_the_change_again_in_the_order_it_was_made() {
        let mut stack = WorkspaceUndo::new();
        stack.push(group(&["a.rs", "b.rs"]));

        let mut recorder = Recorder::default();
        stack
            .undo_with(&mut recorder)
            .expect("every file is written back");
        recorder.steps.clear();

        let applied = stack
            .redo_with(&mut recorder)
            .expect("every file is written back again")
            .expect("there is a change to make again");

        assert_eq!(applied.state(), GroupState::Applied);
        let order: Vec<_> = recorder
            .steps
            .iter()
            .map(|(path, _, _)| path.to_path_buf())
            .collect();
        assert_eq!(
            order,
            vec![PathBuf::from("a.rs"), PathBuf::from("b.rs")],
            "the change is made again in the order it was made"
        );
        assert_eq!(
            recorder.steps[0].1,
            transaction("forward"),
            "the redo writes the change itself"
        );
    }

    #[test]
    fn a_new_change_drops_the_redo_branch() {
        let mut stack = WorkspaceUndo::new();
        stack.push(group(&["a.rs"]));
        stack.undo().expect("there is a change to take back");
        assert!(stack.can_redo());

        stack.push(group(&["b.rs"]));
        assert!(
            !stack.can_redo(),
            "a new change invalidates the redo branch"
        );
        assert_eq!(stack.depth(), 1);
    }

    #[test]
    fn an_empty_stack_has_nothing_to_take_back() {
        let mut stack = WorkspaceUndo::new();
        assert!(stack.undo().is_none());
        assert!(stack.redo().is_none());
        assert_eq!(stack.depth(), 0);
        assert_eq!(stack.redo_depth(), 0);
        assert!(!stack.can_undo());
        assert!(!stack.can_redo());

        let mut recorder = Recorder::default();
        assert!(
            stack
                .undo_with(&mut recorder)
                .expect("nothing to do")
                .is_none()
        );
        assert!(recorder.steps.is_empty());
    }

    #[test]
    fn a_bulk_edit_is_one_undo_unit() {
        let bulk = plan_bulk_edit(&[
            EditMatch::new("a.rs", TextOffset(0)..TextOffset(1), "x"),
            EditMatch::new("b.rs", TextOffset(2)..TextOffset(3), "y"),
            EditMatch::new("a.rs", TextOffset(4)..TextOffset(5), "z"),
        ]);

        let group = bulk.into_undo_group(|plan| {
            Some(DocumentUndo::new(
                plan.path.clone(),
                transaction("back"),
                transaction("forward"),
                vec![TextOffset(0)],
                vec![TextOffset(1)],
            ))
        });
        assert_eq!(group.len(), 2, "the change touched two files");

        let mut stack = WorkspaceUndo::new();
        stack.push(group);
        assert_eq!(
            stack.depth(),
            1,
            "a bulk edit is one step of the workspace undo stack"
        );

        let mut recorder = Recorder::default();
        stack
            .undo_with(&mut recorder)
            .expect("every file is written back");
        assert_eq!(recorder.steps.len(), 2);
        assert_eq!(stack.depth(), 0, "one undo took the whole change back");
    }

    #[test]
    fn the_plan_groups_the_hits_by_file() {
        let bulk = plan_bulk_edit(&[
            EditMatch::new("a.rs", TextOffset(4)..TextOffset(5), "z"),
            EditMatch::new("b.rs", TextOffset(2)..TextOffset(3), "y"),
            EditMatch::new("a.rs", TextOffset(0)..TextOffset(1), "x"),
        ]);

        assert_eq!(bulk.plans.len(), 2);
        assert_eq!(bulk.plans[0].path, PathBuf::from("a.rs"));
        assert_eq!(bulk.plans[1].path, PathBuf::from("b.rs"));
        assert_eq!(
            bulk.plans[0].edits[0].range,
            TextOffset(0)..TextOffset(1),
            "the edits of one file are in the order they have to be applied in"
        );
        assert_eq!(bulk.plans[0].edits[1].range, TextOffset(4)..TextOffset(5));
    }

    #[test]
    fn a_plan_carries_the_edits_of_its_file() {
        let bulk = plan_bulk_edit(&[EditMatch::new("a.rs", TextOffset(0)..TextOffset(1), "x")]);
        let transaction = bulk.plans[0].transaction(7);
        assert_eq!(transaction.base_version, 7);
        assert_eq!(transaction.edits.len(), 1);
        assert_eq!(transaction.edits[0].replacement, "x");
    }

    #[test]
    fn a_search_and_replace_over_several_files_is_planned() {
        let files = vec![
            (PathBuf::from("a.rs"), "one two one".to_owned()),
            (PathBuf::from("b.rs"), "nothing here".to_owned()),
            (PathBuf::from("c.rs"), "one one".to_owned()),
        ];
        let bulk = plan_replace(&files, "one", "1", true);

        assert_eq!(bulk.plans.len(), 2, "the file without a hit is left out");
        assert_eq!(bulk.plans[0].path, PathBuf::from("a.rs"));
        assert_eq!(bulk.plans[0].edits.len(), 2);
        assert_eq!(bulk.plans[1].path, PathBuf::from("c.rs"));
        assert_eq!(bulk.plans[1].edits.len(), 2);
    }
}
