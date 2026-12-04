//! The static login catalogue, encoded once per locale (login payload,
//! 2026-11-22).
//!
//! `S2cCatalogue` is ~1.9 MB and identical for every session of a locale,
//! so the server encodes it once at startup instead of per login, and the
//! build exports the same frames as assets
//! (`xlqy3_shared::catalogue_asset`). A session whose client loaded the
//! asset with the server's hash gets no in-band catalogue; any other session
//! (older clients, a stale or missing asset) gets the full frame as before.

use std::path::{Path, PathBuf};
use std::sync::Arc;

use anyhow::{Context, Result};
use xlqy3_shared::catalogue_asset;
use xlqy3_shared::i18n::Locale;

/// One locale's catalogue: the frame the session writer sends (it localizes
/// at the send boundary) and the hash of the bytes the client receives.
#[derive(Debug, Clone)]
pub struct LoginCatalogue {
    pub frame: Arc<Vec<u8>>,
    pub hash: u64,
}

/// The catalogue of every exported locale.
#[derive(Debug, Clone, Default)]
pub struct LoginCatalogues {
    by_locale: Vec<(Locale, LoginCatalogue)>,
}

impl LoginCatalogues {
    pub fn build(
        items: &crate::items::ItemCatalogue,
        skills: &crate::skills::SkillCatalogue,
        crafting: &crate::crafting::CraftingCatalogue,
        npc_templates: &std::collections::HashMap<
            String,
            Arc<xlqy3_shared::models::NpcTemplate>,
        >,
        task_ir: &crate::task_ir::TaskIrCatalogue,
        sprites: &crate::snapshot::ActorSpriteCatalogue,
    ) -> Self {
        let by_locale = catalogue_asset::LOCALES
            .iter()
            .map(|locale| {
                let frame = crate::snapshot::encode_catalogue_localized(
                    items,
                    skills,
                    crafting,
                    npc_templates,
                    task_ir,
                    sprites,
                    *locale,
                );
                let delivered = delivered_frame(*locale, &frame);
                let hash = catalogue_asset::content_hash(&delivered);
                (
                    *locale,
                    LoginCatalogue {
                        frame: Arc::new(frame),
                        hash,
                    },
                )
            })
            .collect();
        Self { by_locale }
    }

    pub fn get(&self, locale: Locale) -> Option<&LoginCatalogue> {
        self.by_locale
            .iter()
            .find(|(candidate, _)| *candidate == locale)
            .map(|(_, catalogue)| catalogue)
    }

    /// The in-band frame a `locale` session must receive, or `None` when its
    /// client already holds the asset with this exact hash.
    pub fn frame_for(&self, locale: Locale, client_hash: u64) -> Option<Arc<Vec<u8>>> {
        let catalogue = self.get(locale)?;
        (client_hash == 0 || client_hash != catalogue.hash).then(|| catalogue.frame.clone())
    }
}

/// The in-band catalogue frame of a `locale` session whose client holds the
/// asset `client_hash` (0 = none), or `None` when it is already current. A
/// world without precomputed catalogues (unit tests) encodes it now.
pub fn frame_for_session(
    world: &crate::world::World,
    locale: Locale,
    client_hash: u64,
) -> Option<Arc<Vec<u8>>> {
    if world.data.login_catalogues.get(locale).is_some() {
        return world.data.login_catalogues.frame_for(locale, client_hash);
    }
    Some(Arc::new(crate::snapshot::encode_catalogue_localized(
        &world.data.items,
        &world.data.skills,
        &world.data.crafting,
        &world.data.npc_templates,
        world
            .data
            .task_ir
            .as_ref()
            .expect("runtime loads task IR before accepting clients"),
        &world.data.sprites,
        locale,
    )))
}

/// The bytes a `locale` client receives for `frame` (the session writer
/// localizes every outbound frame).
fn delivered_frame(locale: Locale, frame: &[u8]) -> Vec<u8> {
    xlqy3_shared::i18n::outbound::localize_frame(locale, frame.to_vec())
}

/// Build the catalogues from a `data/` directory exactly like the runtime
/// does (same loaders, same order).
pub fn load(data: &Path) -> Result<LoginCatalogues> {
    let npc_templates = crate::world::load_npc_templates(data)?
        .into_iter()
        .map(|(id, template)| (id, Arc::new(template)))
        .collect();
    let task_ir = crate::task_ir::TaskIrCatalogue::load(data)?;
    let skills = crate::skills::SkillCatalogue::load_required(data)?;
    let items = crate::items::ItemCatalogue::load(data)?;
    // Shops register the cash-shop names on the item catalogue at runtime.
    crate::shop::ShopCatalogue::load(data, &items)?;
    let crafting = crate::crafting::CraftingCatalogue::load(data, &items)?;
    let sprites = crate::snapshot::load_sprite_catalogue(data)?;
    Ok(LoginCatalogues::build(
        &items,
        &skills,
        &crafting,
        &npc_templates,
        &task_ir,
        &sprites,
    ))
}

/// `--export-catalogue <assets>`: write `<assets>/catalogue/<locale>.fbs`
/// for every locale from `data`. Returns (path, hash, bytes) per file.
pub fn export(data: &Path, assets: &Path) -> Result<Vec<(PathBuf, u64, usize)>> {
    write_assets(&load(data)?, assets)
}

/// Write every locale of `catalogues` as `<assets>/catalogue/<locale>.fbs`.
pub fn write_assets(
    catalogues: &LoginCatalogues,
    assets: &Path,
) -> Result<Vec<(PathBuf, u64, usize)>> {
    let mut written = Vec::new();
    for (locale, catalogue) in &catalogues.by_locale {
        let delivered = delivered_frame(*locale, &catalogue.frame);
        let file = catalogue_asset::encode_asset(*locale, &delivered);
        let path = assets.join(catalogue_asset::asset_path(*locale));
        if let Some(parent) = path.parent() {
            std::fs::create_dir_all(parent)
                .with_context(|| format!("create {}", parent.display()))?;
        }
        // Write beside, then rename: a reader never sees half a file.
        let partial = path.with_extension("fbs.partial");
        std::fs::write(&partial, &file).with_context(|| format!("write {}", partial.display()))?;
        std::fs::rename(&partial, &path)
            .with_context(|| format!("install {}", path.display()))?;
        written.push((path, catalogue.hash, file.len()));
    }
    Ok(written)
}

#[cfg(test)]
#[path = "login_catalogue_tests.rs"]
mod tests;
