//! Start the installed game (design §4.6, §4.7). Purely local: works offline.
//! Starting while the game runs opens another game window (多开).
//!
//! The game runs `launch.executable` + `launch.args` from the manifest with
//! the version directory as working directory. When the version has a
//! `content/` tree, the Electron game is pointed at it through both
//! `--xlqy-content=<dir>` and `XLQY_CONTENT_DIR=<dir>` (the external-content
//! interface of `desktop/electron/main.js`).

use std::path::PathBuf;
use std::process::Command;

use anyhow::{Context, Result};

use crate::error::{fail, kind_of, Kind};
use crate::layout::Layout;
use crate::materialize::local_path;
use crate::recovery::recover_locked;
use crate::repair::current;
use crate::running::{
    clear_launch, hold_in_use, inuse_path, record_launch, LauncherLock, INUSE_ENV,
};
use crate::verify::verify_tree;

pub const CONTENT_FLAG: &str = "--xlqy-content";
pub const CONTENT_ENV: &str = "XLQY_CONTENT_DIR";
/// Install-tree directory holding `data/` and `assets/` (design §4.6).
pub const CONTENT_SUBDIR: &str = "content";

#[derive(Clone, Debug, Default)]
pub struct LaunchOptions {
    pub extra_args: Vec<String>,
    /// Keep the launcher alive until the game exits (holds `.inuse`).
    pub wait: bool,
}

#[derive(Clone, Debug)]
pub struct Launched {
    pub pid: u32,
    pub build_seq: u64,
    pub version: String,
    pub executable: PathBuf,
    pub content_dir: Option<PathBuf>,
    pub exit_code: Option<i32>,
}

pub fn launch(layout: &Layout, opts: &LaunchOptions) -> Result<Launched> {
    // Finish/undo an interrupted install first, unless another launcher is
    // busy installing (launching the committed version is still safe).
    match LauncherLock::acquire(layout) {
        Ok(_lock) => {
            recover_locked(layout)?;
        }
        Err(e) if kind_of(&e) == Kind::Busy => {}
        Err(e) => return Err(e),
    }
    let (cur, m) = current(layout)?;
    // A running game is no reason to refuse: every start opens another game
    // window (多开, design §4.7); the game itself limits how many.
    let dir = layout.version_dir(cur.build_seq);
    let quick = verify_tree(&dir, &m, false, 4, None);
    if let Some(b) = quick.first() {
        return Err(fail(
            Kind::Integrity,
            format!("{}: {} (run 验证并修复)", b.path, b.reason),
        ));
    }
    let spec = m
        .launch
        .as_ref()
        .ok_or_else(|| fail(Kind::Config, "manifest has no launch spec"))?;
    let executable = local_path(&dir, &spec.executable);
    let content = local_path(&dir, CONTENT_SUBDIR);
    let content_dir = content.is_dir().then_some(content);
    let mut cmd = Command::new(&executable);
    cmd.current_dir(&dir).args(&spec.args).env(INUSE_ENV, inuse_path(&dir));
    if let Some(content) = &content_dir {
        cmd.arg(format!("{CONTENT_FLAG}={}", content.display()))
            .env(CONTENT_ENV, content);
    }
    cmd.args(&opts.extra_args);
    // The game takes the lock itself (desktop/electron/inuse.js); create the
    // file here so a read-only-looking version dir never stops it.
    let _ = std::fs::OpenOptions::new()
        .create(true)
        .truncate(false)
        .write(true)
        .open(inuse_path(&dir));
    let guard = if opts.wait { Some(hold_in_use(&dir)?) } else { None };
    let mut child = cmd
        .spawn()
        .with_context(|| format!("start {}", executable.display()))?;
    let pid = child.id();
    record_launch(layout, pid, cur.build_seq)?;
    layout.log(&format!("launched {} pid {pid}", cur.build_seq));
    let exit_code = if opts.wait {
        let status = child.wait()?;
        clear_launch(layout);
        drop(guard);
        status.code()
    } else {
        None
    };
    Ok(Launched {
        pid,
        build_seq: cur.build_seq,
        version: cur.version,
        executable,
        content_dir,
        exit_code,
    })
}
