//! XLQY 3.0 contract: exp pills are granted in starter pack (3x), not sold via 藏珍阁.

#[test]
fn v3_disables_cash_exp_pill_sales() {
    assert!(!crate::v3_rules::is_cash_shop_enabled());
}
