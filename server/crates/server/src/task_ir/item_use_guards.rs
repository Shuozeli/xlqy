//! Load-time `UseItem(0)` guards for item scripts whose precondition early
//! returns omit `UseItem(0)` in the original source.
//!
//! Without `UseItem(0)`, `TaskDialogueSession::finish_item_use` defaults to
//! consuming the clicked item (`consume = true`), destroying quest tools or
//! gift packs even when the player failed a level/NPC precondition and received
//! nothing.
//!
//! Note: festival food/gift scripts that already grant base EXP/Gold/Numen
//! before their random bonus buff roll (`清明果`, `粽子`, `帮派获胜礼包`,
//! `平安果`, `煮熟的饺子`) intentionally keep consuming on use so players
//! cannot farm infinite EXP/Gold/Numen while holding an active buff.

use super::eight_immortals::{send_msg, use_item_zero};
use super::{IrInstruction, IrScript, TaskIrCatalogue};
use anyhow::{anyhow, ensure, Result};

struct EarlyReturnGuard {
    script_id: &'static str,
    sha256: &'static str,
    /// Source lines of `return` instructions that must cancel consumption.
    return_lines: &'static [u32],
    /// If true, also cancel consumption when falling through to `EndProc`
    /// (no matching task-stage branch executed).
    guard_fallthrough_end_proc: bool,
    /// Optional message to send before a specific early-return line `(line, text)`.
    refusal_messages: &'static [(u32, &'static str)],
}

const GUARDS: &[EarlyReturnGuard] = &[
    EarlyReturnGuard {
        script_id: r"task\物品\打扫工具.txt",
        sha256: "1aa5e3fd2d774b41bce55781cce725913c453231c591f1e65e9ce6443c78b016",
        return_lines: &[8, 18],
        guard_fallthrough_end_proc: true,
        refusal_messages: &[],
    },
    EarlyReturnGuard {
        script_id: r"task\物品\锄头.txt",
        sha256: "1ea806c4dbf55a2a998b9258aa56040749b15d1a1267b773a78dbb908fe52426",
        return_lines: &[8, 19, 30],
        guard_fallthrough_end_proc: true,
        refusal_messages: &[],
    },
    EarlyReturnGuard {
        script_id: r"task\物品\凤烛.txt",
        sha256: "381d4da8567a088ae28d28308c0e26a2ec707544812b053e0c45ba7629a9f068",
        return_lines: &[5],
        guard_fallthrough_end_proc: false,
        refusal_messages: &[],
    },
    EarlyReturnGuard {
        script_id: r"task\物品\青炔玉.txt",
        sha256: "81315a6a37cfae3a7f4ebebd49c34c86925f3b82f9b133069dfe9cd121c1525c",
        return_lines: &[4],
        guard_fallthrough_end_proc: false,
        refusal_messages: &[],
    },
    EarlyReturnGuard {
        script_id: r"task\物品\出师礼包.txt",
        sha256: "a20a3911d6d4a7dc7371052fa6bab0209edfd93e9a1f473d3601592272b7ea47",
        return_lines: &[8],
        guard_fallthrough_end_proc: false,
        refusal_messages: &[],
    },
    EarlyReturnGuard {
        script_id: r"task\物品\师傅的心意.txt",
        sha256: "c1d6773bbe11564a18c70f33843c37e35f46201e6e9401b8133ef7301c3e1957",
        return_lines: &[4],
        guard_fallthrough_end_proc: false,
        refusal_messages: &[(4, xlqy3_shared::tr!("30级以下无法使用师傅的心意"))],
    },
    EarlyReturnGuard {
        script_id: r"task\物品\福包.txt",
        sha256: "c83db80198fba5bcb79ec817eabec5ec3a242e98780146a4413878c430db6ab8",
        return_lines: &[7],
        guard_fallthrough_end_proc: false,
        refusal_messages: &[],
    },
];

fn splice_before(script: &mut IrScript, at: usize, inserted: Vec<IrInstruction>) -> Result<()> {
    let places = script
        .procedure_indices
        .values()
        .chain(script.label_indices.values());
    ensure!(
        places.max().is_none_or(|last| *last < at),
        "{} has a procedure or label behind line index {at}",
        script.id
    );
    script.instructions.splice(at..at, inserted);
    let mut counts = std::collections::HashMap::new();
    for instruction in &script.instructions {
        *counts.entry(instruction.op.clone()).or_insert(0) += 1;
    }
    script.operation_counts = counts;
    Ok(())
}

impl TaskIrCatalogue {
    pub(super) fn install_item_use_guards(&mut self) -> Result<()> {
        for guard in GUARDS {
            let script = self
                .server_scripts
                .iter_mut()
                .find(|s| s.id == guard.script_id)
                .ok_or_else(|| anyhow!("missing {}", guard.script_id))?;
            ensure!(
                script.source.sha256 == guard.sha256,
                "{} source script changed; review item-use early-return guard",
                guard.script_id
            );

            if guard.guard_fallthrough_end_proc {
                let end_idx = script
                    .instructions
                    .iter()
                    .rposition(|ins| ins.op == "end_proc")
                    .ok_or_else(|| anyhow!("{} missing EndProc", guard.script_id))?;
                let end_line = script.instructions[end_idx].source_line;
                splice_before(script, end_idx, vec![use_item_zero(end_line)?])?;
            }

            // Patch return lines in reverse source-line order so earlier indices stay valid.
            let mut lines: Vec<u32> = guard.return_lines.to_vec();
            lines.sort_unstable();
            lines.reverse();
            for ret_line in lines {
                let mut matches = (0..script.instructions.len()).filter(|&i| {
                    let ins = &script.instructions[i];
                    ins.op == "return" && ins.source_line == ret_line
                });
                let at = matches
                    .next()
                    .ok_or_else(|| anyhow!("{} missing Return at L{ret_line}", guard.script_id))?;
                ensure!(
                    matches.next().is_none(),
                    "{} has duplicate Return at L{ret_line}",
                    guard.script_id
                );
                let mut inserted = vec![use_item_zero(ret_line)?];
                if let Some((_, text)) = guard
                    .refusal_messages
                    .iter()
                    .find(|(line, _)| *line == ret_line)
                {
                    inserted.push(send_msg(ret_line, text)?);
                }
                splice_before(script, at, inserted)?;
            }
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::task_ir::TaskDialogueSession;
    use std::collections::HashMap;
    use std::path::Path;
    use xlqy3_shared::models::{AscClass, ItemContainer, PlayerState};

    fn data_dir() -> std::path::PathBuf {
        Path::new(env!("CARGO_MANIFEST_DIR")).join("../../../data")
    }

    #[test]
    fn every_guarded_item_script_emits_use_item_zero_before_precondition_returns() {
        let ir = TaskIrCatalogue::load(&data_dir()).expect("task IR");
        for guard in GUARDS {
            let script = ir.script(guard.script_id).expect("guarded script");
            for &ret_line in guard.return_lines {
                let ret_pos = script
                    .instructions
                    .iter()
                    .position(|ins| ins.op == "return" && ins.source_line == ret_line)
                    .unwrap_or_else(|| panic!("{} missing Return L{ret_line}", guard.script_id));
                let has_use_zero = script.instructions[..ret_pos].iter().rev().take(2).any(|ins| {
                    ins.op == "host_call"
                        && ins.host_name == "UseItem"
                        && ins.arguments.first().and_then(|a| a.integer()) == Some(0)
                });
                assert!(
                    has_use_zero,
                    "{} L{ret_line} must execute UseItem(0) before Return",
                    guard.script_id
                );
            }
        }
    }

    #[test]
    fn low_level_player_keeps_gift_packs_on_precondition_refusal() {
        let data = data_dir();
        let ir = TaskIrCatalogue::load(&data).expect("task IR");
        let objectives =
            crate::task_objectives::TaskObjectiveCatalogue::load(&data).expect("objectives");
        let items = crate::items::ItemCatalogue::load(&data).expect("items");
        let skills = crate::skills::SkillCatalogue::load(&data);
        let portals = crate::teleport::SourcePortalCatalogue::load(&data).expect("portals");

        for (item_name, script_id) in [
            ("出师礼包", r"task\物品\出师礼包.txt"),
            ("福包", r"task\物品\福包.txt"),
            ("打扫工具", r"task\物品\打扫工具.txt"),
            ("锄头", r"task\物品\锄头.txt"),
        ] {
            let script = ir.script(script_id).expect(script_id);
            let slot = items.new_slot(item_name, 1).expect(item_name);
            let mut player = PlayerState {
                level: 20,
                asc_class: AscClass::Mortal,
                ..PlayerState::default()
            };
            player.inventory.bag[0] = Some(slot.clone());
            let intent = crate::inventory::ItemScriptUse {
                container: ItemContainer::Bag,
                slot: 0,
                selected_item: slot,
                script_file: script.virtual_path.clone(),
                delay_ticks: 0,
            };
            let mut session =
                TaskDialogueSession::new_item_script(script, &player, &intent).unwrap();
            let advance = session
                .start_with_world_runtime(
                    &mut player,
                    &objectives,
                    &items,
                    &crate::crafting::CraftingCatalogue::default(),
                    &skills,
                    &ir,
                    &HashMap::new(),
                    &portals,
                    &crate::flowers::SourceFlowerCatalogue::default(),
                    &mut crate::death_scripts::SourceDeathScriptCatalogue::default(),
                )
                .unwrap();
            assert!(advance.complete, "{item_name} should complete");
            assert_eq!(
                session.item_was_consumed(),
                Some(false),
                "{item_name} must not be consumed on level < 30 refusal"
            );
            assert_eq!(
                player.inventory.bag[0].as_ref().map(|i| i.quantity),
                Some(1),
                "{item_name} quantity must remain 1"
            );
        }
    }
}
