//! A shell attached to the operating system's pseudoterminal.

use std::{
    io::{Read, Write},
    path::Path,
    sync::{Arc, Mutex, mpsc},
};

use portable_pty::{Child, CommandBuilder, MasterPty, PtySize, native_pty_system};

use crate::task::{TaskOutput, TaskState};

pub struct Terminal {
    master: Option<Box<dyn MasterPty + Send>>,
    child: Option<Box<dyn Child + Send + Sync>>,
    input: mpsc::SyncSender<Vec<u8>>,
    screen: Arc<Mutex<vt100::Parser>>,
}

impl Terminal {
    pub fn start(program: &str, args: &[String], directory: &Path, size: PtySize) -> anyhow::Result<Self> {
        let pair = native_pty_system().openpty(size)?;
        let mut reader = pair.master.try_clone_reader()?;
        let mut writer = pair.master.take_writer()?;
        let mut command = CommandBuilder::new(program);
        command.args(args);
        command.cwd(directory);
        command.env("TERM", "xterm");
        let child = pair.slave.spawn_command(command)?;
        drop(pair.slave);

        let screen = Arc::new(Mutex::new(vt100::Parser::new(size.rows, size.cols, 0)));
        let parsed = Arc::clone(&screen);
        std::thread::spawn(move || {
            let mut bytes = [0; 8192];
            while let Ok(count) = reader.read(&mut bytes) {
                if count == 0 {
                    break;
                }
                parsed.lock().unwrap().process(&bytes[..count]);
            }
        });

        let (input, pending) = mpsc::sync_channel::<Vec<u8>>(128);
        std::thread::spawn(move || {
            while let Ok(bytes) = pending.recv() {
                if writer.write_all(&bytes).and_then(|_| writer.flush()).is_err() {
                    break;
                }
            }
        });
        Ok(Self { master: Some(pair.master), child: Some(child), input, screen })
    }

    pub fn resize(&self, size: PtySize) -> anyhow::Result<()> {
        if let Some(master) = &self.master
            && self.screen.lock().unwrap().screen().size() != (size.rows, size.cols)
        {
            master.resize(size)?;
            self.screen.lock().unwrap().set_size(size.rows, size.cols);
        }
        Ok(())
    }

    pub fn application_cursor(&self) -> bool {
        self.screen.lock().unwrap().screen().application_cursor()
    }

    pub fn write_input(&self, text: &str) -> Result<(), String> {
        self.input.try_send(text.as_bytes().to_vec()).map_err(|error| match error {
            mpsc::TrySendError::Full(_) => "终端输入队列已满".to_owned(),
            mpsc::TrySendError::Disconnected(_) => "终端输入已关闭".to_owned(),
        })
    }

    pub fn output(&mut self) -> TaskOutput {
        let state = match self.child.as_mut().expect("the terminal owns its child").try_wait() {
            Ok(Some(status)) => TaskState::Finished(status.exit_code() as i32),
            Ok(None) => TaskState::Running,
            Err(error) => TaskState::Failed(error.to_string()),
        };
        let parser = self.screen.lock().unwrap();
        let screen = parser.screen();
        let lines = screen.rows(0, screen.size().1).collect();
        TaskOutput { lines, state }
    }

    pub fn cursor(&self) -> Option<(u16, u16)> {
        let parser = self.screen.lock().unwrap();
        let screen = parser.screen();
        (!screen.hide_cursor()).then(|| screen.cursor_position())
    }
}

impl Drop for Terminal {
    fn drop(&mut self) {
        let master = self.master.take();
        let child = self.child.take();
        std::thread::spawn(move || {
            if let Some(mut child) = child {
                if !matches!(child.try_wait(), Ok(Some(_))) {
                    let _ = child.kill();
                }
                drop(master);
                let _ = child.wait();
            }
        });
    }
}
