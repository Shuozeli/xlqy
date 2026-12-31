//! 3.0 has no 神器碎片 or 仙器碎片: nothing takes them any more, and a bound
//! one cannot even be thrown away. What a source death script gives and says
//! is changed once, when the scripts are loaded. The task scripts have the
//! same rule in `task_ir`.

use super::{SourceInstructionKind, SourceScript};
use crate::task_ir::REMOVED_V3_SHARD_ITEMS;

const INSTEAD: &str = xlqy3_shared::tr!("强化宝石");

pub(super) fn replace(script: &mut SourceScript) {
    for instruction in &mut script.instructions {
        let SourceInstructionKind::Function { args, .. } = &mut instruction.kind else {
            continue;
        };
        for argument in args {
            if let Some(text) = argument.value.as_str().and_then(without_shards) {
                argument.value = text.into();
            }
        }
    }
}

/// An item's name, or 「打败某某，获得一块神器碎片」 with or without the
/// congratulation before it; `None` when `text` names no shard.
fn without_shards(text: &str) -> Option<String> {
    if REMOVED_V3_SHARD_ITEMS.contains(&text) {
        return Some(INSTEAD.into());
    }
    let (deed, prize) = text.split_once("，获得一块")?;
    if !(prize.contains("神器碎片") || prize.contains("仙器碎片")) {
        return None;
    }
    Some(match deed.strip_prefix("恭喜『%s』打败") {
        Some(boss) => xlqy3_shared::tr!("恭喜『{}』打败{}，获得一颗强化宝石", "%s", boss),
        None => format!("{deed}，获得一颗{INSTEAD}"),
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::death_scripts::SourceDeathScriptCatalogue;
    use std::path::Path;

    #[test]
    fn no_death_script_gives_or_names_a_shard() {
        // Arrange
        let data_dir = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../../data");

        // Act
        let catalogue = SourceDeathScriptCatalogue::load(&data_dir).unwrap();

        // Assert
        let mut texts = Vec::new();
        for script in catalogue.scripts.values() {
            for instruction in &script.instructions {
                if let SourceInstructionKind::Function { args, .. } = &instruction.kind {
                    texts.extend(args.iter().filter_map(|arg| arg.value.as_str()));
                }
            }
        }
        let shard = |text: &&str| text.contains("神器碎片") || text.contains("仙器碎片");
        assert_eq!(texts.iter().copied().find(shard), None);
        assert!(texts.contains(&"恭喜『%s』打败九幽魔君，获得一颗强化宝石"));
        assert!(texts.contains(&"打败冥界夜叉，获得一颗强化宝石"));
    }
}
