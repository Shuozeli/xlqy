//! XLQY 3.0 contract: cash-shop stack purchases are disabled in favor of pure 「钱」 economy.

#[test]
fn v3_disables_cash_stack_purchases() {
    assert!(!crate::v3_rules::is_cash_shop_enabled());
}
