//! 挂机设置 page methods of `WebFacade` (目标过滤, 打坐, 逃跑, 效率保护, 自动聊天).

use wasm_bindgen::prelude::wasm_bindgen;

use super::{GameEvent, WebFacade, WebUiEvent};
use crate::game::{AssistantConfigAction, AssistantPageEdit as Edit};

fn activity(value: u32) -> u8 {
    u8::try_from(value).unwrap_or(u8::MAX)
}

impl WebFacade {
    fn page(&mut self, edit: Edit) {
        self.client
            .dispatch(WebUiEvent::Game(GameEvent::AssistantConfig(
                AssistantConfigAction::Page(edit),
            )));
    }
}

#[wasm_bindgen]
impl WebFacade {
    /// `activity` is `FilterGroupView.activity`.
    pub fn assistant_set_filter_enabled(&mut self, activity_code: u32, enabled: bool) {
        self.page(Edit::FilterEnabled {
            activity: activity(activity_code),
            enabled,
        });
    }

    /// One name per line.
    pub fn assistant_set_filter_lines(&mut self, activity_code: u32, lines: String) {
        self.page(Edit::FilterLines {
            activity: activity(activity_code),
            lines,
        });
    }

    /// `row` indexes `AssistantPagesView.attack_grades`.
    pub fn assistant_set_attack_grade(&mut self, row: u32, attack: bool) {
        self.page(Edit::AttackGrade { row, attack });
    }

    pub fn assistant_select_all_grades(&mut self) {
        self.page(Edit::AllGrades);
    }

    /// 清除此组旧规则 (`LegacyFilterView.activity`).
    pub fn assistant_discard_legacy_filter(&mut self, activity_code: u32) {
        self.page(Edit::DiscardLegacyFilter {
            activity: activity(activity_code),
        });
    }

    /// `row` indexes `AssistantPagesView.meditation`.
    pub fn assistant_set_meditation_row(&mut self, row: u32, enabled: bool, threshold: i32) {
        self.page(Edit::Meditation {
            row,
            enabled,
            threshold,
        });
    }

    /// `row` indexes `AssistantPagesView.escape`.
    pub fn assistant_set_escape_color(&mut self, row: u32, enabled: bool) {
        self.page(Edit::EscapeColor { row, enabled });
    }

    pub fn assistant_set_efficiency(&mut self, enabled: bool, interval_seconds: i32) {
        self.page(Edit::Efficiency {
            enabled,
            interval_seconds,
        });
    }

    /// `channel` indexes `AssistantPagesView.chat_channels`; one line per sentence.
    pub fn assistant_set_chat(
        &mut self,
        enabled: bool,
        channel: u32,
        interval_seconds: u32,
        lines: String,
    ) {
        self.page(Edit::Chat {
            enabled,
            channel: u8::try_from(channel).unwrap_or(u8::MAX),
            interval_seconds,
            lines,
        });
    }
}
