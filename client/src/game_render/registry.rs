//! Everything the world renderer keeps between frames.

use super::*;

#[derive(Resource, Default)]
pub struct WorldVisualRegistry {
    pub(super) entities: HashMap<String, Entity>,
    pub(super) live: HashSet<String>,
    /// The bundle last inserted per visual: an equal bundle is not
    /// re-inserted, so it does not mark its components changed (text
    /// relayout, transform propagation, sprite re-extraction).
    pub(super) signatures: HashMap<String, Box<dyn std::any::Any + Send + Sync>>,
    // Keep runtime HTTP image handles strong across animation frames. Without
    // this cache, a generated `/sprite?...` handle is dropped before its fetch
    // completes when the next 80 ms frame replaces it, so actors remain in
    // `Loading` forever.
    pub(super) images: image_cache::ImageCache,
    pub(super) prepared_images:
        prepared_images::PreparedImages<Handle<Image>, { prepared_images::MAX_LOCAL_IMAGES }>,
    pub(super) prepared_map_images: prepared_images::PreparedImages<Handle<Image>, 512>,
    pub(super) prepared_remote_images: prepared_images::PreparedImages<Handle<Image>, 1024>,
    // `remote_prefetch::frame_plan_key` of the last remote-frame plan.
    pub(super) remote_frame_plan: Option<u64>,
    pub(super) prepared_remote_sheets: prepared_images::PreparedImages<Handle<Image>, 64>,
    // Animation URLs advance faster than a first-time HTTP frame can always be
    // fetched and decoded. Keep the last loaded living-actor image assigned to
    // each visual across frame/action/direction changes with the same source,
    // geometry and equipment. Death bypasses this fallback below; a different
    // actor body must never masquerade as the requested image.
    // The texture and its atlas crop are one display decision. Retaining only
    // the handle can pair an old action sheet with the new action's rectangle,
    // while retaining only the requested rectangle exposes a dot until the
    // replacement sheet finishes decoding.
    pub(super) displayed_images: frame_fallback::FrameFallback<(
        Handle<Image>,
        Option<Rect>,
        Option<sprite::FrameGeometry>,
    )>,
    pub(super) actor_states: HashMap<String, (i64, u64)>,
    pub(super) local_death: actors::local_death::Playback,
    pub(super) pose_clock: actors::pose_clock::PoseClock,
    pub(super) one_shot_clips: actors::remote_action::OneShotClips,
    pub(super) corpse_fade: actors::corpse_fade::Tracker,
    pub(super) frame_wants: frame_wants::FrameWants,
    pub(super) overhead_chat: actors::chat_bubble::OverheadChatState,
    pub(super) overhead_titles: Vec<crate::overhead_titles::OverheadTitleAnchor>,
    pub(super) last_halo_key: Option<((String, i32, i32, u8, usize), crate::runtime_config::art_set::Look)>,
    pub(super) cached_halo_urls: Vec<String>,
    pub(super) halo_heading: map::Heading,
    pub(super) halo_tick: u32,
    pub(super) remote_prefetch_tick: u32,
}

impl WorldVisualRegistry {
    /// The remote-actor frame plan, rebuilt only when its key changed or the
    /// last plan is not yet admitted in full (see `PreparedImages::complete`).
    pub fn prepare_remote_frames(
        &mut self,
        assets: &AssetServer,
        key: u64,
        plan: impl FnOnce() -> Vec<String>,
    ) {
        if self.remote_frame_plan == Some(key)
            && self.prepared_remote_images.complete()
        {
            prepared_images::settle(&mut self.prepared_remote_images, assets);
            return;
        }
        self.remote_frame_plan = Some(key);
        prepared_images::advance(&mut self.prepared_remote_images, assets, plan());
    }
    pub fn prepare_remote_sheets(&mut self, assets: &AssetServer, urls: Vec<String>) {
        prepared_images::advance_serial(&mut self.prepared_remote_sheets, assets, urls);
    }
    pub fn prepare_map_images(&mut self, assets: &AssetServer, urls: Vec<String>) {
        prepared_images::advance(&mut self.prepared_map_images, assets, urls);
    }
    pub fn refresh_map_halo(
        &mut self,
        assets: &AssetServer,
        camera: Vec2,
        key: (String, i32, i32, u8, usize),
        compute: impl FnOnce(Vec2) -> Vec<String>,
    ) {
        use crate::runtime_config::art_set;
        let key = (key, art_set::look());
        if self.last_halo_key.as_ref() != Some(&key) {
            let heading = self.halo_heading.follow(&key.0 .0, camera);
            self.last_halo_key = Some(key);
            self.cached_halo_urls = compute(heading).into_iter().map(art_set::address).collect();
            self.halo_tick = 0;
            let urls = self.cached_halo_urls.clone();
            self.prepare_map_images(assets, urls);
            return;
        }
        self.halo_tick = self.halo_tick.wrapping_add(1);
        if self.halo_tick % 6 == 0 && !self.prepared_map_images.has_all(&self.cached_halo_urls) {
            let urls = self.cached_halo_urls.clone();
            self.prepare_map_images(assets, urls);
        }
    }
    pub fn should_advance_remote_prefetch(&mut self) -> bool {
        let run = self.remote_prefetch_tick % 6 == 0;
        self.remote_prefetch_tick = self.remote_prefetch_tick.wrapping_add(1);
        run
    }
    pub fn prepare_local_images(&mut self, assets: &AssetServer, urls: Vec<String>) {
        prepared_images::advance(&mut self.prepared_images, assets, urls);
        // The local player's frames never wait behind other actors' prefetch.
        for url in self.prepared_images.pending_urls() {
            self.frame_wants.want(url, crate::package_assets::wants::Want::Clip);
        }
    }
    pub fn begin(&mut self) {
        self.live.clear();
    }

    pub fn image(&mut self, assets: &AssetServer, url: impl Into<String>) -> Handle<Image> {
        let url = crate::runtime_config::art_set::address(url.into());
        if let Some(handle) = self.prepared_images.get(&url) {
            return handle.clone();
        }
        if let Some(handle) = self.prepared_map_images.get(&url) {
            return handle.clone();
        }
        if let Some(handle) = self.prepared_remote_images.get(&url) {
            return handle.clone();
        }
        if let Some(handle) = self.prepared_remote_sheets.get(&url) {
            return handle.clone();
        }
        if let Some(handle) = self.images.get(&url) {
            return handle;
        }
        let handle = crate::load_runtime_image(assets, url.clone());
        self.images.insert(url, handle.clone());
        handle
    }

    pub fn displayed_image(
        &mut self,
        assets: &AssetServer,
        visual_key: &str,
        url: impl Into<String>,
    ) -> Handle<Image> {
        let url = url.into();
        let requested = self.image(assets, url.clone());
        let loaded = matches!(
            assets.load_state(requested.id()),
            bevy::asset::LoadState::Loaded
        );
        self.displayed_images
            .select(visual_key, &url, (requested, None, None), loaded)
            .0
    }

    pub fn actor_state_phase_ms(&mut self, id: &str, state: i64, now_ms: u64) -> u64 {
        let started_at_ms = match self.actor_states.entry(id.to_owned()) {
            bevy::platform::collections::hash_map::Entry::Occupied(mut entry) => {
                if entry.get().0 != state {
                    entry.insert((state, now_ms));
                }
                entry.get().1
            }
            bevy::platform::collections::hash_map::Entry::Vacant(entry) => entry.insert((state, now_ms)).1,
        };
        now_ms.saturating_sub(started_at_ms)
    }

    /// A visual changed outside `upsert` (the selection highlight tint):
    /// its next upsert re-inserts the bundle even when unchanged.
    pub fn invalidate(&mut self, key: &str) {
        self.signatures.remove(key);
    }

    pub fn upsert<B: Bundle + same_visual::SameVisual>(
        &mut self,
        commands: &mut Commands,
        key: impl Into<String>,
        bundle: B,
    ) {
        let key = key.into();
        if let Some(entity) = self.entities.get(&key).copied() {
            let unchanged = self
                .signatures
                .get(&key)
                .and_then(|previous| previous.downcast_ref::<B>())
                .is_some_and(|previous| previous.same_visual(&bundle));
            if !unchanged {
                self.signatures.insert(key.clone(), Box::new(bundle.clone()));
                commands
                    .entity(entity)
                    .insert((Visibility::Visible, bundle));
            }
            self.live.insert(key);
        } else {
            self.live.insert(key.clone());
            self.signatures.insert(key.clone(), Box::new(bundle.clone()));
            let entity = commands
                .spawn((
                    WorldVisual,
                    WorldVisualKey(key.clone()),
                    Visibility::Visible,
                    bundle,
                ))
                .id();
            self.entities.insert(key, entity);
        }
    }

    pub fn upsert_text2d(
        &mut self,
        commands: &mut Commands,
        key: impl Into<String>,
        text: String,
        font: TextFont,
        color: TextColor,
        transform: Transform,
    ) {
        use same_visual::SameVisual;
        let key = key.into();
        let style = (Text2d::new(text), font, color);
        if let Some(entity) = self.entities.get(&key).copied() {
            let prev = self
                .signatures
                .get(&key)
                .and_then(|p| p.downcast_ref::<((Text2d, TextFont, TextColor), Transform)>());
            match prev {
                Some((prev_style, prev_transform))
                    if prev_style.same_visual(&style) && prev_transform.same_visual(&transform) => {}
                Some((prev_style, _)) if prev_style.same_visual(&style) => {
                    self.signatures
                        .insert(key.clone(), Box::new((style, transform)));
                    commands.entity(entity).insert(transform);
                }
                _ => {
                    self.signatures
                        .insert(key.clone(), Box::new((style.clone(), transform)));
                    let (t, f, c) = style;
                    commands
                        .entity(entity)
                        .insert((Visibility::Visible, t, f, c, transform));
                }
            }
            self.live.insert(key);
        } else {
            self.live.insert(key.clone());
            self.signatures
                .insert(key.clone(), Box::new((style.clone(), transform)));
            let (t, f, c) = style;
            let entity = commands
                .spawn((
                    WorldVisual,
                    WorldVisualKey(key.clone()),
                    Visibility::Visible,
                    t,
                    f,
                    c,
                    transform,
                ))
                .id();
            self.entities.insert(key, entity);
        }
    }

    pub fn finish(&mut self, commands: &mut Commands) {
        let stale = self
            .entities
            .keys()
            .filter(|key| !self.live.contains(*key))
            .cloned()
            .collect::<Vec<_>>();
        for key in stale {
            if let Some(entity) = self.entities.remove(&key) {
                commands.entity(entity).despawn();
            }
            self.signatures.remove(&key);
            self.displayed_images.remove(&key);
            self.frame_wants.forget(&key);
        }
        self.frame_wants.publish();
    }
}
