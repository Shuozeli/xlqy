use std::{env, fs, path::PathBuf};

use xlqy_testkit::{
    always, at_time, logical_time_ms, player, provenance, render_first_difference_html,
    AnimationTrace, ComponentTrace, ContractSet, PlayerAction, PlayerTrace, SemanticFrame,
    StateProvenance,
};

fn trace() -> Vec<SemanticFrame> {
    [(0, 0, 0, 10), (80, 1, 1, 11), (160, 2, 0, 9)]
        .into_iter()
        .enumerate()
        .map(|(index, (time, requested, displayed, apply_sequence))| {
            SemanticFrame::new(
                "movement/run-frame-selection",
                logical_time_ms(time),
                index as u64 + 1,
            )
            .with_provenance(StateProvenance {
                server_snapshot_revision: Some(40 + index as u64),
                server_event_sequence: Some(90 + index as u64),
                client_apply_sequence: apply_sequence,
                view_revision: 20 + index as u64,
            })
            .with_component(ComponentTrace::local_player(
                true,
                PlayerTrace {
                    world_x: 1_000 + time as i64,
                    world_y: 750,
                    action: PlayerAction::Run,
                    animation: Some(AnimationTrace {
                        requested_frame: requested,
                        displayed_frame: Some(displayed),
                    }),
                },
            ))
        })
        .collect()
}

fn main() {
    let frames = trace();
    let passing = ContractSet::new("movement/run-frame-selection")
        .expect(always(), player().action().eq(PlayerAction::Run))
        .expect(
            at_time(logical_time_ms(160)),
            player().requested_frame().eq(2),
        )
        .expect(always(), provenance().view_revision().monotonic())
        .evaluate(&frames);
    let failing = ContractSet::new("movement/run-frame-selection")
        .expect(
            at_time(logical_time_ms(160)),
            player().displayed_frame().eq(2),
        )
        .expect(always(), provenance().client_apply_sequence().monotonic())
        .evaluate(&frames);

    assert!(passing.passed());
    assert!(!failing.passed());
    let output = env::var_os("XLQY_PHASE2_REVIEW_OUTPUT")
        .map(PathBuf::from)
        .unwrap_or_else(|| PathBuf::from("test/artifacts/semantic-test-phase-2"));
    fs::create_dir_all(&output).expect("create Phase 2 review directory");
    fs::write(
        output.join("index.html"),
        render_first_difference_html("XLQY Semantic Test DSL · Phase 2", &passing, &failing),
    )
    .expect("write Phase 2 first-difference report");
    println!("Phase 2 review: {}", output.join("index.html").display());
}
