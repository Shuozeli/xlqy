//! One skill's derived presentation (`SkillView`), shared by the skill
//! window page and the F1-F10 quick-bar hint.
use crate::{SkillDef, SkillLevel, SkillState, SkillView, WorldSnapshot};

/// Derive the view of `d` for the player in `w`.
pub fn skill_view(w: &WorldSnapshot, d: &SkillDef) -> SkillView {
    skill_view_with_points(w, d, page_points(w, d.page))
}

/// Levels invested in learned skills whose definition is on `page`
/// (`SkillView::school_points`).
pub fn page_points(w: &WorldSnapshot, page: i64) -> i64 {
    w.skills
        .iter()
        .filter(|known| {
            w.skill_defs
                .iter()
                .find(|candidate| candidate.skill_id == known.skill_id)
                .is_some_and(|candidate| candidate.page == page)
        })
        .map(|known| known.level)
        .sum()
}

/// `skill_view` with the page's `school_points` already summed: a skill page
/// shows every skill of one page, which all share the same sum.
pub fn skill_view_with_points(w: &WorldSnapshot, d: &SkillDef, school_points: i64) -> SkillView {
    let ch = &w.char;
    let entry = w.skills.iter().find(|e| e.skill_id == d.skill_id);
    let learned = entry.is_some();
    let level = entry.map_or(0, |e| e.level);
    let is_life = crate::skill_progress::is_life(d);
    let passive = d.func.eq_ignore_ascii_case("basic");
    let proficiency = entry.map_or(0, |e| e.exp);
    let required_proficiency = crate::skill_progress::required_proficiency(d, level);
    let max_level = d.max_level;
    // KmMySkill::OnMouseDown (Skill.cpp:140-143) refuses to pick up only
    // FUNC_LIVE skills; FUNC_CATCH (捕捉宠物) shares the life-point
    // upgrade rule but can be carried to the F1-F10 bar.
    let pick_blocked_life = d.func.eq_ignore_ascii_case("LIVE");
    let state = if !learned {
        SkillState::Unlearned
    } else if pick_blocked_life {
        SkillState::Life
    } else if passive {
        SkillState::Passive
    } else if level == 0 {
        SkillState::NeedPoint
    } else {
        SkillState::Usable
    };
    let lvl_at = |i: i64| d.levels.get(i.max(0) as usize);
    // next step: learn (unlock + level-1 cost) or upgrade (levels[level])
    let (next_req_level, next_req_numen, next_cost) = if !learned {
        (
            d.unlock_req_level,
            d.unlock_req_numen,
            lvl_at(0).map_or(0, |x| x.fight_point_cost),
        )
    } else if level < max_level {
        let nx = lvl_at(level); // 0-indexed → the (level+1)-th level entry
        (
            nx.map_or(0, |x| x.req_level),
            nx.map_or(0, |x| x.req_numen),
            nx.map_or(0, |x| x.fight_point_cost),
        )
    } else {
        (0, 0, 0)
    };
    let pool = if is_life { ch.live_pts } else { ch.fight_pts };
    let can_advance = level < max_level
        && ch.level >= next_req_level
        && ch.numen >= next_req_numen
        && pool >= if is_life { 1 } else { next_cost }
        && required_proficiency.is_none_or(|required| proficiency >= required);
    let (cast_mana, cast_thew) = if level >= 1 {
        let cur = lvl_at(level - 1);
        (cur.map_or(0, |x| x.mana), cur.map_or(0, |x| x.thew))
    } else {
        (0, 0)
    };
    let cooldown = entry.map_or(0, |e| e.cooldown);
    let skill_requirement_met = |level: Option<&SkillLevel>| {
        level.is_none_or(|level| {
            level.req_skill.is_empty()
                || w.skills.iter().any(|known| {
                    (known.skill_id == level.req_skill || known.name == level.req_skill)
                        && known.level >= level.req_skill_level
                })
        })
    };
    let current_level = level
        .checked_sub(1)
        .and_then(|index| d.levels.get(index as usize))
        .cloned();
    let next_level = (level < max_level)
        .then(|| d.levels.get(level.max(0) as usize).cloned())
        .flatten();
    SkillView {
        skill_id: d.skill_id.clone(),
        name: d.name.clone(),
        level,
        max_level,
        learned,
        state,
        is_life,
        proficiency,
        required_proficiency,
        cooldown,
        next_req_level,
        next_req_numen,
        next_cost,
        can_advance,
        cast_mana,
        cast_thew,
        description: d.description.clone(),
        function: d.func.clone(),
        req_profession: d.req_profession.clone(),
        wu_xing: d.wu_xing.clone(),
        current_req_skill_met: skill_requirement_met(current_level.as_ref()),
        next_req_skill_met: skill_requirement_met(next_level.as_ref()),
        current_level,
        next_level,
        player_level: ch.level,
        player_numen: ch.numen,
        player_profession: ch.prof.clone(),
        school_points,
    }
}

/// The view of a skill by id, when its definition is known.
pub fn skill_view_for(w: &WorldSnapshot, skill_id: &str) -> Option<SkillView> {
    w.skill_defs
        .iter()
        .find(|d| d.skill_id == skill_id)
        .map(|d| skill_view(w, d))
}

/// The notice a left click on a skill-window icon raises instead of picking
/// the skill up, in the order KmMySkill::OnMouseDown checks them
/// (GameClient Skill.cpp:135-157); `None` lets the click pick it up.
pub fn pick_refusal(skill: &SkillView) -> Option<&'static str> {
    if !skill.learned {
        Some(crate::tr!("此技能没有学会，战斗技能找职业传功长老学习，生活技能找生活技能指导员学习。"))
    } else if skill.function.eq_ignore_ascii_case("LIVE") {
        Some(crate::tr!("此技能无需拿起，在生活技能窗口中可以直接使用"))
    } else if skill.level == 0 {
        Some(crate::tr!("此技能无法使用，鼠标右键点击技能加点后即可使用"))
    } else if skill.function.eq_ignore_ascii_case("BASIC") {
        Some(crate::tr!("被动技能加点后直接起效，不必拿起使用"))
    } else {
        None
    }
}

/// Points invested per skill-window tab, `GpSpc->m_TotalPoint[Kind - 1]`:
/// KmMySkill::TotalPoint (GameClient Skill.cpp:265-276) sums `m_Level` of
/// every skill whose 法术系别 is that tab, rerun on every NM_EQUIP_SKILL
/// (GameMain.cpp:1814-1817).
pub fn tab_points(w: &WorldSnapshot) -> [i64; 4] {
    let mut points = [0; 4];
    for known in &w.skills {
        let page = w
            .skill_defs
            .iter()
            .find(|d| d.skill_id == known.skill_id)
            .and_then(|d| usize::try_from(d.page).ok())
            .filter(|page| *page < points.len());
        if let Some(page) = page {
            points[page] += known.level.max(0);
        }
    }
    points
}

impl crate::SkillPanelView {
    /// Tab caption `名称(点数)`: TotalPoint rewrites every tab button as
    /// `sprintf("%s(%s)", Name, m_TotalPoint[i])` (Skill.cpp:278-285).
    ///
    /// Each caption is its own catalog template so a translation can use a
    /// short school label: the 56 px button holds 9 song12 ASCII cells, and
    /// TotalPoint itself cuts the name to 4 bytes (`Name[4] = 0`).
    pub fn tab_label(&self, index: usize) -> String {
        let p = self.tab_points.get(index).copied().unwrap_or(0);
        match (self.school, index) {
            (0, 0) => crate::tr!("武道({})", p),
            (0, 1) => crate::tr!("禅宗({})", p),
            (0, 2) => crate::tr!("密宗({})", p),
            (1, 0) => crate::tr!("咒术({})", p),
            (1, 1) => crate::tr!("符术({})", p),
            (1, 2) => crate::tr!("剑术({})", p),
            (2, 0) => crate::tr!("火系({})", p),
            (2, 1) => crate::tr!("电系({})", p),
            (2, 2) => crate::tr!("冰系({})", p),
            (_, 3) => crate::tr!("生活({})", p),
            _ => {
                let name = self.tabs.get(index).map(String::as_str).unwrap_or("");
                format!("{name}({p})")
            }
        }
    }
}
