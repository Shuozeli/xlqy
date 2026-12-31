//! `SetKillNum` with the number that stands already is no refusal.
//!
//! 九世乞丐 empties the count of 独眼盗贼 and lets the player talk on before
//! its reward script sets the same count to 0 and books the first step.

use super::*;

pub(super) fn source_catalogue() -> (TaskObjectiveCatalogue, crate::task_ir::TaskIrCatalogue) {
    let data = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../../data");
    let ir = crate::task_ir::TaskIrCatalogue::load(&data).expect("task IR");
    let catalogue = TaskObjectiveCatalogue::load_with_ir(&data, &ir).expect("objectives");
    (catalogue, ir)
}

/// Every `(task, target)` that a server script sets a count for, with the
/// task that the running script belongs to at that line.
fn tracked(ir: &crate::task_ir::TaskIrCatalogue) -> BTreeSet<(String, String)> {
    let mut found = BTreeSet::new();
    for script in &ir.server_scripts {
        let mut context = crate::task_ir::source_task_context(script);
        for line in script.instructions.iter().filter(|line| line.source_vm_reachable) {
            let Some(argument) = line.arguments.first() else {
                continue;
            };
            let name = argument.string().or_else(|| argument.variable()).map(str::to_owned);
            match line.host_name.as_str() {
                "AddTaskLog" => context = name.or(context),
                "SetKillNum" | "SetKillNpc" => found.extend(context.clone().zip(name)),
                _ => {}
            }
        }
    }
    found
}

#[test]
fn a_count_of_a_running_quest_can_be_set_to_what_it_is() {
    // Arrange: every quest that a script counts for, running at every step
    // from which the target is still to come.
    let (catalogue, ir) = source_catalogue();
    let mut refused = Vec::new();
    let mut looked_at = 0;
    for (context, target) in tracked(&ir) {
        let owner = catalogue
            .kill_owners
            .get(&context)
            .and_then(|targets| targets.get(&target))
            .cloned()
            .filter(|_| !catalogue.declares(&context, &target, 0))
            .unwrap_or_else(|| context.clone());
        let steps = 0..=catalogue.completion_steps(&owner).unwrap_or(0);
        for step in steps.filter(|step| catalogue.declares(&owner, &target, *step)) {
            let mut player = PlayerState::default();
            crate::task_state::activate_from_source(&mut player, &owner, &owner, step, false)
                .unwrap();
            looked_at += 1;

            // Act
            for progress in [0, 0, 1, 1] {
                let answer = catalogue
                    .register_source_kill(&mut player, &context, &target, progress)
                    .unwrap();
                if !answer {
                    refused.push(format!("{context} {target} step {step} count {progress}"));
                }
                assert_eq!(source_kill_count(&player, &target), progress);
            }
        }
    }

    // Assert
    assert!(looked_at > 100, "only {looked_at} running trackers found");
    assert!(refused.is_empty(), "{refused:?}");
}

#[test]
fn a_target_that_no_step_names_is_still_refused() {
    // Arrange
    let (catalogue, _) = source_catalogue();
    let mut player = PlayerState::default();
    crate::task_state::activate_from_source(&mut player, "上当受骗", "上当受骗", 0, false).unwrap();

    // Act
    let answer = catalogue.register_source_kill(&mut player, "上当受骗", "未声明怪物", 0);

    // Assert
    assert!(!answer.unwrap());
    assert!(player.task_state.objectives.is_empty());
    assert!(player.task_state.source_kill_counts.is_empty());
}
