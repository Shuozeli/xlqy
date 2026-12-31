use super::links::*;
use super::places::Here;

/// The 《序言》 log text as the original wrote it: the name is only coloured,
/// the step lists nobody.
const PROLOGUE: &str = "初到杭州，少不更事。巧遇故人<color=10,250,200>韩闯[30,143</color>]!谁料到";

fn quest<'a>(quest: &'a str, requirement: &'a str, description: &'a str) -> QuestText<'a> {
    QuestText { quest, npc: "", requirement, description }
}

fn links(lines: Vec<Vec<TextRun>>) -> Vec<(String, LinkTarget)> {
    let mut found: Vec<(String, LinkTarget)> = Vec::new();
    for run in lines.into_iter().flatten() {
        let Some(link) = run.link else { continue };
        match found.last_mut() {
            Some((text, last)) if *last == link => text.push_str(&run.text),
            _ => found.push((run.text, link)),
        }
    }
    found
}

fn at(map: &str) -> Here<'_> {
    Here { map, pos: (1_000.0, 1_000.0) }
}

fn walk(link: &LinkTarget, map: &str) -> (String, Option<(i32, i32)>) {
    match link.destination(at(map), None) {
        Destination::Walk { map, point, .. } => (map, point.map(cell_of)),
        Destination::Say(why) => panic!("{why}"),
    }
}

#[test]
fn the_prologue_links_han_chuang_in_the_text_itself() {
    // Act
    let found = links(quest("序言", "", PROLOGUE).description_lines());

    // Assert: the name with its cell is one link to the man in 杭州城.
    let [(text, link)] = &found[..] else { panic!("{found:?}") };
    assert_eq!(text, "韩闯[30,143]");
    assert_eq!((link.kind, link.name.as_str()), (LinkKind::Person, "韩闯"));
    assert_eq!(walk(link, "杭州城"), ("杭州城".into(), Some((30, 143))));
}

#[test]
fn the_text_and_its_colours_stay_as_they_were() {
    // Act
    let lines = quest("序言", "", "第一行<BR><color=1,2,3>韩闯</color>在<仙侣奇缘II>").description_lines();

    // Assert
    let text = |line: &[TextRun]| line.iter().map(|run| run.text.as_str()).collect::<String>();
    assert_eq!(lines.len(), 2);
    assert_eq!(text(&lines[1]), "韩闯在<仙侣奇缘II>");
    assert_eq!((lines[1][0].color, lines[1][1].color), (Some([1, 2, 3]), None));
}

#[test]
fn a_namesake_is_chosen_by_the_quest_then_by_the_map() {
    // 他乡故知 plays in 江陵府: 韩闯's own script there has the quest.
    let second = links(quest("他乡故知", "帮助<color=1,2,3>韩闯</color>杀死周围夜叉.", "").requirement_lines());
    assert_eq!(walk(&second[0].1, "杭州城").0, "江陵府");

    // No quest tells: the closest one, on this map first.
    let anywhere = links(quest("", "去找<color=1,2,3>韩闯</color>", "").requirement_lines());
    assert_eq!(anywhere[0].1.map, None);
    assert_eq!(walk(&anywhere[0].1, "杭州城").0, "杭州城");
    assert_eq!(walk(&anywhere[0].1, "江陵府").0, "江陵府");
}

#[test]
fn a_cell_after_a_map_is_a_place_on_that_map() {
    // Act
    let found = links(quest("", "去太湖[33，261]找一号", "").requirement_lines());

    // Assert
    assert_eq!(found[0].0, "太湖[33，261]");
    assert_eq!(walk(&found[0].1, "杭州城"), ("太湖".into(), Some((33, 261))));
}

#[test]
fn a_bare_cell_after_a_map_counts_and_a_bare_number_does_not() {
    let found = links(quest("", "听说杭州城81，115附近有鬼，要10，20个", "").requirement_lines());
    assert_eq!(found.len(), 1);
    assert_eq!(found[0].0, "杭州城81，115");
}

#[test]
fn a_cell_alone_is_on_the_map_named_before() {
    let found = links(quest("", "到七星洞(126,22)去，再到(44,262)", "").requirement_lines());
    assert_eq!(found[1].1.map.as_deref(), Some("七星洞"));
    assert_eq!(walk(&found[1].1, "七星洞"), ("七星洞".into(), Some((44, 262))));
}

#[test]
fn a_thing_that_holds_a_name_is_no_link() {
    let found = links(quest("", "收集10个<color=1,2,3>山羊毛</color>", "").requirement_lines());
    assert!(found.iter().all(|(text, _)| text != "山羊"), "{found:?}");
}

#[test]
fn a_monster_that_lives_all_over_this_map_is_named_or_walked_to_in_view() {
    // Arrange
    let link = links(quest("", "到巫山杀死<color=1,2,3>黑熊</color>", "").requirement_lines())
        .into_iter()
        .find(|(text, _)| text == "黑熊")
        .expect("a link")
        .1;
    let here = at(link.map.as_deref().unwrap_or("巫山"));

    // Act
    let unseen = link.destination(here, None);
    let seen = link.destination(here, Some((500.0, 600.0)));

    // Assert
    assert!(matches!(&unseen, Destination::Say(text) if text.contains("黑熊")), "{unseen:?}");
    assert!(matches!(seen, Destination::Walk { point: Some((500.0, 600.0)), .. }), "{seen:?}");
}

#[test]
fn people_of_the_step_come_first_and_only_once() {
    // Arrange
    let quest = QuestText { quest: "", npc: "朱妮", requirement: "帮朱妮把信交给<color=1,2,3>慧海禅师</color>", description: "" };

    // Act
    let people: Vec<String> = quest.people().into_iter().map(|link| link.name).collect();

    // Assert
    assert_eq!(people, ["朱妮", "慧海禅师"]);
}
