use std::{env, fs, process};

use xlqy_core::{AssetFallback, AssetLoadState};
use xlqy_testkit::{
    always, effect, ComponentTrace, ContractSet, EffectTrace, EvaluationResult, SemanticFrame,
};

const SCENARIO: &str = "combat/cast-skill-frame-selection";

#[derive(Clone)]
struct TransportFrame {
    logical_ms: u64,
    render_frame: u64,
    effect: EffectTrace,
}

fn parse_asset_state(value: &str) -> AssetLoadState {
    match value {
        "not_requested" => AssetLoadState::NotRequested,
        "pending" => AssetLoadState::Pending,
        "ready" => AssetLoadState::Ready,
        "failed" => AssetLoadState::Failed,
        other => panic!("unknown asset state: {other}"),
    }
}

fn parse_fallback(value: &str) -> Option<AssetFallback> {
    match value {
        "-" => None,
        "asset_pending_use_frame_zero" => Some(AssetFallback::PendingUseFrameZero),
        "asset_failed_use_frame_zero" => Some(AssetFallback::FailedUseFrameZero),
        "asset_pending_no_frame" => Some(AssetFallback::PendingNoFrame),
        "asset_failed_no_frame" => Some(AssetFallback::FailedNoFrame),
        other => panic!("unknown fallback: {other}"),
    }
}

fn parse_transport(source: &str) -> Vec<TransportFrame> {
    source
        .lines()
        .filter(|line| !line.is_empty() && !line.starts_with('#'))
        .map(|line| {
            let fields = line.split('\t').collect::<Vec<_>>();
            assert_eq!(fields.len(), 10, "invalid browser trace row: {line}");
            TransportFrame {
                logical_ms: fields[0].parse().unwrap(),
                render_frame: fields[1].parse().unwrap(),
                effect: EffectTrace {
                    cast_id: "legacy-phase-3".into(),
                    skill_id: fields[2].into(),
                    geometry_phase: 0,
                    stage: xlqy_core::SkillVisualStage::Explode,
                    playback: xlqy_core::SkillVisualPlayback::Once,
                    phase_ms: fields[3].parse().unwrap(),
                    frame_ms: fields[4].parse().unwrap(),
                    frame_count: fields[5].parse().unwrap(),
                    requested_frame: fields[6].parse().unwrap(),
                    displayed_frame: (fields[7] != "-").then(|| fields[7].parse().unwrap()),
                    requested_asset_state: parse_asset_state(fields[8]),
                    fallback: parse_fallback(fields[9]),
                },
            }
        })
        .collect()
}

fn typed_frames(input: &[TransportFrame]) -> Vec<SemanticFrame> {
    input
        .iter()
        .map(|frame| {
            SemanticFrame::new(
                SCENARIO,
                xlqy_testkit::logical_time_ms(frame.logical_ms),
                frame.render_frame,
            )
            .with_component(
                ComponentTrace::effect(true, frame.effect.clone())
                    .expect("browser effect identity must be valid"),
            )
        })
        .collect()
}

fn contracts(skill_id: &str) -> ContractSet {
    let fields = effect(skill_id).expect("skill identity must be valid");
    ContractSet::new(SCENARIO)
        .expect(always(), fields.phase_ms().monotonic())
        .expect(always(), fields.selection_matches_clip_time().eq(true))
        .expect(always(), fields.resolution_matches_policy().eq(true))
}

fn print_first_diff(result: &EvaluationResult) {
    if let Some(diff) = result.first_diff() {
        println!(
            "first_diff_logical_ms={}",
            diff.logical_time
                .map_or_else(|| "-".into(), |time| time.as_millis().to_string())
        );
        println!("first_diff_layer={:?}", diff.layer);
        println!("first_diff_path={}", diff.path.as_str());
        println!("first_diff_expected={}", diff.expected);
        println!("first_diff_actual={}", diff.actual);
        println!("first_diff_kind={:?}", diff.kind);
    }
}

fn main() {
    let input_path = env::args()
        .nth(1)
        .expect("usage: evaluate_cast_skill TRACE.tsv");
    let input = parse_transport(&fs::read_to_string(input_path).expect("read browser trace"));
    assert!(!input.is_empty(), "browser trace must not be empty");
    let skill_id = input[0].effect.skill_id.clone();
    let passing = contracts(&skill_id).evaluate(&typed_frames(&input));

    // Deterministic negative control: a painter must not claim it displayed a
    // one-shot image while the corresponding loader state is still Pending.
    let mut invalid = input.clone();
    invalid[0].effect.requested_asset_state = AssetLoadState::Pending;
    invalid[0].effect.displayed_frame = Some(invalid[0].effect.requested_frame);
    invalid[0].effect.fallback = None;
    let deliberate = contracts(&skill_id).evaluate(&typed_frames(&invalid));
    let deliberate_detected = !deliberate.passed();

    println!("scenario_id={SCENARIO}");
    println!("frame_count={}", passing.frame_count);
    println!("contract_count={}", passing.contract_count);
    println!("passed={}", passing.passed());
    println!("deliberate_pending_failure_detected={deliberate_detected}");
    print_first_diff(&deliberate);
    if !passing.passed() || !deliberate_detected {
        process::exit(2);
    }
}
