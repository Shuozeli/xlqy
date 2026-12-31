//! Server synchronization and the save handshake.

use super::AssistantConfigEditor;
use crate::AssistantConfigState;

impl AssistantConfigEditor {
    pub fn saved_bindings_ready(&self) -> bool {
        self.config_version == xlqy_core::assistant::CONFIG_SCHEMA_VERSION
            && self.saved_filters_ready()
            && self
                .saved
                .attack_skills
                .iter()
                .chain(&self.saved.support_skills)
                .all(|slot| {
                    slot.skill_id.is_empty()
                        && match slot.quick_slot {
                            Some(index) => index < 10,
                            None => slot.disabled,
                        }
                })
    }

    /// Begin an authoritative pull from the server (sent when opening or
    /// reloading the Assistant window). Discards any unapplied local draft so
    /// the server always remains the single source of truth.
    pub fn begin_sync(&mut self) {
        self.draft = self.saved.clone();
        self.base_revision = self.server_revision;
        self.dirty = false;
        self.saving = false;
        self.syncing = true;
        self.conflict = false;
        self.pending_request_id = None;
        self.filter_popup = None;
        self.skill_picker = None;
        self.feedback = xlqy_core::tr!("正在同步服务端配置…").to_string();
    }

    /// Clear `syncing` if a pull cannot be sent (e.g. disconnected).
    pub fn cancel_sync(&mut self, feedback: &str) {
        self.syncing = false;
        self.feedback = feedback.to_string();
    }

    pub fn apply_server(
        &mut self,
        config_version: u32,
        revision: u64,
        config: AssistantConfigState,
    ) {
        // Explicit server pull (window open / reload): unconditionally adopt
        // the server's authoritative configuration and clear any stale state.
        if self.syncing {
            self.initialized = true;
            self.config_version = config_version;
            self.server_revision = revision;
            self.base_revision = revision;
            self.saved = config.clone();
            self.draft = config;
            self.dirty = false;
            self.saving = false;
            self.syncing = false;
            self.conflict = false;
            self.pending_request_id = None;
            self.filter_popup = None;
            self.skill_picker = None;
            self.session_life_display = Some(self.saved.show_life);
            self.feedback.clear();
            return;
        }
        // Applying unchanged settings still sends a real save. An old snapshot
        // of the same value is not that save's acknowledgement.
        if self.saving && revision <= self.base_revision {
            return;
        }
        let acknowledged_draft = self.saving && config == self.draft;
        if !self.initialized {
            self.session_life_display = Some(config.show_life);
        }
        self.initialized = true;
        self.config_version = config_version;
        self.server_revision = revision;
        self.saved = config.clone();
        if (!self.dirty && !self.saving) || acknowledged_draft {
            self.draft = config;
            self.base_revision = revision;
            self.dirty = false;
            self.saving = false;
            self.conflict = false;
            self.pending_request_id = None;
            self.filter_popup = None;
            self.skill_picker = None;
            self.feedback = if acknowledged_draft {
                xlqy_core::tr!(fmt "已保存为配置版本 {revision}")
            } else {
                String::new()
            };
        } else if revision != self.base_revision {
            self.saving = false;
            self.pending_request_id = None;
            self.conflict = true;
            self.feedback = xlqy_core::tr!("其他设备已更新配置，请重新载入后再编辑").to_string();
        }
    }

    pub fn begin_save(&mut self, request_id: u64) -> Result<(), &'static str> {
        if self.syncing {
            return Err(xlqy_core::tr!("正在同步服务端配置…"));
        }
        if self.saving {
            return Err(xlqy_core::tr!("正在等待服务端确认"));
        }
        if let Some(error) = self.validation_error() {
            return Err(error);
        }
        self.saving = true;
        self.feedback = xlqy_core::tr!("正在等待服务端确认").to_string();
        self.pending_request_id = Some(request_id);
        Ok(())
    }

    pub fn apply_control_result(&mut self, request_id: u64, kind: u8, reason: &str) {
        if self.pending_request_id != Some(request_id) {
            return;
        }
        if kind == 0 {
            self.feedback = xlqy_core::tr!("服务端已接受，等待配置广播").to_string();
            return;
        }
        self.saving = false;
        self.pending_request_id = None;
        self.conflict = kind == 1;
        self.feedback = match reason {
            "stale-revision" | "stale-runtime-revision" => {
                xlqy_core::tr!("配置版本已变化，请重新载入后再编辑").to_string()
            }
            "invalid-config" => xlqy_core::tr!("服务端拒绝了无效配置").to_string(),
            "legacy-target-filter-requires-review" => {
                xlqy_core::tr!("旧过滤规则已保留，但不能等价转换为原版名单；请先处理旧规则").to_string()
            }
            "invalid-source-name-filter" => {
                xlqy_core::tr!("名称过滤配置无效：不能混用旧高级规则或包含无效字符").to_string()
            }
            "unsupported-config-version" => xlqy_core::tr!("客户端配置格式与服务端不兼容").to_string(),
            _ if reason.is_empty() => xlqy_core::tr!("配置保存失败").to_string(),
            _ => xlqy_core::tr!(fmt "配置保存失败：{reason}"),
        };
    }

    pub fn revert(&mut self) {
        self.draft = self.saved.clone();
        self.base_revision = self.server_revision;
        self.dirty = false;
        self.saving = false;
        self.syncing = false;
        self.conflict = false;
        self.pending_request_id = None;
        self.filter_popup = None;
        self.skill_picker = None;
        self.feedback = xlqy_core::tr!("已重新载入服务端配置").to_string();
    }

    /// Every editable page shares one lock. While a save or open-pull sync
    /// waits for the server's authoritative reply, editing is paused so the
    /// user never mutates stale local state.
    pub fn editable(&self) -> bool {
        self.initialized && !self.conflict && !self.saving && !self.syncing
    }

    /// Original Init runs GetFromIniFile then ApplyToIniFile, so the stored
    /// 生命显示 value drives `GpOption->m_DrawLifeNum` once per session. The
    /// first server configuration of a session yields that value exactly once.
    pub fn take_session_life_display(&mut self) -> Option<bool> {
        self.session_life_display.take()
    }

    pub(super) fn mark_dirty(&mut self) {
        self.dirty = self.draft != self.saved;
        self.saving = false;
        self.pending_request_id = None;
        if !self.conflict {
            self.feedback.clear();
        }
    }
}
