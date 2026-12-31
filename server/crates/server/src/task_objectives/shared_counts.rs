//! One monster, one count, several quests: a hand-in leaves the others alone.
//!
//! 董瓜 and 九世乞丐 both ask for 独眼盗贼. The reward script of either one
//! ends with `DelKillNpc`, and a kill only counts where a row stands, so the
//! quest that was still running could never be finished.

use super::*;

/// The quests whose log a server script writes: a `DelKillNpc` in it belongs
/// to them. Scripts of one name in different folders are taken together.
pub(super) fn script_quests(
    task_ir: &crate::task_ir::TaskIrCatalogue,
) -> HashMap<String, BTreeSet<String>> {
    let mut found: HashMap<String, BTreeSet<String>> = HashMap::new();
    for script in &task_ir.server_scripts {
        let Some(name) = crate::task_ir::source_script_name(script) else {
            continue;
        };
        let quests = found.entry(name).or_default();
        for line in &script.instructions {
            if !matches!(
                line.host_name.as_str(),
                "SetTaskLog" | "AddTaskLog" | "DeleTaskLog"
            ) {
                continue;
            }
            quests.extend(first_name(line));
        }
    }
    found
}

fn first_name(line: &crate::task_ir::IrInstruction) -> Option<String> {
    let name = line.arguments.first()?;
    name.string()
        .or_else(|| name.variable())
        .map(|name| canonical_source_task_id(name).to_string())
}

impl TaskObjectiveCatalogue {
    /// `DelKillNpc` of the script `script_name`. While a running quest that
    /// the script has nothing to do with still hunts `target`, the count goes
    /// back to 0 instead of away. Scripts read 0 either way. What was beaten
    /// does not stay: some reward scripts have no other mark that they paid.
    pub fn finish_kill_count(
        &self,
        player: &mut PlayerState,
        script_name: Option<&str>,
        target: &str,
    ) -> Result<bool> {
        validate_text(target, "kill target")?;
        let own = script_name.and_then(|name| self.script_quests.get(name));
        let others: Vec<_> = player
            .task_state
            .objectives
            .iter()
            .filter(|(_, objective)| {
                objective.kind == TaskObjectiveKind::Kill
                    && objective.target == target
                    && owner_is_active(player, objective)
                    && own.is_some_and(|own| !own.contains(&objective.task_id))
            })
            .map(|(id, objective)| (id.clone(), objective.clone()))
            .collect();
        let deleted = delete_kill_count(player, target)?;
        if others.is_empty() {
            return Ok(deleted);
        }
        player.task_state.objectives.extend(others);
        set_source_kill_value(player, target, 0)
    }
}

#[cfg(test)]
mod tests {
    use super::super::standing_count_tests::source_catalogue;
    use super::*;

    /// `(quest, step)` for every quest that has `target` beaten in that step.
    fn hunters(catalogue: &TaskObjectiveCatalogue, target: &str) -> Vec<(String, i32)> {
        let mut found: Vec<_> = catalogue
            .tasks
            .iter()
            .flat_map(|(id, task)| task.steps.iter().map(move |step| (id, step)))
            .filter(|(_, step)| {
                let mut wanted = step.requirements.iter();
                wanted.any(|wanted| wanted.name == target)
            })
            .map(|(id, step)| (id.clone(), step.index))
            .collect();
        found.sort();
        found
    }

    /// Every `(script, monster)` of a `DelKillNpc`.
    fn deleted_counts(ir: &crate::task_ir::TaskIrCatalogue) -> BTreeSet<(String, String)> {
        let mut found = BTreeSet::new();
        for script in &ir.server_scripts {
            let name = crate::task_ir::source_script_name(script).unwrap();
            for line in &script.instructions {
                if line.host_name == "DelKillNpc" {
                    found.extend(first_name(line).map(|target| (name.clone(), target)));
                }
            }
        }
        found
    }

    fn hunt(player: &mut PlayerState, target: &str) {
        record_kill(target, player).unwrap();
    }

    #[test]
    fn a_hand_in_takes_no_other_quest_its_hunt_and_ends_its_own() {
        // Arrange: every script that deletes a count, with every quest that
        // hunts the same monster running at that step.
        let (catalogue, ir) = source_catalogue();
        let (mut others, mut own, mut wrong) = (0, 0, Vec::new());
        for (script, target) in deleted_counts(&ir) {
            for (quest, step) in hunters(&catalogue, &target) {
                let mut player = PlayerState::default();
                crate::task_state::activate_from_source(&mut player, &quest, &quest, step, false)
                    .unwrap();
                if !catalogue
                    .register_source_kill(&mut player, &quest, &target, 0)
                    .unwrap()
                {
                    continue;
                }
                hunt(&mut player, &target);

                // Act
                catalogue
                    .finish_kill_count(&mut player, Some(&script), &target)
                    .unwrap();
                let left = source_kill_count(&player, &target);
                hunt(&mut player, &target);

                // Assert
                let belongs = catalogue.script_quests[&script].contains(&quest);
                own += usize::from(belongs);
                others += usize::from(!belongs);
                let wanted = (0, u32::from(!belongs));
                if (left, source_kill_count(&player, &target)) != wanted {
                    wrong.push(format!("{script} -> {quest} step {step}: {target}"));
                }
            }
        }
        println!("{others} other quests, {own} own");
        assert!(others > 100 && own > 100, "{others} {own}");
        assert!(wrong.is_empty(), "{wrong:?}");
    }

    #[test]
    fn the_count_goes_with_the_last_quest_that_needs_it() {
        // Arrange
        let (catalogue, _) = source_catalogue();
        let mut player = PlayerState::default();
        for quest in ["灭门血案", "上当受骗"] {
            crate::task_state::activate_from_source(&mut player, quest, quest, 1, false).unwrap();
            catalogue
                .register_source_kill(&mut player, quest, "独眼盗贼", 0)
                .unwrap();
        }
        hunt(&mut player, "独眼盗贼");

        // Act
        catalogue
            .finish_kill_count(&mut player, Some("董瓜的奖励"), "独眼盗贼")
            .unwrap();
        let left: Vec<_> = player.task_state.objectives.values().cloned().collect();
        catalogue
            .finish_kill_count(&mut player, Some("上当受骗奖励"), "独眼盗贼")
            .unwrap();
        hunt(&mut player, "独眼盗贼");

        // Assert
        let left: Vec<_> = left
            .iter()
            .map(|o| (o.task_id.as_str(), o.progress))
            .collect();
        assert_eq!(left, [("上当受骗", 0)]);
        assert!(player.task_state.objectives.is_empty());
        assert!(player.task_state.source_kill_counts.is_empty());
    }
}
