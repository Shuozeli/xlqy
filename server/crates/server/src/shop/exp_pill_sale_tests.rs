//! XLQY 3.0 contract: exp pills are granted in starter pack (3x), not sold via 藏珍阁.

#[test]
fn v3_treasury_never_sells_exp_pills() {
    let cfg = crate::v3_config::current();
    assert!(cfg.utility_shop_item("经验丹").is_none());
    assert!(cfg.utility_shop_item("托管丹").is_none());
}
