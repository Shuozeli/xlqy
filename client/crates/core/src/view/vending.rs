//! 摆摊 (vending) window projections.

#[derive(Clone, PartialEq, Debug, Default)]
pub struct VendingSellerView {
    pub seller_id: String,
    pub advertisement: String,
    pub on_sale: bool,
}

#[derive(Clone, PartialEq, Debug, Default)]
pub struct VendingBuyerView {
    pub seller_id: String,
    pub seller_name: String,
    pub advertisement: String,
}

#[derive(Clone, PartialEq, Debug, Default)]
pub struct VendingMessagesView {
    pub seller_id: String,
    pub seller_name: String,
    pub viewer_name: String,
    pub words: Vec<crate::VendingWord>,
    pub draft: String,
    pub selected: usize,
    pub owner: bool,
}
