//! Ranking, player log and settings.

use std::hash::Hash;

use serde_json::{json, Value};

use super::{
    cache::SectionCache,
    delta::{hash_of, put_if_changed, Delta},
    text::strip_color_tags,
    Input,
};
use crate::{ui, Walker};

/// Ranking, player log and settings.
pub(super) fn update_settings(cache: &mut SectionCache, delta: &mut Delta, input: &Input) {
    let world = input.world;
    let model = input.model;
    let walker = input.walker;
    let ranking_fp = hash_of(|h| {
        (model.ranking.selected as u8).hash(h);
        let v = model.ranking.view();
        v.loading.hash(h);
        v.selected_row.hash(h);
        v.rows.len().hash(h);
        for row in &v.rows {
            row.cells.hash(h);
        }
    });
    put_if_changed(
        &mut cache.full,
        delta,
        &mut cache.ranking_fp,
        ranking_fp,
        "ranking",
        || project_ranking(model),
    );

    let log_fp = hash_of(|h| {
        let log = model.player_log.log();
        log.filter().wire_value().hash(h);
        (log.loading(), log.has_more()).hash(h);
        let entries = log.entries();
        entries.len().hash(h);
        (
            entries.first().map(|e| e.seq),
            entries.last().map(|e| e.seq),
        )
            .hash(h);
    });
    put_if_changed(
        &mut cache.full,
        delta,
        &mut cache.log_fp,
        log_fp,
        "playerLog",
        || project_player_log(model),
    );

    let settings_fp = hash_of(|h| {
        world.char.pk_mode.hash(h);
        ((walker.view.zoom() * 100.0).round() as i32).hash(h);
        xlqy_core::i18n::ui_locale().code().hash(h);
        format!("{:?}", model.settings.ui_scale).hash(h);
        model.settings.frame_cap.fps().hash(h);
        model.system_options.hash(h);
    });
    put_if_changed(
        &mut cache.full,
        delta,
        &mut cache.settings_fp,
        settings_fp,
        "settings",
        || project_settings(model, world, walker),
    );
}

fn project_ranking(model: &ui::UiModel) -> Value {
    let view = model.ranking.view();
    json!({
        "category": model.ranking.selected as u8,
        "loading": view.loading,
        "columns": view.columns,
        "selected": view.selected_row,
        "rows": view.rows.iter().map(|r| &r.cells).collect::<Vec<_>>(),
    })
}

/// Every entry read so far: the phone scrolls a long list itself, the desktop
/// window's ten visible rows mean nothing here.
fn project_player_log(model: &ui::UiModel) -> Value {
    let log = model.player_log.log();
    json!({
        "filter": log.filter().wire_value(),
        "loading": log.loading(),
        "hasMore": log.has_more(),
        "rows": log.entries().iter().map(|entry| json!({
            "seq": entry.seq,
            "time": xlqy_core::player_log::log_time_text(entry.at_unix_ms),
            "cat": entry.category.label(),
            "text": strip_color_tags(&entry.text),
        })).collect::<Vec<_>>(),
    })
}

fn project_settings(model: &ui::UiModel, world: &ui::WorldSnapshot, walker: &Walker) -> Value {
    let zoom_pct = (walker.view.zoom() * 100.0).round() as i32;
    json!({
        "pkMode": world.char.pk_mode,
        "zoomPct": zoom_pct,
        "locale": xlqy_core::i18n::ui_locale().code(),
        "uiScale": model.settings.ui_scale.percent(),
        "uiScales": crate::phone_settings::ui_scales(),
        "frameCap": model.settings.frame_cap.fps(),
        "look": crate::phone_settings::look(model),
        "options": crate::phone_settings::option_rows(model),
    })
}
