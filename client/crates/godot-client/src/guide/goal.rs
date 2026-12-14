//! What a quest needs next, and which answer goes on with it.

use glam::Vec2;
use xlqy_core::{Convo, Quest, WorldSnapshot};

use super::{places, Trip};

/// Answers that say no; what is left is the way on.
pub(super) const DECLINE: [&str; 17] = [
    "离开", "取消", "再见", "结束", "不了", "没什么", "等一下", "再想想", "考虑", "算了",
    "没兴趣", "以后", "不想", "不要", "不用", "拒绝", "路过",
];
/// Answers only the player may give.
pub(super) const PLAYER_ONLY: [&str; 12] = [
    "仙币", "元宝", "银两", "元神", "花费", "支付", "购买", "放弃", "删除", "飞升", "重置", "帮派",
];

/// The answer that goes on with the quest, when there is exactly one.
pub(super) fn only_answer(convo: &Convo, title: &str) -> Option<usize> {
    let labels: Vec<String> = convo.choices.iter().map(|choice| choice.display_text()).collect();
    let one = |wanted: &dyn Fn(&str) -> bool| {
        let mut found = labels.iter().enumerate().filter(|(_, label)| wanted(label));
        let (index, label) = found.next()?;
        (found.next().is_none() && !PLAYER_ONLY.iter().any(|word| label.contains(word)))
            .then_some(index)
    };
    one(&|label| !title.is_empty() && label.contains(title))
        .or_else(|| one(&|label| !DECLINE.iter().any(|word| label.contains(word))))
}

#[derive(Debug, PartialEq)]
pub(super) enum Goal {
    Hunt { target: String, source: places::Source, place: places::Place },
    Visit { npc: String, place: places::Place },
    /// Nothing the guide can do; why.
    Player(String),
}

pub(super) fn here(world: &WorldSnapshot, pos: Vec2) -> places::Here<'_> {
    places::Here { map: &world.char.map, pos: (pos.x, pos.y) }
}

pub(super) fn next_goal(quest: &Quest, here: places::Here, visited: &[String]) -> Goal {
    let hint = format!("{}{}{}", quest.location, quest.text, quest.description);
    let open = || quest.objectives.iter().filter(|goal| !goal.complete);
    for goal in open() {
        let found = places::sources(&goal.target)
            .into_iter()
            .filter_map(|source| {
                let place = places::nearest(here, places::monster_places(&source.name), &hint)?;
                let hops = places::portal_graph().plan(here.map, &place.map)?.len();
                // A monster the quest text names beats one that also drops it.
                let key = (!hint.contains(source.name.as_str()), !hint.contains(&place.map), hops);
                Some((key, source, place))
            })
            .min_by_key(|(key, ..)| *key);
        if let Some((_, mut source, place)) = found {
            source.catch = source.name == goal.target && hint.contains("捕捉");
            return Goal::Hunt { target: goal.target.clone(), source, place };
        }
    }
    let mut names: Vec<&str> = quest.npc.split('、').filter(|name| !name.is_empty()).collect();
    // Some steps name the person only in their text.
    for name in places::npcs_in_text(&quest.text, 3)
        .into_iter()
        .chain(places::npcs_in_text(&quest.description, usize::MAX))
    {
        if !names.contains(&name) {
            names.push(name);
        }
    }
    if quest.objectives.iter().all(|goal| goal.complete) {
        // 「帮朱妮找回绸缎」, 「到商贩那里」: short names without any mark come
        // last, but are better than nobody.
        // The description also tells the story so far (「受弦真君的嘱托」):
        // nobody crosses a map for a name that only appears there.
        let near = |name: &str| {
            places::nearest(here, places::npc_places(name), &hint)
                .is_some_and(|place| place.map == here.map)
        };
        for (text, certain) in [(&quest.text, true), (&quest.description, false)] {
            for name in places::npcs_in_text(text, 2) {
                if !names.contains(&name) && (certain || near(name)) {
                    names.push(name);
                }
            }
        }
    }
    // 「苦道人的师父弦真」 is about 弦真: whoever only explains the other comes last.
    let explains = |name: &str| {
        ["的", "师父"].iter().any(|next| quest.text.contains(&format!("{name}{next}")))
    };
    names.sort_by_key(|name| !quest.npc.contains(name) && explains(name));
    for &npc in names.iter().filter(|name| !visited.iter().any(|seen| seen == **name)) {
        if let Some(place) = places::nearest(here, places::npc_places(npc), &hint) {
            return Goal::Visit { npc: npc.to_owned(), place };
        }
    }
    let todo = match (open().next(), names.first()) {
        (Some(goal), _) => format!("{} {}/{}", goal.target, goal.progress, goal.required),
        _ if !quest.text.is_empty() => quest.text.clone(),
        (None, Some(npc)) => (*npc).to_owned(),
        (None, None) => quest.title.clone(),
    };
    Goal::Player(xlqy_core::tr!("这一步要你自己来：{}，做完会自动继续", todo))
}

pub(super) fn vec2(place: &places::Place) -> Option<Vec2> {
    place.point.map(|(x, y)| Vec2::new(x, y))
}

pub(super) fn hunt_trip(source: &places::Source, place: places::Place) -> Trip {
    let label = xlqy_core::tr!("前往{}找{}", xlqy_core::i18n::display_name(&place.map), source.name);
    Trip::new(&place.map, vec2(&place), None, &label)
}

pub(super) fn visit_trip(npc: &str, place: places::Place) -> Trip {
    let label = xlqy_core::tr!("前往{}见{}", xlqy_core::i18n::display_name(&place.map), npc);
    Trip::new(&place.map, vec2(&place), Some(npc), &label)
}
