mod manifests;

pub use manifests::{
    embedded_manifests, png_references, skill_effect_sets, weather_declarations, SkillEffectSet,
    WeatherDeclaration,
};

#[cfg(test)]
mod npc_magic_vfx_tests;
