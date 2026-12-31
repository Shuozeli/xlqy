//! Mail and messages to the staff.

use std::hash::Hash;

use serde_json::{json, Value};

use super::{
    cache::SectionCache,
    delta::{hash_of, put_if_changed, Delta},
    Input,
};
use crate::ui;

/// Mail and messages to the staff.
pub(super) fn update_mail(cache: &mut SectionCache, delta: &mut Delta, input: &Input) {
    let ui_rev = input.ui_rev;
    let model = input.model;
    let mailbox_fp = hash_of(|h| {
        ui_rev.hash(h);
        let hud = xlqy_core::mailbox_window::hud_button(model);
        hud.badge.hash(h);
    });
    put_if_changed(
        &mut cache.full,
        delta,
        &mut cache.mailbox_fp,
        mailbox_fp,
        "mailbox",
        || project_mailbox(model),
    );

    let feedback = xlqy_core::feedback::project(model);
    let feedback_fp = hash_of(|h| {
        feedback.draft.hash(h);
        (feedback.sending, feedback.can_send).hash(h);
        feedback.answer.map(|answer| answer as u8).hash(h);
    });
    put_if_changed(
        &mut cache.full,
        delta,
        &mut cache.feedback_fp,
        feedback_fp,
        "feedback",
        || project_feedback(&feedback),
    );
}

fn project_feedback(view: &xlqy_core::feedback::FeedbackView) -> Value {
    json!({
        "draft": view.draft,
        "sending": view.sending,
        "canSend": view.can_send,
        "notice": view.answer.map_or("", |answer| answer.message()),
        "stored": view.answer == Some(xlqy_core::feedback::FeedbackAnswer::Stored),
        "release": crate::version_gate::current_release(),
    })
}

fn project_mailbox(model: &ui::UiModel) -> Value {
    let hud = xlqy_core::mailbox_window::hud_button(model);
    let view = xlqy_core::mailbox_window::project(model);
    json!({
        "badge": hud.badge,
        "page": view.page,
        "pages": view.pages,
        "unclaimed": view.unclaimed,
        "unread": view.unread,
        "notice": view.notice,
        "canClaimAll": view.can_claim_all,
        "canDeleteRead": view.can_delete_read,
        "rows": view.rows.iter().map(|r| json!({
            "id": r.id,
            "title": r.title,
            "time": r.time,
            "unread": r.unread,
            "claimable": r.claimable,
            "selected": r.selected,
        })).collect::<Vec<_>>(),
        "detail": view.detail.map(|d| json!({
            "id": d.id,
            "title": d.title,
            "sender": d.sender,
            "time": d.time,
            "body": d.body,
            "rewards": d.rewards,
            "claimable": d.claimable,
        })),
    })
}
