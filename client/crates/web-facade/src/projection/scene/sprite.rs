//! Sprite keys of the scene: which package sheet (and mobile single-frame
//! sprite) draws an entity or a mount, decided from the typed sprite
//! descriptors (`entity.sprite`, else the login `entity_visuals` registry).

use xlqy_core::world::{Entity, Sprite, SpriteAction, WorldSnapshot};

// Source CHR action names (identity keys of the typed sprite descriptors,
// never shown), most specific first.
pub(super) const STAND: &str = "站立";
pub(super) const RUN: [&str; 4] = ["跑步", "跑", "行走", "走"];
pub(super) const ATTACK: [&str; 5] = ["攻01", "攻击1", "攻击", "攻02", "法术"];
pub(super) const MOUNT_STAND: [&str; 2] = ["骑站", STAND];
pub(super) const MOUNT_RUN: [&str; 3] = ["骑行", "跑步", "跑"];

/// A sheet reference as a site-relative package path (`static/...`).
pub(super) fn normalize_sheet(raw: &str) -> String {
    let trimmed = raw.trim().trim_start_matches('/');
    if trimmed.is_empty() || trimmed.starts_with("static/") {
        return trimmed.to_owned();
    }
    if let Some((category, id)) = trimmed
        .strip_prefix("sprite/")
        .and_then(|rest| rest.split_once('/'))
    {
        if matches!(category, "enemies" | "npcs" | "pets" | "summons") && !id.is_empty() {
            let stem = id.strip_suffix(".png").unwrap_or(id);
            return format!("static/{category}/sheets/{stem}.png");
        }
    }
    if trimmed.starts_with("player/") || trimmed.starts_with("mount/") {
        return trimmed.to_owned();
    }
    let sheets = [
        "enemies/sheets/",
        "npcs/sheets/",
        "pets/sheets/",
        "summons/sheets/",
        "mounts/sheets/",
    ];
    if sheets.iter().any(|prefix| trimmed.starts_with(prefix)) {
        return format!("static/{trimmed}");
    }
    trimmed.to_owned()
}

/// The sheet of the first named action that has its own atlas.
pub(super) fn action_sheet(sprite: &Sprite, names: &[&str]) -> String {
    names
        .iter()
        .find_map(|target| {
            sprite
                .actions
                .iter()
                .find(|action| action.name == *target && !action.frame_base.is_empty())
        })
        .map_or_else(String::new, |action| normalize_sheet(&action.frame_base))
}

/// The typed sprite descriptor that draws `entity`.
pub(super) fn sprite_of<'a>(entity: &'a Entity, world: &'a WorldSnapshot) -> Option<&'a Sprite> {
    let key = xlqy_core::world::entity_visual_key(&entity.kind, &entity.chr_file);
    entity
        .sprite
        .as_ref()
        .or_else(|| world.entity_visuals.get(&key))
}

/// The stand action (`站立`), else the first.
pub(super) fn stand_action(sprite: &Sprite) -> Option<&SpriteAction> {
    sprite
        .actions
        .iter()
        .find(|action| action.name == STAND)
        .or_else(|| sprite.actions.first())
}

/// The stand sheet of a descriptor.
pub(super) fn stand_sheet(sprite: &Sprite) -> String {
    if !sprite.frame_base.is_empty() {
        return normalize_sheet(&sprite.frame_base);
    }
    stand_action(sprite).map_or_else(String::new, |action| normalize_sheet(&action.frame_base))
}

/// The mobile single-frame sprite of a sheet (`art/e/<id>.webp`, …).
pub(super) fn mobile_sprite(sprite: &Sprite) -> String {
    let raw = if !sprite.frame_base.is_empty() {
        sprite.frame_base.as_str()
    } else {
        sprite
            .actions
            .first()
            .map_or("", |action| action.frame_base.as_str())
    };
    let path = raw.trim_start_matches('/');
    let path = path.strip_prefix("static/").unwrap_or(path);
    [
        ("enemies/sheets/", "e"),
        ("npcs/sheets/", "n"),
        ("pets/sheets/", "pet"),
    ]
    .iter()
    .find_map(|(prefix, short)| {
        let stem = path.strip_prefix(prefix)?.strip_suffix(".png")?;
        Some(format!("art/{short}/{stem}.webp"))
    })
    .unwrap_or_default()
}

/// Frame geometry of the stand action, falling back to the descriptor.
pub(super) struct Geometry {
    pub fw: u32,
    pub fh: u32,
    pub dirs: u8,
    pub frames: u16,
    pub cx: i32,
    pub cy: i32,
    pub frame_ms: u32,
}

pub(super) fn geometry(sprite: Option<&Sprite>) -> Geometry {
    let stand = sprite.and_then(stand_action);
    let sized = stand.filter(|action| action.fw > 0.0 && action.fh > 0.0);
    let pick = |own: Option<f32>, base: Option<f32>| own.or(base).unwrap_or(0.0);
    Geometry {
        fw: pick(sized.map(|a| a.fw), sprite.map(|s| s.fw)).max(0.0) as u32,
        fh: pick(sized.map(|a| a.fh), sprite.map(|s| s.fh)).max(0.0) as u32,
        dirs: stand
            .filter(|a| a.dirs > 0)
            .map(|a| a.dirs)
            .or_else(|| sprite.map(|s| s.dirs))
            .unwrap_or(1)
            .clamp(1, 8) as u8,
        frames: stand
            .filter(|a| a.frames > 0)
            .map(|a| a.frames)
            .or_else(|| sprite.map(|s| s.frames))
            .unwrap_or(1)
            .clamp(1, 128) as u16,
        cx: pick(sized.map(|a| a.cx), sprite.map(|s| s.cx)).round() as i32,
        cy: pick(sized.map(|a| a.cy), sprite.map(|s| s.cy)).round() as i32,
        frame_ms: stand
            .filter(|a| a.frame_ms > 0)
            .map(|a| a.frame_ms)
            .or_else(|| sprite.map(|s| s.frame_ms))
            .unwrap_or(160)
            .clamp(40, 2_000) as u32,
    }
}
