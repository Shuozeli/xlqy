//! 从文件安装: the window's side of `xlqy_launcher_core::filepacks`. The files
//! a player picks add up (first the 素材包, then the 程序, or both at once)
//! until an install has used them.

use std::path::PathBuf;
use std::sync::atomic::Ordering;
use std::sync::Arc;
use std::time::Duration;

use tauri::State;
use xlqy_launcher_core::dist::filepack::{FilePack, PackKind};
use xlqy_launcher_core::error::{kind_of, Kind};
use xlqy_launcher_core::filepacks::{self, megabytes, Prepared, Step};
use xlqy_launcher_core::transport::DefaultTransport;

use crate::app::{AppState, Mode};

#[derive(Default)]
pub struct Chosen {
    pub packs: Vec<FilePack>,
    /// Waits for the player: download what the files lack, or pick another.
    pub waiting: Option<Prepared>,
}

impl Chosen {
    /// Megabytes to download, while the player is asked about them.
    pub fn question(&self) -> Option<String> {
        self.waiting.as_ref().map(|p| megabytes(p.missing_bytes))
    }

    fn add(&mut self, pack: FilePack) {
        self.packs.retain(|p| p.path != pack.path);
        self.packs.push(pack);
        self.waiting = None;
    }

    /// `素材包 2026-12、程序 3.0.6`
    fn list(&self) -> String {
        let words: Vec<String> = self
            .packs
            .iter()
            .map(|p| {
                let kind = match p.info.kind {
                    PackKind::Assets => "素材包",
                    PackKind::Program => "程序",
                    PackKind::Update => "更新",
                };
                format!("{kind} {}", p.info.version)
            })
            .collect();
        words.join("、")
    }
}

/// `--file <path>` arguments (a Setup hands the chosen files on this way).
pub fn from_arguments() -> Vec<PathBuf> {
    let args: Vec<String> = std::env::args().skip(1).collect();
    args.windows(2).filter(|pair| pair[0] == "--file").map(|pair| PathBuf::from(&pair[1])).collect()
}

impl AppState {
    /// Setup: files beside the program are used without asking for them.
    pub fn look_beside(&self) {
        let Ok(exe) = std::env::current_exe() else {
            return;
        };
        let found = filepacks::beside(&exe);
        if !found.is_empty() {
            let (message, error) = match self.remember(&found) {
                Ok(message) => (message, false),
                Err(message) => (message, true),
            };
            self.set_message(message, error);
        }
    }

    /// Setup: remember the files for the installed launcher.
    fn remember(&self, paths: &[PathBuf]) -> Result<String, String> {
        let mut problem = None;
        let mut inner = self.inner.lock().unwrap();
        for path in paths {
            match filepacks::open_pack(path) {
                Ok(pack) => inner.files.add(pack),
                Err(error) => problem = Some(xlqy_launcher_core::error::zh_message(&error)),
            }
        }
        match problem {
            Some(message) => Err(message),
            None => Ok(format!("将从文件安装：{}。点“安装”开始。", inner.files.list())),
        }
    }

    pub fn file_arguments(&self) -> Vec<String> {
        let inner = self.inner.lock().unwrap();
        let paths = inner.files.packs.iter().map(|pack| pack.path.display().to_string());
        paths.flat_map(|path| ["--file".to_owned(), path]).collect()
    }

    /// Stop what is running (a download that the files make needless, the
    /// update check) and run `job` instead.
    fn take_over(self: &Arc<Self>, job: impl FnOnce(&Arc<AppState>) -> anyhow::Result<String> + Send + 'static) -> Result<(), String> {
        if self.inner.lock().unwrap().launching {
            return Err("正在执行其他操作，请稍候。".into());
        }
        let me = Arc::clone(self);
        std::thread::spawn(move || {
            let mut told = false;
            while me.inner.lock().unwrap().busy {
                if !told {
                    me.set_message("正在停下现在的操作……", false);
                    told = true;
                }
                for progress in [&me.progress, &me.update_progress] {
                    progress.cancel.store(true, Ordering::Relaxed);
                }
                std::thread::sleep(Duration::from_millis(100));
            }
            if let Err(message) = me.spawn(job) {
                me.set_message(message, true);
            }
        });
        Ok(())
    }

    pub fn install_from(self: &Arc<Self>, paths: Vec<PathBuf>) -> Result<(), String> {
        self.take_over(move |me| {
            me.set_message("正在查看文件……", false);
            for path in &paths {
                let pack = filepacks::open_pack(path)?;
                me.inner.lock().unwrap().files.add(pack);
            }
            look(me)
        })
    }
}

fn look(me: &Arc<AppState>) -> anyhow::Result<String> {
    let cfg = me.config()?;
    let packs = me.inner.lock().unwrap().files.packs.clone();
    let prepared = filepacks::prepare(&cfg, &packs, &DefaultTransport::new(), &me.progress).inspect_err(|error| {
        if kind_of(error) == Kind::PackFile {
            // A bad file must not be tried again with the next one.
            me.inner.lock().unwrap().files.packs.retain(|pack| !pack.info.kind.has_release());
        }
    })?;
    if prepared.missing_bytes == 0 {
        return install(me, &prepared);
    }
    let version = prepared.release.manifest.version.clone();
    let missing = megabytes(prepared.missing_bytes);
    me.inner.lock().unwrap().files.waiting = Some(prepared);
    Ok(format!("安装 {version} 还缺 {missing} MB，所选的文件里没有。"))
}

fn install(me: &Arc<AppState>, prepared: &Prepared) -> anyhow::Result<String> {
    let cfg = me.config()?;
    let packs = me.inner.lock().unwrap().files.packs.clone();
    let version = &prepared.release.manifest.version;
    let transport = DefaultTransport::new();
    let result = match prepared.step {
        Step::Nothing => {
            let installed = prepared.installed.as_ref().map_or("", |i| i.version.as_str());
            Ok(format!("所选的文件是 {version}，已经装好的 {installed} 更新。什么都没有改动。"))
        }
        Step::Check => {
            me.set_message(format!("已经装好的就是 {version}，正在检查文件……"), false);
            filepacks::check_installed(&cfg, &packs, &transport, &me.progress).map(|r| match r.bad.len() {
                0 => format!("已经装好的就是 {version}，文件全部完好，不需要再装。"),
                _ => format!("已经装好的就是 {version}，修复了 {} 个损坏或缺失的文件。", r.repaired),
            })
        }
        Step::Install => {
            me.set_message(format!("正在从文件安装 {version}……"), false);
            filepacks::install_prepared(&cfg, &packs, prepared, &transport, &me.progress).map(|r| {
                format!(
                    "安装完成：{version}（从文件读取 {} MB，下载 {} MB）。",
                    megabytes(r.bytes_seeded),
                    megabytes(r.bytes_fetched)
                )
            })
        }
    };
    let mut inner = me.inner.lock().unwrap();
    match &result {
        Ok(_) => {
            inner.files = Chosen::default();
            if prepared.step != Step::Nothing {
                inner.available = Some((version.clone(), prepared.release.manifest.build_seq));
            }
        }
        // The damaged file is named in the message; all are to be picked again.
        Err(error) if kind_of(error) == Kind::PackFile => inner.files = Chosen::default(),
        Err(_) => {}
    }
    result
}

/// 选择文件…: the paths, none when the player closed the picker.
#[tauri::command]
pub async fn pick_files(app: tauri::AppHandle, st: State<'_, Arc<AppState>>) -> Result<Vec<String>, String> {
    use tauri_plugin_dialog::DialogExt;
    let locale = st.locale();
    let t = |text| xlqy_launcher_core::i18n::t(&locale, text).to_owned();
    let dialog = app
        .dialog()
        .file()
        .set_title(t("选择素材包、程序或更新文件"))
        .add_filter(t("仙侣奇缘3 安装文件"), &[xlqy_launcher_core::dist::filepack::EXTENSION]);
    let picked = dialog.blocking_pick_files().unwrap_or_default();
    picked
        .into_iter()
        .map(|file| file.into_path().map(|path| path.display().to_string()).map_err(|e| format!("无法读取所选文件：{e}")))
        .collect()
}

#[tauri::command]
pub fn install_files(st: State<'_, Arc<AppState>>, paths: Vec<String>) -> Result<(), String> {
    let paths: Vec<PathBuf> = paths.into_iter().map(PathBuf::from).collect();
    if st.mode == Mode::Setup {
        let message = st.remember(&paths)?;
        st.set_message(message, false);
        return Ok(());
    }
    st.install_from(paths)
}

/// The player's answer: download what the files lack (`true`), or not now.
#[tauri::command]
pub fn answer_files(st: State<'_, Arc<AppState>>, download: bool) -> Result<(), String> {
    let waiting = st.inner.lock().unwrap().files.waiting.take();
    match waiting.filter(|_| download) {
        Some(prepared) => st.spawn(move |me| install(me, &prepared)),
        None => Ok(()),
    }
}
