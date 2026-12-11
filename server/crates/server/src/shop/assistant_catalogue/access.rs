use super::super::{ShopCatalogue, ShopDefinition, ShopError, ShopKind};

/// Transactions must use the current server map rule even if a catalogue was
/// opened in a city earlier. No client city name or prior open grants access.
pub fn authorize_assistant_transaction<'a>(
    shops: &'a ShopCatalogue,
    map_pk_mode: Option<u8>,
    shop_id: &str,
) -> Result<&'a ShopDefinition, ShopError> {
    match map_pk_mode {
        Some(0) => assistant_catalogue(shops, shop_id),
        Some(_) => Err(ShopError("normal-shop-disabled-outside-city")),
        None => Err(ShopError("unknown-map")),
    }
}

/// Assistant.dfm ComboBox1 -> Assistant.cpp ComboBox1Change loads a local
/// Hangzhou catalogue even outside the city. Browsing does not authorize a
/// transaction: session::authorize_shop still enforces the actual map's rule.
pub fn assistant_catalogue<'a>(
    shops: &'a ShopCatalogue,
    shop_id: &str,
) -> Result<&'a ShopDefinition, ShopError> {
    let shop = shops.shop(shop_id).ok_or(ShopError("unknown-shop"))?;
    let source_categories = [
        xlqy3_shared::tr!("布料"),
        xlqy3_shared::tr!("菜店"),
        "宠物",
        xlqy3_shared::tr!("当铺"),
        "符纸",
        xlqy3_shared::tr!("护腕"),
        xlqy3_shared::tr!("酒楼"),
        xlqy3_shared::tr!("客栈"),
        xlqy3_shared::tr!("粮店"),
        xlqy3_shared::tr!("帽子"),
        xlqy3_shared::tr!("佩戴"),
        xlqy3_shared::tr!("肉铺"),
        xlqy3_shared::tr!("丝线"),
        xlqy3_shared::tr!("武器"),
        xlqy3_shared::tr!("鞋子"),
        xlqy3_shared::tr!("药铺"),
        xlqy3_shared::tr!("衣服"),
        xlqy3_shared::tr!("杂货"),
        xlqy3_shared::tr!("坐骑"),
    ];
    if shop.kind != ShopKind::Normal
        || shop.area != "杭州城"
        || !source_categories.contains(&shop.name.as_str())
        || shop.id != xlqy3_shared::tr!("normal/杭州城/{}", shop.name)
    {
        return Err(ShopError("not-assistant-shop"));
    }
    Ok(shop)
}
