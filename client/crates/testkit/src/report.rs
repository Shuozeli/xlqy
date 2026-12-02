//! Human-readable reports generated from structured semantic results.

use crate::{EvaluationResult, SemanticDiff};

/// Renders a self-contained first-difference HTML report.
pub fn render_first_difference_html(
    title: &str,
    passing: &EvaluationResult,
    failing: &EvaluationResult,
) -> String {
    let first = failing.first_diff();
    let rows = failing
        .diffs
        .iter()
        .map(render_diff_row)
        .collect::<Vec<_>>()
        .join("\n");
    let first_detail = first.map_or_else(
        || "<p class=pass>No semantic difference.</p>".into(),
        |diff| {
            let provenance = diff.provenance.map_or_else(
                || "n/a".into(),
                |value| {
                    format!(
                        "snapshot={:?}, server-event={:?}, client-apply={}, view={}",
                        value.server_snapshot_revision,
                        value.server_event_sequence,
                        value.client_apply_sequence,
                        value.view_revision,
                    )
                },
            );
            format!(
                "<dl><dt>time</dt><dd>{}</dd><dt>component</dt><dd>{}</dd><dt>layer</dt><dd>{:?}</dd><dt>path</dt><dd>{}</dd><dt>expected</dt><dd>{}</dd><dt>actual</dt><dd>{}</dd><dt>kind</dt><dd>{:?}</dd><dt>provenance</dt><dd>{}</dd></dl>",
                diff.logical_time
                    .map_or_else(|| "n/a".into(), |time| time.to_string()),
                diff.component_id.as_ref().map_or("n/a", |id| id.as_str()),
                diff.layer,
                escape(diff.path.as_str()),
                escape(&diff.expected),
                escape(&diff.actual),
                diff.kind,
                escape(&provenance),
            )
        },
    );
    format!(
        "<!doctype html><html lang=zh-CN><meta charset=utf-8><meta name=viewport content=\"width=device-width,initial-scale=1\"><title>{title}</title><style>{STYLE}</style><h1>{title}</h1><p class=gate><strong>Phase 2 Review Gate:</strong> typed trace 与 diff engine 已完成；未接入 production renderer。</p><section class=summary><article><h2>Passing trace</h2><strong class=pass>{}</strong><p>{} frames · {} contracts · {} diffs</p></article><article><h2>Deliberate failing trace</h2><strong class=fail>{}</strong><p>{} frames · {} contracts · {} diffs</p></article></section><h2>First difference</h2>{first_detail}<h2>All structured differences</h2><table><thead><tr><th>time</th><th>component</th><th>layer</th><th>path</th><th>expected</th><th>actual</th><th>kind</th></tr></thead><tbody>{rows}</tbody></table><h2>Scope boundary</h2><p>No browser, screenshot, server, storage, animation selector, or production runtime was used. These are deterministic in-memory semantic frames.</p></html>",
        if passing.passed() { "PASS" } else { "FAIL" },
        passing.frame_count,
        passing.contract_count,
        passing.diffs.len(),
        if failing.passed() {
            "PASS"
        } else {
            "EXPECTED FAIL"
        },
        failing.frame_count,
        failing.contract_count,
        failing.diffs.len(),
        title = escape(title),
    )
}

fn render_diff_row(diff: &SemanticDiff) -> String {
    format!(
        "<tr><td>{}</td><td>{}</td><td>{:?}</td><td>{}</td><td>{}</td><td>{}</td><td>{:?}</td></tr>",
        diff.logical_time
            .map_or_else(|| "n/a".into(), |time| time.to_string()),
        diff.component_id.as_ref().map_or("n/a", |id| id.as_str()),
        diff.layer,
        escape(diff.path.as_str()),
        escape(&diff.expected),
        escape(&diff.actual),
        diff.kind,
    )
}

fn escape(value: &str) -> String {
    value
        .replace('&', "&amp;")
        .replace('<', "&lt;")
        .replace('>', "&gt;")
        .replace('"', "&quot;")
}

const STYLE: &str = r#"
:root{color-scheme:dark}body{max-width:1120px;margin:32px auto;padding:0 20px 60px;background:#0d1117;color:#e6edf3;font:15px/1.55 system-ui,sans-serif}.gate{padding:12px 14px;border:1px solid #d29922;border-radius:8px;background:#2b230b}.summary{display:grid;grid-template-columns:1fr 1fr;gap:14px}.summary article,dl{padding:14px;border:1px solid #30363d;border-radius:8px;background:#161b22}.pass{color:#3fb950}.fail{color:#f85149}table{width:100%;border-collapse:collapse}th,td{padding:8px;border:1px solid #30363d;text-align:left}th{background:#161b22}dt{color:#8b949e}dd{margin:0 0 8px;font-family:ui-monospace,monospace}@media(max-width:700px){.summary{grid-template-columns:1fr}}
"#;

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{
        always, logical_time_ms, player, AnimationTrace, ComponentTrace, ContractSet, PlayerAction,
        PlayerTrace, SemanticFrame,
    };

    #[test]
    fn html_report_leads_with_the_first_structured_difference_and_escapes_values() {
        let frame = SemanticFrame::new("report/test", logical_time_ms(0), 1).with_component(
            ComponentTrace::local_player(
                true,
                PlayerTrace {
                    world_x: 0,
                    world_y: 0,
                    action: PlayerAction::Named("<bad>".into()),
                    animation: Some(AnimationTrace {
                        requested_frame: 0,
                        displayed_frame: Some(0),
                    }),
                },
            ),
        );
        let passing = ContractSet::new("report/test")
            .expect(always(), player().visible().eq(true))
            .evaluate(std::slice::from_ref(&frame));
        let failing = ContractSet::new("report/test")
            .expect(always(), player().action().eq(PlayerAction::Run))
            .evaluate(&[frame]);
        let html = render_first_difference_html("Trace <Review>", &passing, &failing);
        assert!(html.contains("Trace &lt;Review&gt;"));
        assert!(html.contains("world/player/self.animation.action"));
        assert!(html.contains("&lt;bad&gt;"));
        assert!(html.contains("EXPECTED FAIL"));
        assert!(html.contains("client-apply=0"));
    }
}
