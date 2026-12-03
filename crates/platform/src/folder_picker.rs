//! The dialog that asks for a folder.
//!
//! The dialog of Windows waits for the person to pick a folder, and it
//! waits on the thread that opened it. When that thread is the thread of
//! the window, the window stops answering while the dialog waits: Windows
//! says the window does not answer, and the menu that opened the dialog
//! stays on the screen.
//!
//! So the dialog runs on a thread of its own. The window keeps drawing
//! while the person looks for a folder, and it hears about the answer the
//! next time it wakes up.
//!
//! This is the way the open source editors do it: VS Code asks Electron
//! for the dialog of the system, and `rfd` asks the shell of Windows for
//! `IFileOpenDialog` from a thread of its own.

use std::path::PathBuf;
use std::sync::mpsc::{Receiver, TryRecvError, channel};

/// What the dialog answered.
pub enum Answer {
    /// The person picked a folder.
    Picked(PathBuf),
    /// The person closed the dialog without picking a folder.
    Cancelled,
    /// The dialog could not be opened.
    Failed(String),
}

/// A dialog that is waiting for an answer.
pub struct Pending {
    answers: Receiver<Answer>,
}

impl Pending {
    /// Opens the dialog on a thread of its own.
    ///
    /// `parent` is the handle of the window the dialog belongs to, as
    /// Windows knows it. The dialog then stays above that window, and it is
    /// closed together with it.
    pub fn start(parent: Option<isize>) -> Self {
        let answers = start_on_a_thread_of_its_own(move || open_the_dialog_for(parent));
        Self { answers }
    }

    /// Takes the answer, if the dialog has one already.
    ///
    /// The answer comes when the person has closed the dialog, so most of
    /// the time there is nothing here yet.
    pub fn poll(&self) -> Option<Answer> {
        match self.answers.try_recv() {
            Ok(answer) => Some(answer),
            Err(TryRecvError::Empty) => None,
            Err(TryRecvError::Disconnected) => {
                Some(Answer::Failed("文件夹选择器没有回答".to_owned()))
            }
        }
    }
}

/// Runs the work on a thread of its own and hands back the channel it
/// answers on.
///
/// The work takes its time - the person looks for a folder for as long as
/// they want - and the window must not wait for it.
fn start_on_a_thread_of_its_own<T: Send + 'static>(
    work: impl FnOnce() -> T + Send + 'static,
) -> Receiver<T> {
    let (sender, answers) = channel();
    std::thread::spawn(move || {
        let _ = sender.send(work());
    });
    answers
}

/// Opens the dialog of the system and waits for the answer.
fn open_the_dialog_for(parent: Option<isize>) -> Answer {
    #[cfg(windows)]
    {
        open_the_dialog(parent)
    }
    #[cfg(not(windows))]
    {
        let _ = parent;
        Answer::Failed("这个系统上还没有文件夹选择器".to_owned())
    }
}

/// Opens the dialog of the shell and waits for the answer.
#[cfg(windows)]
fn open_the_dialog(parent: Option<isize>) -> Answer {
    use windows::Win32::System::Com::{
        COINIT_APARTMENTTHREADED, COINIT_DISABLE_OLE1DDE, CoInitializeEx, CoUninitialize,
    };

    // The shell talks through COM, and COM has to be started on the thread
    // that uses it. The shell shows the dialog on the thread that opens it,
    // so that thread has to be a single-threaded apartment.
    let started = unsafe {
        CoInitializeEx(
            None,
            COINIT_APARTMENTTHREADED | COINIT_DISABLE_OLE1DDE,
        )
    };
    if started.is_err() {
        return Answer::Failed(format!("COM 没有启动起来：{}", started.message()));
    }
    let answer = unsafe { ask_the_shell(parent) };
    unsafe { CoUninitialize() };
    answer
}

/// Asks the shell of Windows for a folder.
#[cfg(windows)]
unsafe fn ask_the_shell(parent: Option<isize>) -> Answer {
    use windows::Win32::Foundation::{ERROR_CANCELLED, HWND};
    use windows::Win32::System::Com::{CLSCTX_INPROC_SERVER, CoCreateInstance, CoTaskMemFree};
    use windows::Win32::UI::Shell::{
        FOS_FORCEFILESYSTEM, FOS_PATHMUSTEXIST, FOS_PICKFOLDERS, FileOpenDialog,
        IFileOpenDialog, SIGDN_FILESYSPATH,
    };
    use windows::core::{HRESULT, IUnknown, PCWSTR};

    let dialog: IFileOpenDialog = match unsafe {
        CoCreateInstance(&FileOpenDialog, None::<&IUnknown>, CLSCTX_INPROC_SERVER)
    } {
        Ok(dialog) => dialog,
        Err(error) => return Answer::Failed(format!("文件夹选择器没有打开：{error}")),
    };
    if let Err(error) = unsafe {
        dialog.SetOptions(FOS_PICKFOLDERS | FOS_FORCEFILESYSTEM | FOS_PATHMUSTEXIST)
    } {
        return Answer::Failed(format!("文件夹选择器不能用：{error}"));
    }
    let mut title: Vec<u16> = "打开文件夹".encode_utf16().collect();
    title.push(0);
    let _ = unsafe { dialog.SetTitle(PCWSTR(title.as_ptr())) };
    // The dialog belongs to the window of the editor: it stays above that
    // window, and it is closed together with it.
    let owner = match parent {
        Some(hwnd) => HWND(hwnd as *mut std::ffi::c_void),
        None => HWND::default(),
    };
    if let Err(error) = unsafe { dialog.Show(owner) } {
        // The person closed the dialog without picking anything: that is not
        // a failure of the dialog.
        if error.code() == HRESULT::from_win32(ERROR_CANCELLED.0) {
            return Answer::Cancelled;
        }
        return Answer::Failed(format!("文件夹选择器没有回答：{error}"));
    }
    let item = match unsafe { dialog.GetResult() } {
        Ok(item) => item,
        Err(error) => return Answer::Failed(format!("文件夹选择器没有给出结果：{error}")),
    };
    let name = match unsafe { item.GetDisplayName(SIGDN_FILESYSPATH) } {
        Ok(name) => name,
        Err(error) => return Answer::Failed(format!("文件夹的名字读不出来：{error}")),
    };
    let text = unsafe { wide_text(name.0) };
    unsafe { CoTaskMemFree(Some(name.0.cast())) };
    match text {
        Some(text) if !text.is_empty() => Answer::Picked(PathBuf::from(text)),
        _ => Answer::Cancelled,
    }
}

/// Reads a string of the shell, which is a wide string with a null at the end.
#[cfg(windows)]
unsafe fn wide_text(pointer: *mut u16) -> Option<String> {
    if pointer.is_null() {
        return None;
    }
    let mut length = 0usize;
    while unsafe { *pointer.add(length) } != 0 {
        length += 1;
    }
    let text = unsafe { std::slice::from_raw_parts(pointer, length) };
    Some(String::from_utf16_lossy(text))
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The window must not wait for the dialog.
    ///
    /// The person may look for a folder for a long time. When the window
    /// waited for the answer on its own thread, the window would stop
    /// answering and Windows would say that it does not answer.
    #[test]
    fn the_work_runs_on_a_thread_of_its_own() {
        let started = std::time::Instant::now();
        let answers = start_on_a_thread_of_its_own(|| {
            std::thread::sleep(std::time::Duration::from_millis(400));
            Answer::Cancelled
        });
        assert!(
            started.elapsed() < std::time::Duration::from_millis(200),
            "the work did not hold the one that started it"
        );
        assert!(
            answers.try_recv().is_err(),
            "the answer is not there while the work is still going"
        );
    }

    /// The shell of Windows has to be able to make the dialog, and the
    /// dialog has to ask for a folder and not for a file.
    ///
    /// The dialog is never shown here: showing it would wait for a person
    /// that is not there. The test only asks the shell for one and reads
    /// back what it was told to do.
    #[cfg(windows)]
    #[test]
    fn the_shell_makes_a_dialog_that_picks_folders() {
        use windows::Win32::System::Com::{
            CLSCTX_INPROC_SERVER, COINIT_APARTMENTTHREADED, COINIT_DISABLE_OLE1DDE,
            CoCreateInstance, CoInitializeEx, CoUninitialize,
        };
        use windows::Win32::UI::Shell::{
            FOS_FORCEFILESYSTEM, FOS_PATHMUSTEXIST, FOS_PICKFOLDERS, FileOpenDialog,
            IFileOpenDialog,
        };
        use windows::core::IUnknown;

        unsafe {
            let started =
                CoInitializeEx(None, COINIT_APARTMENTTHREADED | COINIT_DISABLE_OLE1DDE);
            assert!(started.is_ok(), "COM starts: {started:?}");
            // The dialog has to be gone before COM is shut down: a COM
            // object that is let go after that points at nothing.
            {
                let dialog: IFileOpenDialog =
                    CoCreateInstance(&FileOpenDialog, None::<&IUnknown>, CLSCTX_INPROC_SERVER)
                        .expect("the shell makes the dialog");
                dialog
                    .SetOptions(FOS_PICKFOLDERS | FOS_FORCEFILESYSTEM | FOS_PATHMUSTEXIST)
                    .expect("the dialog takes the options");
                let options = dialog.GetOptions().expect("the dialog says its options");
                assert!(
                    options.contains(FOS_PICKFOLDERS),
                    "the dialog asks for folders"
                );
            }
            CoUninitialize();
        }
    }
}
