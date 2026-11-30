use xlqy_core::i18n::{text::contains_cjk, with_ui_locale, Locale};
use xlqy_core::{build_view, reduce, ScreenMode, SystemOption, UiEvent, UiModel, WindowId};

#[test]
fn source_system_panel_projects_all_twenty_five_typed_options() {
    let mut model = UiModel::default();
    reduce(&mut model, UiEvent::OpenWindow(WindowId::System));
    let view = build_view(&model, &Default::default());
    let system = view.system.expect("open system projection");
    assert_eq!(system.options.len(), 26);
    assert_eq!(system.options[0].label, "单句聊天");
    assert!(system.options[0].checked);
    assert_eq!(system.options[16].label, "自动吃药开关");
    assert!(!system.options[16].checked);
    assert_eq!(system.options[24].label, "显示小地图");
    // The port's own option after the source 25: 发送错误报告, default on.
    assert_eq!(system.options[25].label, "发送错误报告");
    assert!(system.options[25].checked);
}

#[test]
fn error_reports_option_keeps_the_index_the_page_reads() {
    // Arrange
    let option = SystemOption::ErrorReports;

    // Act
    let index = option.index();

    // Assert: client/web/observe/src/policy.js ERROR_REPORTS_OPTION.
    assert_eq!(index, 25);
}

#[test]
fn error_reports_toggle_is_local_and_switches_off() {
    // Arrange
    let mut model = UiModel::default();

    // Act
    let actions = reduce(
        &mut model,
        UiEvent::ToggleSystemOption(SystemOption::ErrorReports),
    );

    // Assert
    assert!(actions.is_empty());
    assert!(!model.system_options[SystemOption::ErrorReports.index()]);
}

#[test]
fn option_and_screen_mode_interactions_are_local_and_typed() {
    let mut model = UiModel::default();
    let before = model.system_options[SystemOption::MinimapNpcs.index()];
    assert!(reduce(
        &mut model,
        UiEvent::ToggleSystemOption(SystemOption::MinimapNpcs)
    )
    .is_empty());
    assert_eq!(
        model.system_options[SystemOption::MinimapNpcs.index()],
        !before
    );
    assert!(reduce(&mut model, UiEvent::SetScreenMode(ScreenMode::Windowed)).is_empty());
    assert_eq!(model.screen_mode, ScreenMode::Windowed);
}

#[test]
fn english_system_panel_labels_are_translated_and_fit_their_slot() {
    // Arrange
    let mut model = UiModel::default();
    reduce(&mut model, UiEvent::OpenWindow(WindowId::System));

    // Act
    let view = with_ui_locale(Locale::En, || build_view(&model, &Default::default()));

    // Assert: the label slot is 106 px, 17 song12 ASCII cells.
    let system = view.system.expect("open system projection");
    assert_eq!(system.locale, Locale::En);
    let bad: Vec<&str> = system
        .options
        .iter()
        .map(|option| option.label)
        .filter(|label| contains_cjk(label) || label.chars().count() > 17)
        .collect();
    assert!(bad.is_empty(), "untranslated or too wide: {bad:?}");
    assert_eq!(system.options[4].label, "Music Toggle");
}

#[test]
fn confirm_item_sale_option_gates_shop_sell_behind_confirmation_modal() {
    let mut model = UiModel::default();
    model.system_options[SystemOption::ConfirmItemSale.index()] = true;

    let actions = reduce(
        &mut model,
        UiEvent::ShopSellRequested {
            shop_id: "shop-1".into(),
            npc_id: "npc-1".into(),
            bag_slot: 3,
            quantity: 2,
        },
    );
    assert!(actions.is_empty());
    assert!(model.modal.is_some());

    let confirmed = reduce(&mut model, UiEvent::ModalConfirm);
    assert_eq!(
        confirmed,
        vec![xlqy_core::ServerAction::SellItem {
            shop_id: "shop-1".into(),
            npc_id: "npc-1".into(),
            bag_slot: 3,
            quantity: 2,
        }]
    );
    assert!(model.modal.is_none());
}
