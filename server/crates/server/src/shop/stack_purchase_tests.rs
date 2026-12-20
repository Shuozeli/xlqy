//! XLQY 3.0 contract: classic 藏珍阁 settles strictly in pure 「钱」 (never 元宝)
//! and never sells Category-C core progression assets.

#[test]
fn v3_classic_treasury_uses_pure_money_and_delists_core_assets() {
    assert!(crate::v3_rules::is_cash_shop_enabled());
    let cfg = crate::v3_config::current();
    assert!(!cfg.economy.currency.allow_bound_currency);
    assert!(cfg.utility_shop_item("滤鼎催化液").is_some());
    assert!(cfg.utility_shop_item("强化宝石").is_none());
    assert!(cfg.utility_shop_item("神器碎片").is_none());
    assert!(cfg.utility_shop_item("天兽令").is_none());
}
