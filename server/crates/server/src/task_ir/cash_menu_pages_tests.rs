//! The 藏珍阁 category menu without the delisted 钥匙 page
//! (user decision 2026-11-22).

use super::*;

const CASH_MENU_SCRIPT: &str = r"talk\主角\藏珍阁.txt";

fn menu_choices(player: &mut PlayerState) -> (TaskDialogueSession, String, String, Vec<DialogueChoice>) {
    let data = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../../data");
    let catalogue = TaskIrCatalogue::load(&data).expect("task IR");
    let script = catalogue.script(CASH_MENU_SCRIPT).expect("藏珍阁 menu");
    let mut session =
        TaskDialogueSession::new_detached_script(script, "cash-shop-menu".into(), player)
            .expect("detached cash menu");
    let prompt = session.start(player).expect("start cash menu");
    match prompt.message {
        Some(S2cMsg::DialogueNode {
            interaction_id,
            node_id,
            choices,
            ..
        }) => (session, interaction_id, node_id, choices),
        other => panic!("unexpected cash menu prompt: {other:#?}"),
    }
}

#[test]
fn the_cash_menu_lists_no_key_category() {
    // Arrange
    let mut player = PlayerState::default();

    // Act
    let (_, _, _, choices) = menu_choices(&mut player);

    // Assert
    let labels = choices
        .iter()
        .map(|choice| choice.label.as_str())
        .collect::<Vec<_>>();
    assert_eq!(
        labels,
        ["最新", "符纸", "丹药", "补药", "卷轴", "坐骑", "宠物", "其他"]
    );
}

#[test]
fn every_category_after_the_removed_row_still_opens_its_own_page() {
    // Arrange
    let mut player = PlayerState::default();
    let pages = ["卷轴", "坐骑", "宠物", "其他"];

    // Act
    let opened = pages
        .into_iter()
        .map(|label| {
            let (mut session, interaction_id, node_id, choices) = menu_choices(&mut player);
            let choice = choices
                .iter()
                .find(|choice| choice.label == label)
                .expect("category row");
            let completed = session
                .respond(
                    &interaction_id,
                    &node_id,
                    DialogueResponseKind::Choose,
                    &choice.id,
                    &mut player,
                )
                .expect("choose category");
            completed.effects.presentations
        })
        .collect::<Vec<_>>();

    // Assert
    let expected = pages
        .into_iter()
        .map(|label| {
            vec![TaskPresentationEvent::Panel {
                kind: xlqy3_shared::models::TaskPanelKind::Shop,
                value: format!("cash/藏珍阁/{label}"),
                npc_id: String::new(),
            }]
        })
        .collect::<Vec<_>>();
    assert_eq!(opened, expected);
}

#[test]
fn removed_cash_pages_declaration_matches_the_compiled_cash_menu() {
    let data = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../../data");
    let removed = crate::shop::removed_cash_pages(&data).expect("removed cash pages");
    let catalogue = TaskIrCatalogue::load(&data).expect("task IR");
    let script = catalogue.script(CASH_MENU_SCRIPT).expect("藏珍阁 menu");
    for page in &removed {
        let file = page
            .strip_prefix("cash/")
            .map(|p| format!(r"\Shop\{}.txt", p.replace('/', r"\")))
            .expect("cash page");
        assert!(
            !script.instructions.iter().any(|ins| {
                ins.host_name == "ShowItemShop"
                    && ins.arguments.first().and_then(IrArgument::string) == Some(file.as_str())
            }),
            "{CASH_MENU_SCRIPT} still opens removed cash page {page}"
        );
    }
}
