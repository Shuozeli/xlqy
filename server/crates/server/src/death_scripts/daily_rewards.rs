//! The monsters of 杭州城怪人, 赶走放火人 and 农田保卫战 pay a character so
//! many times a day ([`crate::daily_limits`]). The scripts have no count of
//! their own; the question is put in when they are loaded. Whoever has had
//! enough still gets the monster's ordinary experience and drops.

use super::{
    normalize_script_path, string_arg, ScriptLine, SourceArgument, SourceInstruction,
    SourceInstructionKind, SourceOperand, SourcePlayerOperation, SourceRuntime, SourceScript,
};
use crate::daily_limits::{Daily, CLAIM, DAY, REFUSED};
use anyhow::{anyhow, Result};
use rand::Rng;
use xlqy3_shared::tr;

/// Each script, with the first monster that it asks for. What stands before
/// that question, the hours of the event, still comes first.
pub(super) const PAID: [(&str, &str, Daily); 11] = [
    (
        tr!(r"task\活动\元旦小怪死亡脚本.txt"),
        tr!("鬼王近卫"),
        Daily::Stranger,
    ),
    (
        tr!(r"task\活动\元旦死亡脚本.txt"),
        tr!("幽冥鬼王的分身"),
        Daily::Stranger,
    ),
    (
        tr!(r"task\活动\天兵十夫长.txt"),
        tr!("天兵十夫长"),
        Daily::Arson,
    ),
    (
        tr!(r"task\活动\天兵百夫长.txt"),
        tr!("天兵百夫长"),
        Daily::Arson,
    ),
    (
        tr!(r"task\活动\天兵千夫长.txt"),
        tr!("天兵千夫长"),
        Daily::Arson,
    ),
    (
        tr!(r"task\活动\天庭大将.txt"),
        tr!("天庭大将"),
        Daily::Arson,
    ),
    (tr!(r"task\活动\贲牛怪.txt"), tr!("贲牛怪"), Daily::Farm),
    (tr!(r"task\活动\百眼蛇妖.txt"), tr!("百眼蛇妖"), Daily::Farm),
    (tr!(r"task\活动\毒仙姑.txt"), tr!("毒仙姑"), Daily::Farm),
    (tr!(r"task\活动\赤郎君.txt"), tr!("赤郎君"), Daily::Farm),
    (tr!(r"task\活动\黄风怪.txt"), tr!("黄风怪"), Daily::Farm),
];

pub(super) fn limit(script: &mut SourceScript) -> Result<()> {
    let path = normalize_script_path(&script.requested_path);
    let Some((_, monster, daily)) = PAID.iter().find(|(id, ..)| *id == path) else {
        return Ok(());
    };
    let at = (script.instructions.iter())
        .position(|line| {
            matches!(&line.kind, SourceInstructionKind::If { left, .. }
                if left.value.as_str() == Some(monster))
        })
        .ok_or_else(|| anyhow!("{path} does not ask for {monster}"))?;
    let argument = |kind: &str, value: &str| SourceArgument {
        kind: kind.into(),
        value: value.into(),
    };
    let ours = [
        SourceInstructionKind::Function {
            name: CLAIM.into(),
            args: vec![argument("string", daily.key())],
        },
        SourceInstructionKind::If {
            left: SourceOperand {
                kind: "var".into(),
                value: REFUSED.into(),
            },
            operator: "==".into(),
            right: SourceOperand {
                kind: "int".into(),
                value: 1.into(),
            },
        },
        SourceInstructionKind::Return,
        SourceInstructionKind::EndIf,
    ];
    let source_line = script.instructions[at].source_line;
    let ours = ours.map(|kind| SourceInstruction {
        source_line,
        _raw: String::new(),
        kind,
    });
    script.instructions.splice(at..at, ours);
    Ok(())
}

impl<R: Rng> SourceRuntime<'_, R> {
    /// [`CLAIM`]: count one reward of the owner, or tell him that he has had
    /// enough.
    pub(super) fn claim_daily(&mut self, args: &[SourceArgument]) {
        let Some(daily) = Daily::of(&string_arg(args, 0)) else {
            let path = &self.script.requested_path;
            let error = format!("{path} asks for an unknown reward");
            self.outcome.runtime_errors.push(error);
            return;
        };
        let Some(owner) = self.owner() else {
            return;
        };
        let had = daily.had(owner);
        let told = daily.no_more(owner, 1);
        self.set_var(REFUSED, i32::from(told.is_some()));
        match told {
            Some(text) => self
                .outcome
                .direct_messages
                .entry(self.owner_name.to_string())
                .or_default()
                .push(ScriptLine::System(text)),
            None => self.emit(
                self.owner_name,
                SourcePlayerOperation::SetTaskValue {
                    section: DAY.into(),
                    key: daily.key().into(),
                    value: had + 1,
                },
            ),
        }
    }
}
