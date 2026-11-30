use crate::ItemInstance;

#[derive(Clone, Copy, Debug, Default, Eq, PartialEq)]
pub enum ItemContainer {
    #[default]
    Equipment,
    Bag,
    Storage,
    Sale,
    Craft,
    Trade,
}

impl ItemContainer {
    pub const ALL: [Self; 6] = [
        Self::Equipment,
        Self::Bag,
        Self::Storage,
        Self::Sale,
        Self::Craft,
        Self::Trade,
    ];
    pub fn title(self) -> &'static str {
        match self {
            Self::Equipment => crate::tr!("装备栏"),
            Self::Bag => crate::tr!("包裹栏"),
            Self::Storage => crate::tr!("仓库栏"),
            Self::Sale => crate::tr!("摆摊栏"),
            Self::Craft => crate::tr!("合成栏"),
            Self::Trade => crate::tr!("交易栏"),
        }
    }
}

/// Captures the selected instance, not a positional list row or a display name.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct ItemSelection {
    pub container: ItemContainer,
    pub item: ItemInstance,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum ItemOperation {
    Use,
    Sell,
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub enum ItemListEvent {
    SelectShop(super::AssistantShop),
    Container(ItemContainer),
    Select(ItemSelection),
    Activate {
        operation: ItemOperation,
        expected: ItemSelection,
    },
}

#[derive(Clone, Debug, Default, Eq, PartialEq)]
pub struct ItemListModel {
    pub selected_shop: super::AssistantShop,
    pub container: ItemContainer,
    pub selected: Option<ItemSelection>,
    pub feedback: String,
    /// Shop.cpp:218-227 `ShowMessage` refusals; the reducer moves this into
    /// the shared message modal.
    pub notice: Option<String>,
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct ItemRow {
    pub selection: ItemSelection,
    pub columns: [String; 9],
    pub selected: bool,
}

#[derive(Clone, Debug, Default, Eq, PartialEq)]
pub struct ItemListView {
    pub selected_shop: super::AssistantShop,
    pub container: ItemContainer,
    pub rows: Vec<ItemRow>,
    pub selected: Option<ItemSelection>,
    pub feedback: String,
}

pub const ITEM_COLUMNS: [&str; 9] = [
    "名称", "类型", "数量", "等级", "价格", "品质", "五行", "耐久", "说明",
];
