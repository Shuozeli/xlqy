use xlqy_core::{chat_route, chat_window_label, ChatRoute, WorldSnapshot};

const CHAT_LINES: usize = 40;

// Preserve one index per raw row for unseen badges, repeated messages and
// the expandable details. Only display summaries may replace gain runs.
pub(super) fn project(world: &WorldSnapshot) -> (Vec<String>, Vec<u8>, Vec<String>) {
    use xlqy_core::chat_window::{gain_feed, SystemFilterPreset};

    let rows: Vec<_> = world
        .chat_log
        .iter()
        .rev()
        .filter(|line| chat_route(line.channel).is_some())
        .take(CHAT_LINES)
        .collect();
    let mut lines = Vec::with_capacity(rows.len());
    let mut kinds = Vec::with_capacity(rows.len());
    let mut summaries = vec![String::new(); rows.len()];
    for line in rows.iter().rev() {
        let (label, kind) = match chat_route(line.channel) {
            Some(ChatRoute::ChatWindow) => {
                let kind = if line.channel != xlqy_core::chat_channel::PRIVATE {
                    0
                } else if line.from == world.char.name {
                    3
                } else {
                    2
                };
                (chat_window_label(line, &world.char.name), kind)
            }
            Some(ChatRoute::SystemLog) => {
                let kind = if SystemFilterPreset::Compact.hides(line.kind()) {
                    5
                } else if SystemFilterPreset::Important.hides(line.kind()) {
                    4
                } else {
                    1
                };
                (xlqy_core::tr!("【系】{}", line.text), kind)
            }
            Some(ChatRoute::GmBanner) => (format!("【GM】{}", line.text), 1),
            None => unreachable!("filtered above"),
        };
        lines.push(label);
        kinds.push(kind);
    }
    let mut end = rows.len();
    for (line, count) in gain_feed(rows.into_iter()) {
        if count > 1 || xlqy_core::chat_window::is_mergeable_gain(&line) {
            kinds[end - 1] = 7;
        }
        if count > 1 {
            summaries[end - 1] = xlqy_core::tr!("【系】{}", line.text);
            kinds[end - count..end - 1].fill(6);
        }
        end -= count;
    }
    (lines, kinds, summaries)
}
