//! Equipment belongs to one class for good (owner decision 2026-12-28:
//! 「转职装备不能变，也不允许把装备切换成别的职业」).
//!
//! The source has three scripts that turn the piece in the life-skill slot
//! into another class's piece of the same level; its one caller is 万八卦 in
//! 杭州城. Three things keep them closed:
//!
//! - his menu has no such entry, and his rules say [`NOTICE`] instead;
//! - a `RunTask` to one of them is answered with [`NOTICE`] and never loaded;
//! - `SetItemName`, the one host that renames a piece, refuses a name that
//!   belongs to another class, whatever script calls it.
//!
//! 转职 itself is untouched: it never changes a piece.

use super::{matching_end_if, IrInstruction, IrScript, TaskIrCatalogue};
use crate::items::ItemDefinition;
use anyhow::{anyhow, ensure, Context, Result};

pub(super) const NOTICE: &str = xlqy3_shared::tr!("装备不能转换成别的职业。");

const CLOSED_SCRIPTS: [&str; 3] = [
    xlqy3_shared::tr!(r"task\活动\装备转换脚本战.txt"),
    xlqy3_shared::tr!(r"task\活动\装备转换脚本法.txt"),
    xlqy3_shared::tr!(r"task\活动\装备转换脚本道.txt"),
];
const NPC_SCRIPT: &str = xlqy3_shared::tr!(r"talk\杭州城\万八卦.txt");
const NPC_SHA256: &str = "b5059794e5067d0874cb06ee7ebec491ddec6f3507dc314e09906aba40ca51aa";
/// 收费装备职业转换, the second row of his first menu.
const CLOSED_CHOICE: i64 = 2;

pub(super) fn is_closed(script: &IrScript) -> bool {
    CLOSED_SCRIPTS
        .iter()
        .any(|id| script.id.eq_ignore_ascii_case(id))
}

/// Why `current` may not become `target`: a piece keeps its class.
pub(super) fn ensure_same_class(current: &ItemDefinition, target: &ItemDefinition) -> Result<()> {
    ensure!(
        !(current.kind.equipment && target.kind.equipment)
            || current.requirements.profession == target.requirements.profession,
        "SetItemName may not turn '{}' into '{}' of another class",
        current.name,
        target.name
    );
    Ok(())
}

impl TaskIrCatalogue {
    pub(super) fn close_gear_conversion(&mut self) -> Result<()> {
        let script = self
            .client_scripts
            .iter_mut()
            .find(|script| script.id == NPC_SCRIPT)
            .ok_or_else(|| anyhow!("missing {NPC_SCRIPT}"))?;
        ensure!(
            script.source.sha256 == NPC_SHA256,
            "{NPC_SCRIPT} source script changed; review the closed conversion"
        );
        close_menu_entry(script).with_context(|| format!("menu of {NPC_SCRIPT}"))?;
        replace_rules(script).with_context(|| format!("rules of {NPC_SCRIPT}"))?;

        script.operation_counts.clear();
        script.procedure_indices.clear();
        for (index, line) in script.instructions.iter().enumerate() {
            *script.operation_counts.entry(line.op.clone()).or_insert(0) += 1;
            if line.op == "proc" {
                script.procedure_indices.insert(line.name.clone(), index);
            }
        }
        Ok(())
    }
}

/// The first menu loses its second row and that row's block; the row after it
/// moves up.
fn close_menu_entry(script: &mut IrScript) -> Result<()> {
    let main = 0..end_of_procedure(script, "Main")?;
    let block = position(script, main.clone(), |line| tests(line, CLOSED_CHOICE))?;
    let end = matching_end_if(&script.instructions, block).context("no EndIf")?;
    script.instructions.drain(block..=end);
    let next = position(script, main.clone(), |line| tests(line, CLOSED_CHOICE + 1))?;
    let test = &mut script.instructions[next];
    test.right.value = CLOSED_CHOICE;
    test.right.raw = CLOSED_CHOICE.to_string();
    test.raw = format!("If($S == {CLOSED_CHOICE})");

    let menu = position(script, main, |line| line.op == "choice_prompt")?;
    let menu = &mut script.instructions[menu];
    ensure!(menu.choices.len() == 3, "expected three rows");
    menu.choices
        .retain(|choice| choice.source_ordinal != CLOSED_CHOICE);
    for choice in &mut menu.choices {
        if choice.source_ordinal > CLOSED_CHOICE {
            choice.source_ordinal -= 1;
        }
    }
    // Two leading arguments name the speaker and the portrait.
    menu.arguments.remove(usize::try_from(CLOSED_CHOICE)? + 1);
    Ok(())
}

/// The conversion rules (the first answer of `Proc JS`) become [`NOTICE`].
fn replace_rules(script: &mut IrScript) -> Result<()> {
    let all = 0..script.instructions.len();
    let start = position(script, all.clone(), |line| {
        line.op == "proc" && line.name == "JS"
    })?;
    let block = position(script, start..all.end, |line| tests(line, 1))?;
    let end = matching_end_if(&script.instructions, block).context("no EndIf")?;
    let first = block + 1;
    ensure!(
        script.instructions[first..end - 1]
            .iter()
            .all(|line| line.op == "dialogue")
            && script.instructions[end - 1].op == "return",
        "the rules are not a run of Talks"
    );
    script.instructions.drain(first + 1..end - 1);
    script.instructions[first].text = NOTICE.into();
    Ok(())
}

fn end_of_procedure(script: &IrScript, name: &str) -> Result<usize> {
    let start = script.procedure_indices.get(name).context("no procedure")?;
    position(script, *start..script.instructions.len(), |line| {
        line.op == "end_proc"
    })
}

fn position(
    script: &IrScript,
    range: std::ops::Range<usize>,
    matches: impl Fn(&IrInstruction) -> bool,
) -> Result<usize> {
    let end = range.end.min(script.instructions.len());
    script.instructions[range.start..end]
        .iter()
        .position(matches)
        .map(|offset| range.start + offset)
        .context("source line is missing")
}

/// `If($S == value)`.
fn tests(line: &IrInstruction, value: i64) -> bool {
    line.op == "if"
        && line.operator.normalized == "=="
        && line.left.name == "S"
        && line.right.value == value
}
