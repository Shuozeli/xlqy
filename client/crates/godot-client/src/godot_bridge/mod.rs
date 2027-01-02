//! The node the screens talk to.

use serde_json::Value;

mod drawing;
mod hud;
mod render_report;
mod resources;
mod sound;

#[cfg(test)]
pub(crate) use resources::unmultiply;

use std::{
    path::PathBuf,
    sync::{atomic::Ordering, Arc},
    time::{Duration, Instant},
};

use godot::{
    builtin::GString,
    classes::{INode, Node, Os},
    prelude::*,
};
use serde::Deserialize;

use crate::{
    apk_pack, audio,
    bridge_queue::{
        enqueue_mobile_cmd, ACTIVE_SHEET, BACK_REQUESTED, CLOSE_REQUESTED, FULL_SNAPSHOT_JSON,
        LAST_DELTA_JSON, SNAPSHOT_REV,
    },
    e2e_rpc, error_report, frame_cost,
    game_core::GameCore,
    logic_update, mobile_bridge, net, offline, phone_settings,
    runtime::{self},
    save_before_quit, tex_cache, version_gate,
};

/// What the build wrote into the app (`xlqy-update.cfg`), in its JSON form.
#[derive(Default, Deserialize)]
#[serde(default, rename_all = "camelCase")]
struct AppConfig {
    bundled_release: Option<String>,
    release: Option<String>,
    ws_url: Option<String>,
}

#[derive(GodotClass)]
#[class(base = Node)]
pub struct XlqyBridge {
    pub(super) base: Base<Node>,
    pub(super) core: GameCore,
    pub(super) store: Option<Arc<apk_pack::NativeAssetStore>>,
    pub(super) tex_cache: Option<tex_cache::GodotTextureCache>,
    pub(super) audio_cache: audio::GodotAudioCache,
}

#[godot_api]
impl INode for XlqyBridge {
    fn init(base: Base<Node>) -> Self {
        Self {
            base,
            core: GameCore::default(),
            store: None,
            tex_cache: None,
            audio_cache: audio::GodotAudioCache::default(),
        }
    }

    fn exit_tree(&mut self) {
        // Main.gd calls this before quitting; a tree torn down any other
        // way still saves the 单机版.
        self.prepare_quit();
    }

    fn ready(&mut self) {
        let mut apk_path: Option<PathBuf> = None;
        let mut files_dir: Option<PathBuf> = None;
        let mut local_assets_dir: Option<PathBuf> = None;
        let mut ws_url = std::env::var("XLQY_WS_URL").unwrap_or_default();
        let mut probe_version: Option<u32> = None;
        let mut force_outdated = false;
        let mut e2e_port: Option<u16> = None;
        let mut app_package = String::new();

        let os = Os::singleton();
        let mut all_args = Vec::new();
        for a in os.get_cmdline_args().as_slice() {
            all_args.push(a.to_string());
        }
        for a in os.get_cmdline_user_args().as_slice() {
            all_args.push(a.to_string());
        }

        for arg in &all_args {
            if let Some(v) = arg.strip_prefix("--xlqy-apk-path=") {
                if !v.is_empty() {
                    apk_path = Some(PathBuf::from(v));
                }
            } else if let Some(v) = arg.strip_prefix("--xlqy-files-dir=") {
                if !v.is_empty() {
                    files_dir = Some(PathBuf::from(v));
                }
            } else if let Some(v) = arg.strip_prefix("--xlqy-assets-dir=") {
                if !v.is_empty() {
                    local_assets_dir = Some(PathBuf::from(v));
                }
            } else if let Some(v) = arg.strip_prefix("--xlqy-ws=") {
                if !v.is_empty() {
                    ws_url = v.to_owned();
                }
            } else if let Some(v) = arg.strip_prefix("--xlqy-probe-version=") {
                probe_version = v.parse::<u32>().ok();
            } else if arg == "--xlqy-force-outdated=1" {
                force_outdated = true;
            } else if let Some(v) = arg.strip_prefix("--xlqy-e2e-port=") {
                e2e_port = v.parse::<u16>().ok();
            } else if let Some(v) = arg.strip_prefix("--xlqy-package=") {
                app_package = v.to_owned();
            }
        }

        // Desktop/macOS local dev fallback for `assets/` if present
        if local_assets_dir.is_none() && apk_path.is_none() {
            let candidate = PathBuf::from("../../assets");
            if candidate.is_dir() {
                local_assets_dir = Some(candidate);
            }
        }

        let mut store = apk_pack::NativeAssetStore::new(
            apk_path.as_deref(),
            local_assets_dir.as_deref(),
        );

        let raw_cfg = store
            .read_apk_meta_file("xlqy-update.cfg")
            .unwrap_or_default();
        logic_update::bridge::start_from_godot(files_dir.as_deref(), &raw_cfg);
        if local_assets_dir.is_none() {
            let seq = logic_update::running_seq();
            if seq > 0 {
                if let Some(dir) = files_dir.as_ref() {
                    let extra = dir
                        .join("logic")
                        .join("versions")
                        .join(seq.to_string())
                        .join("extra-assets");
                    if extra.is_dir() {
                        store.set_local_assets_dir(extra);
                    }
                }
            }
        }
        let store = Arc::new(store);
        let mut kv_release = String::new();
        let mut kv_ws = String::new();
        for line in raw_cfg.lines() {
            let trimmed = line.trim();
            if trimmed.is_empty() || trimmed.starts_with('#') {
                continue;
            }
            if let Some((k, v)) = trimmed.split_once('=') {
                match k.trim() {
                    "release" | "bundledRelease" => kv_release = v.trim().to_owned(),
                    "ws_url" | "wsUrl" => kv_ws = v.trim().to_owned(),
                    _ => {}
                }
            }
        }
        let config: AppConfig = serde_json::from_str(&raw_cfg).unwrap_or_default();

        let bundled_release = if !kv_release.is_empty() {
            kv_release
        } else {
            config
                .bundled_release
                .or(config.release)
                .unwrap_or_else(|| "local-dev".to_owned())
        };

        let effective_ws = if !ws_url.is_empty() {
            ws_url
        } else if !kv_ws.is_empty() {
            kv_ws
        } else {
            config
                .ws_url
                .unwrap_or_else(|| "wss://game.example.com/ws".to_owned())
        };

        version_gate::configure(
            effective_ws.clone(),
            bundled_release,
            probe_version.and_then(|v| u8::try_from(v).ok()),
        );

        net::configure(effective_ws, files_dir.clone(), Arc::clone(&store));
        // Before the first frame: the login page is drawn in this language.
        xlqy_core::i18n::set_ui_locale(phone_settings::remembered_locale(files_dir.as_deref()));
        // 单机版 (docs/mobile-redesign.md §15): the last mode chosen on the
        // login screen. The local server is this build's own, so the
        // version gate does not apply to it.
        let play_mode = offline::load_play_mode(files_dir.as_deref());
        self.core.play_mode = play_mode;
        self.core.files_dir = files_dir.clone();
        self.core.offline_store = Some(Arc::clone(&store));
        self.core.clock = phone_clock(self.core.clock);
        self.core.load_settings();
        let phone = error_report::Phone {
            release: version_gate::current_release(),
            logic: logic_update::running_seq(),
            system: os.get_name().to_string(),
            system_version: os.get_version().to_string(),
            model: os.get_model_name().to_string(),
            started: Instant::now(),
        };
        error_report::start(files_dir.as_deref(), phone, self.core.reports_errors());
        if play_mode == xlqy_app::PlayMode::Offline {
            net::use_offline_preferences(true);
            version_gate::settle_offline();
            self.core.start_offline();
        } else if force_outdated {
            version_gate::mark_outdated("客户端版本已经过期，请更新客户端");
        } else {
            version_gate::start_probe();
        }

        // The E2E control port opens only when a test launch asks for it.
        if let Some(port) = e2e_port {
            e2e_rpc::set_asset_store(Arc::clone(&store));
            e2e_rpc::set_package(app_package);
            e2e_rpc::start(port);
        }

        self.tex_cache = Some(tex_cache::GodotTextureCache::new(Arc::clone(&store)));
        self.store = Some(store);

        // Publish initial frame-0 snapshot immediately so UI & /health are ready
        self.core
            .publish_snapshot(0, mobile_bridge::snapshot::LazyBuild::All);
    }
}

/// This phone's time in its own time zone, asked for once a second.
pub(crate) fn phone_clock(last: xlqy_core::chat_window::Moment) -> xlqy_core::chat_window::Moment {
    let unix = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map_or(0, |elapsed| elapsed.as_secs());
    if unix == last.unix {
        return last;
    }
    let now = godot::classes::Time::singleton().get_datetime_dict_from_system();
    let field = |name: &str| {
        now.get(name)
            .and_then(|value| value.try_to::<i64>().ok())
            .unwrap_or(0)
    };
    xlqy_core::chat_window::Moment {
        unix,
        month: field("month") as u8,
        day: field("day") as u8,
        minute_of_day: (field("hour") * 60 + field("minute")) as u16,
    }
}

#[godot_api]
impl XlqyBridge {
    #[func]
    pub fn tick(&mut self, delta: f32) {
        e2e_rpc::provoke_errors();
        frame_cost::frame_started();
        if let Some(tc) = self.tex_cache.as_mut() {
            frame_cost::timed("uploads", || tc.pump_uploads());
        }
        let core = &mut self.core;
        core.clock = phone_clock(core.clock);
        frame_cost::timed("tick", || core.tick(delta));
    }

    #[func]
    pub fn poll_snapshot_json(&self, last_rev: i64) -> GString {
        let cur = SNAPSHOT_REV.load(Ordering::Acquire) as i64;
        if cur == last_rev {
            return GString::new();
        }
        if last_rev <= 0 || cur.saturating_sub(last_rev) > 1 {
            if let Ok(f_str) =
                serde_json::to_string(&Value::Object(self.core.section_cache.full_for_ui()))
            {
                *FULL_SNAPSHOT_JSON.lock().unwrap() = f_str.clone();
                return GString::from(&f_str);
            }
            return GString::from(&*FULL_SNAPSHOT_JSON.lock().unwrap());
        }
        GString::from(&*LAST_DELTA_JSON.lock().unwrap())
    }

    /// One of `LAZY_SECTIONS`, for the window that is about to read it.
    #[func]
    pub fn section_json(&mut self, name: GString) -> GString {
        GString::from(&self.core.lazy_section(&name.to_string()))
    }

    /// A test measures frame times: no test reports meanwhile ([`frame_cost`]).
    #[func]
    pub fn is_measuring(&self) -> bool {
        frame_cost::recording()
    }

    #[func]
    pub fn note_cost(&self, part: GString, micros: i64) {
        frame_cost::record(
            &part.to_string(),
            micros.clamp(0, i64::from(u32::MAX)) as u32,
        );
    }

    #[func]
    pub fn full_snapshot_json(&self) -> GString {
        GString::from(&*FULL_SNAPSHOT_JSON.lock().unwrap())
    }

    #[func]
    pub fn act(&self, verb: GString, arg: GString, a: i32, b: i32) {
        enqueue_mobile_cmd(verb.to_string(), arg.to_string(), a, b);
    }

    #[func]
    pub fn set_active_sheet(&self, sheet: GString) {
        let sheet = sheet.to_string();
        error_report::note(error_report::Topic::Scene, &format!("page {sheet}"));
        *ACTIVE_SHEET.lock().unwrap() = sheet;
    }

    #[func]
    pub fn is_e2e_active(&self) -> bool {
        e2e_rpc::is_running()
    }

    /// The tutorial of a window and its open tab; empty when it has none.
    #[func]
    pub fn guide_topic(&self, sheet: GString, tab: GString) -> GString {
        let topic = xlqy_core::guide_links::topic_of_sheet(&sheet.to_string(), &tab.to_string());
        topic.map_or("", |topic| topic.id()).into()
    }

    /// What the notice of a tap says that the server has not answered yet;
    /// empty for none.
    #[func]
    pub fn waiting_note(&self) -> GString {
        runtime::latency::answers::note()
            .map_or("", |note| note.text)
            .into()
    }

    /// Every tutorial: id and title in turn.
    #[func]
    pub fn guide_topics(&self) -> PackedStringArray {
        let all = xlqy_core::guide_links::GuideTopic::ALL.into_iter();
        all.flat_map(|topic| [GString::from(topic.id()), GString::from(topic.title())])
            .collect()
    }

    /// The app went to the background (`true`) or came back (`false`); the
    /// socket keeps its link but polls less often while paused.
    #[func]
    pub fn set_app_paused(&mut self, paused: bool) {
        net::set_app_paused(paused);
        error_report::foreground(!paused);
        if paused {
            if let Some(tc) = self.tex_cache.as_mut() {
                tc.reclaim_for_background();
            }
            self.audio_cache.clear();
            // 单机版: the OS may end the process at any time from now on.
            offline::flush(Duration::from_secs(3));
        }
    }

    /// The app is about to quit: close the socket and, in the 单机版, save
    /// every character and stop the local server (blocks up to 15 s).
    #[func]
    pub fn prepare_quit(&self) {
        save_before_quit();
    }

    /// 退出游戏: the server has let the character go, the app may close.
    #[func]
    pub fn consume_close_request(&self) -> bool {
        CLOSE_REQUESTED.swap(false, Ordering::AcqRel)
    }

    #[func]
    pub fn consume_back_request(&self) -> bool {
        BACK_REQUESTED.swap(false, Ordering::AcqRel)
    }
}
