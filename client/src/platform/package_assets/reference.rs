use std::path::PathBuf;

use super::AssetError;

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum ActorCategory {
    Enemy,
    Npc,
    Pet,
    Summon,
}

impl ActorCategory {
    fn directory(self) -> &'static str {
        match self {
            Self::Enemy => "enemies",
            Self::Npc => "npcs",
            Self::Pet => "pets",
            Self::Summon => "summons",
        }
    }
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum AssetReference<'a> {
    /// The ID in the versioned source registry, not its disk path.
    RegistryId(&'a str),
    /// A source-map or UI path, e.g. `assets/ui/...` or `/png/source/tile/...`.
    Static(&'a str),
    /// Immutable actor atlas. Dynamic player/mount compositing is separate.
    ActorSheet(ActorCategory, &'a str),
}

impl<'a> AssetReference<'a> {
    /// Shared URI form for Bevy and egui package loaders. Generated sprite,
    /// player and mount frames are intentionally unsupported here.
    pub fn from_package_uri(uri: &'a str) -> Result<Self, AssetError> {
        let path = uri
            .strip_prefix("xlqy://")
            .ok_or(AssetError::InvalidReference)?;
        let (kind, value) = path.split_once('/').ok_or(AssetError::InvalidReference)?;
        match kind {
            "asset" => {
                safe_registry_id(value)?;
                Ok(Self::RegistryId(value))
            }
            "static" => {
                static_path(value)?;
                Ok(Self::Static(value))
            }
            "sheet" => {
                // `.png` names the image loader for Bevy, like generated frames.
                let value = value
                    .strip_suffix(".png")
                    .ok_or(AssetError::InvalidReference)?;
                let (category, id) = value.split_once('/').ok_or(AssetError::InvalidReference)?;
                let category = match category {
                    "enemies" => ActorCategory::Enemy,
                    "npcs" => ActorCategory::Npc,
                    "pets" => ActorCategory::Pet,
                    "summons" => ActorCategory::Summon,
                    _ => return Err(AssetError::InvalidReference),
                };
                sheet_path(category, id)?;
                Ok(Self::ActorSheet(category, id))
            }
            _ => Err(AssetError::InvalidReference),
        }
    }
}

pub(crate) fn safe_relative_path(raw: &str) -> Result<PathBuf, AssetError> {
    if raw.is_empty()
        || raw.starts_with('/')
        || raw.contains('\\')
        || raw.contains('%')
        || raw.contains('?')
        || raw.contains('#')
        || raw.contains(':')
        || raw.chars().any(char::is_control)
        || raw
            .split('/')
            .any(|segment| segment.is_empty() || segment == "." || segment == "..")
    {
        return Err(AssetError::InvalidReference);
    }
    Ok(PathBuf::from(raw))
}

pub(crate) fn safe_registry_id(id: &str) -> Result<(), AssetError> {
    safe_relative_path(id).map(|_| ())
}

pub(crate) fn static_path(reference: &str) -> Result<PathBuf, AssetError> {
    if reference.starts_with("//") || reference.contains("://") {
        return Err(AssetError::InvalidReference);
    }
    let source = reference.strip_prefix('/').unwrap_or(reference);
    let relative = if let Some(path) = source.strip_prefix("png/source/image/") {
        format!("img/{path}")
    } else if let Some(path) = source.strip_prefix("png/source/tile/") {
        format!("tiles/{path}")
    } else if let Some(path) = source.strip_prefix("assets/") {
        path.to_owned()
    } else if let Some(path) = source.strip_prefix("static/") {
        path.to_owned()
    } else if reference.starts_with('/') {
        return Err(AssetError::InvalidReference);
    } else {
        reference.to_owned()
    };
    safe_relative_path(&relative)
}

pub(crate) fn sheet_path(category: ActorCategory, id: &str) -> Result<PathBuf, AssetError> {
    if id.is_empty() || id.len() > 64 || !id.bytes().all(|byte| byte.is_ascii_alphanumeric()) {
        return Err(AssetError::InvalidReference);
    }
    Ok(PathBuf::from(category.directory())
        .join("sheets")
        .join(format!("{id}.png")))
}
