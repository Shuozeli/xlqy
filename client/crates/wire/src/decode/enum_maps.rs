use crate::proto::wrapper::xlqy3::proto as p;
use xlqy_core::view::{Gender, ItemKind};
use xlqy_core::world::*;
use xlqy_core::{SkillPresentationKind, VendingCommand};

pub(super) fn vending_command(value: p::VendingCommand) -> VendingCommand {
    match value.0 {
        1 => VendingCommand::SetAdvertisement,
        2 => VendingCommand::Start,
        3 => VendingCommand::Stop,
        4 => VendingCommand::View,
        5 => VendingCommand::SetPrice,
        6 => VendingCommand::Buy,
        7 => VendingCommand::ViewWords,
        8 => VendingCommand::PostWord,
        9 => VendingCommand::DeleteWord,
        _ => VendingCommand::Unspecified,
    }
}

// ── enum bridges (fbs discriminant → core enum) ──
// fbs Gender: 0=Unspecified,1=Male,2=Female. Core: Male|Female (default Male).
pub(super) fn gender(v: u8) -> Gender {
    if v == 2 {
        Gender::Female
    } else {
        Gender::Male
    }
}

pub(super) fn shop_kind(value: p::ShopKind) -> Option<ShopKind> {
    match value {
        p::ShopKind::Normal => Some(ShopKind::Normal),
        p::ShopKind::Cash => Some(ShopKind::Cash),
        _ => None,
    }
}

pub(super) fn shop_currency(value: p::ShopCurrency) -> Option<ShopCurrency> {
    match value {
        p::ShopCurrency::Gold => Some(ShopCurrency::Gold),
        p::ShopCurrency::ItemGold => Some(ShopCurrency::ItemGold),
        _ => None,
    }
}

pub(super) fn task_panel_kind(value: p::TaskPanelKind) -> Option<TaskPanelKind> {
    match value {
        p::TaskPanelKind::Shop => Some(TaskPanelKind::Shop),
        p::TaskPanelKind::Store => Some(TaskPanelKind::Store),
        p::TaskPanelKind::TopTen => Some(TaskPanelKind::TopTen),
        p::TaskPanelKind::Equipment => Some(TaskPanelKind::Equipment),
        p::TaskPanelKind::Help => Some(TaskPanelKind::Help),
        p::TaskPanelKind::Revive => Some(TaskPanelKind::Revive),
        p::TaskPanelKind::RevivePet => Some(TaskPanelKind::RevivePet),
        p::TaskPanelKind::TamePet => Some(TaskPanelKind::TamePet),
        _ => None,
    }
}
// fbs ItemKind ItemHat=0..ItemObj=15 lines up 1:1 with core Hat..Obj; else Unknown.
pub(super) fn item_kind(v: u8) -> ItemKind {
    use ItemKind::*;
    match v {
        0 => Hat,
        1 => Adorn,
        2 => Ring,
        3 => Wrist,
        4 => Cloth,
        5 => Shoes,
        6 => Weapon,
        7 => Mount,
        8 => Pet,
        9 => Gem,
        10 => Material,
        11 => Food,
        12 => PetFood,
        13 => Charm,
        14 => Task,
        15 => Obj,
        _ => Unknown,
    }
}

pub(super) fn ascension_class(value: p::AscensionClass) -> AscensionClass {
    match value {
        p::AscensionClass::Mortal => AscensionClass::Mortal,
        p::AscensionClass::First => AscensionClass::First,
        p::AscensionClass::Second => AscensionClass::Second,
        p::AscensionClass::Third => AscensionClass::Third,
        p::AscensionClass::Fourth => AscensionClass::Fourth,
        p::AscensionClass::Fifth => AscensionClass::Fifth,
        _ => AscensionClass::Unspecified,
    }
}

pub(super) fn skill_activation(value: p::SkillActivationStorage) -> SkillActivation {
    match value {
        p::SkillActivationStorage::Active => SkillActivation::Active,
        p::SkillActivationStorage::Passive => SkillActivation::Passive,
        p::SkillActivationStorage::LifeOperation => SkillActivation::LifeOperation,
        _ => SkillActivation::Unspecified,
    }
}

pub(super) fn skill_function(value: p::SkillFunctionStorage) -> SkillFunction {
    match value {
        p::SkillFunctionStorage::Basic => SkillFunction::Basic,
        p::SkillFunctionStorage::Enhance => SkillFunction::Enhance,
        p::SkillFunctionStorage::Recover => SkillFunction::Recover,
        p::SkillFunctionStorage::Attack => SkillFunction::Attack,
        p::SkillFunctionStorage::Rebound => SkillFunction::Rebound,
        p::SkillFunctionStorage::Immunity => SkillFunction::Immunity,
        p::SkillFunctionStorage::Lower => SkillFunction::Lower,
        p::SkillFunctionStorage::Relive => SkillFunction::Relive,
        p::SkillFunctionStorage::Turn => SkillFunction::Turn,
        p::SkillFunctionStorage::Append => SkillFunction::Append,
        p::SkillFunctionStorage::Summon => SkillFunction::Summon,
        p::SkillFunctionStorage::Catch => SkillFunction::Catch,
        p::SkillFunctionStorage::Live => SkillFunction::Live,
        _ => SkillFunction::Unspecified,
    }
}

pub(super) fn skill_target(value: p::SkillTargetStorage) -> SkillTarget {
    match value {
        p::SkillTargetStorage::SelfOrCasterArea => SkillTarget::SelfOrCasterArea,
        p::SkillTargetStorage::Entity => SkillTarget::Entity,
        p::SkillTargetStorage::PointOrArea => SkillTarget::PointOrArea,
        _ => SkillTarget::Unspecified,
    }
}

pub(super) fn skill_delivery(value: p::SkillDeliveryStorage) -> SkillDelivery {
    match value {
        p::SkillDeliveryStorage::Owner => SkillDelivery::Owner,
        p::SkillDeliveryStorage::SingleTrace => SkillDelivery::SingleTrace,
        p::SkillDeliveryStorage::MultiTrace => SkillDelivery::MultiTrace,
        p::SkillDeliveryStorage::SingleLock => SkillDelivery::SingleLock,
        p::SkillDeliveryStorage::MeleeLockRegion => SkillDelivery::MeleeLockRegion,
        p::SkillDeliveryStorage::FixedRegion => SkillDelivery::FixedRegion,
        p::SkillDeliveryStorage::OwnerRegionEightDirection => {
            SkillDelivery::OwnerRegionEightDirection
        }
        p::SkillDeliveryStorage::SingleSectorRegionEightDirection => {
            SkillDelivery::SingleSectorRegionEightDirection
        }
        p::SkillDeliveryStorage::RandomMultiVerticalFallRegion => {
            SkillDelivery::RandomMultiVerticalFallRegion
        }
        p::SkillDeliveryStorage::RandomMultiSlopeFallRegion => {
            SkillDelivery::RandomMultiSlopeFallRegion
        }
        p::SkillDeliveryStorage::DelayedRandomMultiRegion => {
            SkillDelivery::DelayedRandomMultiRegion
        }
        p::SkillDeliveryStorage::DelayedMultiLineRegion => SkillDelivery::DelayedMultiLineRegion,
        p::SkillDeliveryStorage::DelayedMultiSectorRegion => {
            SkillDelivery::DelayedMultiSectorRegion
        }
        p::SkillDeliveryStorage::DelayedPersistentWallRegion => {
            SkillDelivery::DelayedPersistentWallRegion
        }
        p::SkillDeliveryStorage::LockVerticalFall => SkillDelivery::LockVerticalFall,
        p::SkillDeliveryStorage::CircleFly => SkillDelivery::CircleFly,
        _ => SkillDelivery::Unspecified,
    }
}

pub(super) fn entity_interaction(value: p::EntityInteraction) -> EntityInteraction {
    match value {
        p::EntityInteraction::Talk => EntityInteraction::Talk,
        p::EntityInteraction::PassiveAttack => EntityInteraction::PassiveAttack,
        p::EntityInteraction::ActiveAttack => EntityInteraction::ActiveAttack,
        p::EntityInteraction::Item => EntityInteraction::Item,
        p::EntityInteraction::Dig => EntityInteraction::Dig,
        p::EntityInteraction::Gather => EntityInteraction::Gather,
        _ => EntityInteraction::Unspecified,
    }
}

/// Semantic WuXing (Unspecified=0, None=1, Metal..Earth=2..6) back to the
/// source `KmObj::m_WuXing` index the name label uses (0 none, 1..5 金木水火土).
pub(super) fn source_wu_xing(value: p::WuXing) -> u8 {
    match value.0 {
        2..=6 => value.0 - 1,
        _ => 0,
    }
}

pub(super) fn monster_grade(value: p::MonsterGrade) -> MonsterGrade {
    match value {
        p::MonsterGrade::White => MonsterGrade::White,
        p::MonsterGrade::Green => MonsterGrade::Green,
        p::MonsterGrade::Blue => MonsterGrade::Blue,
        p::MonsterGrade::Purple => MonsterGrade::Purple,
        p::MonsterGrade::Gold => MonsterGrade::Gold,
        _ => MonsterGrade::Unspecified,
    }
}

pub(super) fn boss_kind(value: p::BossKind) -> BossKind {
    match value {
        p::BossKind::NotBoss => BossKind::NotBoss,
        p::BossKind::Boss => BossKind::Boss,
        _ => BossKind::Unspecified,
    }
}

pub(super) fn skill_presentation_kind(value: p::SkillPresentationKind) -> SkillPresentationKind {
    match value {
        p::SkillPresentationKind::Released => SkillPresentationKind::Released,
        p::SkillPresentationKind::Retired => SkillPresentationKind::Retired,
        p::SkillPresentationKind::ActorEffect => SkillPresentationKind::ActorEffect,
        p::SkillPresentationKind::Preparing => SkillPresentationKind::Preparing,
        p::SkillPresentationKind::Cancelled => SkillPresentationKind::Cancelled,
        _ => SkillPresentationKind::Unspecified,
    }
}

pub(super) fn s(o: Option<&str>) -> String {
    o.unwrap_or("").to_string()
}
