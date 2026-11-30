/// Original Assistant.dfm ComboBox1 order. It selects a catalogue, not an NPC.
#[derive(Clone, Copy, Debug, Default, Eq, PartialEq)]
pub enum AssistantShop {
    #[default]
    Cloth,
    Vegetables,
    Pets,
    Pawn,
    Charms,
    Wrists,
    Restaurant,
    Inn,
    Grain,
    Hats,
    Adornments,
    Meat,
    Thread,
    Weapons,
    Shoes,
    Medicine,
    Clothes,
    Sundries,
    Mounts,
}

impl AssistantShop {
    pub const ALL: [Self; 19] = [
        Self::Cloth,
        Self::Vegetables,
        Self::Pets,
        Self::Pawn,
        Self::Charms,
        Self::Wrists,
        Self::Restaurant,
        Self::Inn,
        Self::Grain,
        Self::Hats,
        Self::Adornments,
        Self::Meat,
        Self::Thread,
        Self::Weapons,
        Self::Shoes,
        Self::Medicine,
        Self::Clothes,
        Self::Sundries,
        Self::Mounts,
    ];

    pub fn title(self) -> &'static str {
        match self {
            Self::Cloth => crate::tr!("布料"),
            Self::Vegetables => crate::tr!("菜店"),
            Self::Pets => crate::tr!("宠物"),
            Self::Pawn => crate::tr!("当铺"),
            Self::Charms => "符纸",
            Self::Wrists => crate::tr!("护腕"),
            Self::Restaurant => crate::tr!("酒楼"),
            Self::Inn => crate::tr!("客栈"),
            Self::Grain => crate::tr!("粮店"),
            Self::Hats => crate::tr!("帽子"),
            Self::Adornments => crate::tr!("佩戴"),
            Self::Meat => crate::tr!("肉铺"),
            Self::Thread => crate::tr!("丝线"),
            Self::Weapons => crate::tr!("武器"),
            Self::Shoes => crate::tr!("鞋子"),
            Self::Medicine => crate::tr!("药铺"),
            Self::Clothes => crate::tr!("衣服"),
            Self::Sundries => crate::tr!("杂货"),
            Self::Mounts => crate::tr!("坐骑"),
        }
    }

    pub fn catalogue_id(self) -> String {
        crate::tr!("normal/杭州城/{}", self.title())
    }
}
