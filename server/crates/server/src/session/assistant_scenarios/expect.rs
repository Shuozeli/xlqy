//! Assert: match the ordered expectations against the recorded trace and
//! print the whole readable trace when any of them fails.
#![cfg(test)]

use super::{
    driver::{Outcome, Target, TraceEntry, TraceEvent},
    schema::{EventPattern, Expectation, Scenario},
};
use std::fmt::Write as _;
use xlqy3_shared::models::AssistantControlResultKind;

fn target_is(target: Option<&Target>, wanted: Option<&String>) -> bool {
    match wanted {
        None => true,
        Some(wanted) => target.is_some_and(|t| &t.label == wanted || &t.name == wanted),
    }
}

fn matches(pattern: &EventPattern, event: &TraceEvent) -> bool {
    use EventPattern as P;
    use TraceEvent as E;
    match (pattern, event) {
        (
            P::Intent {
                intent,
                target,
                detail,
            },
            E::Intent {
                kind,
                target: actual,
                detail: actual_detail,
            },
        ) => {
            intent == kind
                && target_is(actual.as_ref(), target.as_ref())
                && detail
                    .as_ref()
                    .is_none_or(|detail| actual_detail.contains(detail.as_str()))
        }
        (
            P::ItemGained { item },
            E::ItemDelta {
                item: actual,
                delta,
            },
        ) => *delta > 0 && item.as_ref().is_none_or(|item| item == actual),
        (
            P::ItemConsumed { item },
            E::ItemDelta {
                item: actual,
                delta,
            },
        ) => *delta < 0 && item == actual,
        (P::NpcDied { npc }, E::NpcDied { npc: actual }) => target_is(Some(actual), Some(npc)),
        (P::ResourceFinished { npc }, E::ResourceFinished { npc: actual, .. }) => {
            target_is(Some(actual), npc.as_ref())
        }
        (P::ActionRejected { reason }, E::ActionRejected { reason: actual, .. }) => reason
            .as_ref()
            .is_none_or(|reason| actual.starts_with(reason.as_str())),
        (P::Phase { phase }, E::Phase { phase: actual }) => phase.matches(*actual),
        (P::Stopped { reason }, E::Stopped { reason: actual }) => reason.matches(*actual),
        (P::Chat { contains }, E::Chat { text }) => text.contains(contains.as_str()),
        _ => false,
    }
}

fn label(target: &Option<Target>) -> String {
    match target {
        Some(target) if target.label != target.name => {
            format!(" -> {} ({})", target.label, target.name)
        }
        Some(target) => format!(" -> {}", target.label),
        None => String::new(),
    }
}

pub(super) fn render(entry: &TraceEntry) -> String {
    let text = match &entry.event {
        TraceEvent::Control { kind, reason } => format!("control {kind:?} {reason}"),
        TraceEvent::Intent {
            kind,
            target,
            detail,
        } => {
            format!("intent {kind:?}{} [{detail}]", label(target))
        }
        TraceEvent::ItemDelta { item, delta } => format!("item {item} {delta:+}"),
        TraceEvent::NpcDied { npc } => format!("npc died {}", npc.label),
        TraceEvent::NpcRevived { npc } => format!("npc revived {}", npc.label),
        TraceEvent::NpcMoved {
            npc,
            x,
            y,
            distance,
        } => format!("npc {} now at ({x}, {y}), distance {distance}", npc.label),
        TraceEvent::ResourceFinished { npc, hit, item } => format!(
            "resource finished on {}: {}",
            npc.label,
            if *hit {
                format!("hit {item}")
            } else {
                "miss".into()
            }
        ),
        TraceEvent::ActionRejected {
            kind,
            target,
            reason,
        } => {
            format!("action {kind:?} on {target} rejected: {reason}")
        }
        TraceEvent::Phase { phase } => format!("phase {phase:?}"),
        TraceEvent::Stopped { reason } => format!("stopped {reason:?}"),
        TraceEvent::Chat { text } => format!("chat \"{text}\""),
        TraceEvent::Pools {
            life,
            life_max,
            mana,
            mana_max,
        } => format!("pools life {life}/{life_max} mana {mana}/{mana_max}"),
        TraceEvent::Position { x, y } => format!("at ({x}, {y})"),
    };
    format!("{:>7} ms  {text}", entry.at_ms)
}

fn check_one(
    expectation: &Expectation,
    outcome: &Outcome,
    cursor: &mut usize,
) -> Result<(), String> {
    let trace = &outcome.trace;
    match expectation {
        Expectation::StartRejected { reason } => trace
            .iter()
            .any(|entry| {
                matches!(&entry.event, TraceEvent::Control { kind, reason: actual }
                    if *kind != AssistantControlResultKind::Accepted && actual == reason)
            })
            .then_some(())
            .ok_or_else(|| format!("start was not rejected with {reason}")),
        Expectation::FirstIntent { intent, target } => {
            let first = trace.iter().find_map(|entry| match &entry.event {
                TraceEvent::Intent { kind, target, .. } if kind.is_decision() => {
                    Some((*kind, target.clone()))
                }
                _ => None,
            });
            match first {
                Some((kind, actual))
                    if kind == *intent && target_is(actual.as_ref(), target.as_ref()) =>
                {
                    Ok(())
                }
                other => Err(format!(
                    "first decision intent was {other:?}, wanted {intent:?} {target:?}"
                )),
            }
        }
        Expectation::Eventually {
            event,
            after_ms,
            within_ms,
        } => {
            let found = trace[*cursor..]
                .iter()
                .position(|entry| {
                    after_ms.is_none_or(|first| entry.at_ms >= first)
                        && within_ms.is_none_or(|limit| entry.at_ms <= limit)
                        && matches(event, &entry.event)
                })
                .map(|offset| *cursor + offset);
            match found {
                Some(index) => {
                    *cursor = index + 1;
                    Ok(())
                }
                None => Err(format!(
                    "no {event:?} after trace line {} (time window {after_ms:?}..={within_ms:?} ms)",
                    *cursor
                )),
            }
        }
        Expectation::Never { event } => {
            match trace.iter().find(|entry| matches(event, &entry.event)) {
                None => Ok(()),
                Some(entry) => Err(format!("forbidden {event:?} happened: {}", render(entry))),
            }
        }
        Expectation::Count {
            event,
            at_least,
            at_most,
        } => {
            let count = trace
                .iter()
                .filter(|entry| matches(event, &entry.event))
                .count();
            if at_least.is_some_and(|least| count < least)
                || at_most.is_some_and(|most| count > most)
            {
                Err(format!(
                    "{event:?} happened {count} times, wanted {at_least:?}..={at_most:?}"
                ))
            } else {
                Ok(())
            }
        }
        Expectation::Final {
            phase,
            item,
            item_at_least,
            item_at_most,
            life_gain_at_least,
            life_gain_at_most,
            mana_gain_at_least,
            mana_gain_at_most,
            saved_attacks,
        } => {
            if let Some(wanted) = saved_attacks {
                if wanted != &outcome.saved_attacks {
                    return Err(format!(
                        "saved attacks {:?}, wanted {wanted:?}",
                        outcome.saved_attacks
                    ));
                }
            }
            if let Some(phase) = phase {
                if !phase.matches(outcome.final_phase) {
                    return Err(format!(
                        "final phase {:?}, wanted {phase:?}",
                        outcome.final_phase
                    ));
                }
            }
            if let Some(item) = item {
                let count = outcome.final_items.get(item).copied().unwrap_or(0);
                if item_at_least.is_some_and(|least| count < least)
                    || item_at_most.is_some_and(|most| count > most)
                {
                    return Err(format!(
                        "final {item} count {count}, wanted {item_at_least:?}..={item_at_most:?}"
                    ));
                }
            }
            let life = (life_gain_at_least, life_gain_at_most);
            let mana = (mana_gain_at_least, mana_gain_at_most);
            for (pool, gain, (least, most)) in [
                ("life", outcome.life_gain, life),
                ("mana", outcome.mana_gain, mana),
            ] {
                if least.is_some_and(|least| gain < least) || most.is_some_and(|most| gain > most) {
                    return Err(format!(
                        "final {pool} gain {gain}, wanted {least:?}..={most:?}"
                    ));
                }
            }
            Ok(())
        }
    }
}

pub(super) fn check(file: &str, scenario: &Scenario, outcome: &Outcome) {
    let mut cursor = 0;
    let failures: Vec<_> = scenario
        .expect
        .iter()
        .enumerate()
        .filter_map(|(index, expectation)| {
            check_one(expectation, outcome, &mut cursor)
                .err()
                .map(|error| format!("  expect[{index}]: {error}"))
        })
        .collect();
    let verbose = std::env::var_os("XLQY_SCENARIO_TRACE").is_some();
    if failures.is_empty() && !verbose {
        return;
    }
    let mut report = format!(
        "assistant scenario {file} {}\n  {}\n  source: {}\n{}\n--- trace ({} lines) ---\n",
        if failures.is_empty() {
            "passed"
        } else {
            "failed"
        },
        scenario.description,
        scenario.source.join("; "),
        failures.join("\n"),
        outcome.trace.len()
    );
    for (index, entry) in outcome.trace.iter().enumerate() {
        let _ = writeln!(report, "{index:>4} {}", render(entry));
    }
    let _ = writeln!(report, "final phase {:?}", outcome.final_phase);
    if failures.is_empty() {
        println!("{report}");
    } else {
        panic!("{report}");
    }
}
