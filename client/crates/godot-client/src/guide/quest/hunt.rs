//! Looking for the monsters of a quest.

use super::run::{Phase, QuestRun};
use crate::guide::{places, Guide, Scene, Step};

const NO_PROGRESS_MS: u64 = 5 * 60_000;

impl Guide {
    /// Five minutes of fighting without progress: the player has to look.
    pub(super) fn gets_nowhere(
        &mut self,
        run: &mut QuestRun,
        target: &str,
        now: u64,
        steps: &mut Vec<Step>,
    ) -> bool {
        if !run
            .hunting_since
            .is_some_and(|since| now > since + NO_PROGRESS_MS)
        {
            return false;
        }
        if run.started_assistant {
            steps.push(Step::command("assistant_run", "", 0));
            run.started_assistant = false;
        }
        let why = xlqy_core::tr!("打了 5 分钟没拿到{}，请检查仙侣助手的设置", target);
        self.ask_player(run, why, steps)
    }

    /// Start 仙侣助手 here, or leave the gathering to the player.
    pub(super) fn begin_hunt(
        &mut self,
        run: &mut QuestRun,
        target: String,
        source: places::Source,
        scene: &Scene,
        steps: &mut Vec<Step>,
    ) -> bool {
        let now = scene.now_ms;
        if source.gather {
            let what = xlqy_core::tr!("请在这里采集{}，采够了会自动继续", target);
            return self.ask_player(run, what, steps);
        }
        run.hunting_since.get_or_insert(now);
        if source.catch {
            self.status = xlqy_core::tr!("正在捕捉{}", source.name);
            run.phase = Phase::Catch {
                target,
                source,
                tries: 0,
                next_ms: now,
                seen_ms: now,
            };
            return true;
        }
        self.status = xlqy_core::tr!("正在打{}", source.name);
        let left_alone = run.left_alone.as_ref() == Some(&source.name);
        if left_alone && !scene.weak() && scene.visible(&source.name).is_some() {
            run.phase = Phase::Strike {
                target,
                source,
                started_ms: now,
                next_ms: now,
                hit: (0, now),
            };
            return true;
        }
        run.started_assistant = true;
        run.phase = Phase::Hunt {
            target,
            source,
            started_ms: now,
            seen_ms: now,
        };
        steps.push(Step::command("assistant_run", "", 1));
        true
    }
}
