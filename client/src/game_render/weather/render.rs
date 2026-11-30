//! Bevy adapter: `advance_vfx` queues and ticks the source model (it owns
//! the render clock and camera); `draw_weather` mirrors the visible
//! particles as sprites above every world painter slot.

use std::collections::HashMap;

use bevy::{prelude::*, sprite::Anchor};

use super::model::{
    FallLayer, FallMode, FallStart, SourceRandom, OPAQUE_ALPHA, SCREEN_HEIGHT, SCREEN_WIDTH,
    TICK_MS,
};
use crate::presentation::WeatherDeclaration;

/// Ticks one render frame may replay after a stall (two seconds).
const MAX_CATCH_UP_TICKS: u64 = 50;
/// Above every world painter slot (`slot * 0.01`), below the 2D far plane.
const WEATHER_Z: f32 = 900.0;

#[derive(Component)]
pub(crate) struct WeatherParticle;

/// The client's one `KmFallItem` plus the declarations and images it draws.
#[derive(Resource)]
pub(crate) struct WeatherLayer {
    fall: FallLayer,
    pending: Vec<String>,
    declarations: Option<HashMap<String, WeatherDeclaration>>,
    started: Vec<String>,
    images: HashMap<String, Vec<Handle<Image>>>,
    sprites: Vec<Entity>,
    clock_ms: Option<u64>,
}

impl Default for WeatherLayer {
    fn default() -> Self {
        Self {
            fall: FallLayer::new(SourceRandom::new(0x5eed)),
            pending: Vec::new(),
            declarations: None,
            started: Vec::new(),
            images: HashMap::new(),
            sprites: Vec::new(),
            clock_ms: None,
        }
    }
}

/// Map point at the source screen origin (`m_MapX`, `m_MapY`).
fn screen_origin(camera: Vec2) -> (i32, i32) {
    (
        camera.x.round() as i32 - SCREEN_WIDTH / 2,
        camera.y.round() as i32 - SCREEN_HEIGHT / 2,
    )
}

impl WeatherLayer {
    /// Read the embedded weather declarations once.
    pub(crate) fn ensure_declarations(
        &mut self,
        load: impl FnOnce() -> HashMap<String, WeatherDeclaration>,
    ) {
        if self.declarations.is_none() {
            self.declarations = Some(load());
        }
    }

    /// Queue `KmGame::WeatherEffect(definition_id)` for the next advance.
    pub(crate) fn queue(&mut self, definition_id: String) {
        self.pending.push(definition_id);
    }

    /// Replay the source ticks due at `now_ms`, then start queued layers.
    pub(crate) fn advance(&mut self, now_ms: u64, camera: Vec2) {
        let screen = screen_origin(camera);
        for _ in 0..self.due_ticks(now_ms) {
            self.fall.running(screen);
        }
        let Some(declarations) = self.declarations.as_ref() else {
            return;
        };
        for id in std::mem::take(&mut self.pending) {
            // An undeclared layer fails closed, as `IniFile.Load` failing does.
            let Some(declaration) = declarations.get(&id) else {
                continue;
            };
            let image = match self.started.iter().position(|started| *started == id) {
                Some(index) => index,
                None => {
                    self.started.push(id);
                    self.started.len() - 1
                }
            };
            self.fall.start(
                FallStart {
                    mode: FallMode::from_source(declaration.motion),
                    image,
                    frame_count: i32::try_from(declaration.frames.len()).unwrap_or(0),
                    max_fall: declaration.particle_count,
                    speed: declaration.speed,
                    timer_seconds: declaration.duration_seconds,
                },
                screen,
            );
        }
    }

    /// Source ticks due at `now_ms` since the previous advance.
    fn due_ticks(&mut self, now_ms: u64) -> u64 {
        let Some(clock) = self.clock_ms else {
            self.clock_ms = Some(now_ms);
            return 0;
        };
        let ticks = now_ms.saturating_sub(clock) / TICK_MS;
        self.clock_ms = Some(if ticks > MAX_CATCH_UP_TICKS {
            now_ms
        } else {
            clock + ticks * TICK_MS
        });
        ticks.min(MAX_CATCH_UP_TICKS)
    }
}

/// Logical scale of the 800x600 source canvas in the window.
fn source_scale(window: &Window) -> f32 {
    (window.width() / SCREEN_WIDTH as f32)
        .min(window.height() / SCREEN_HEIGHT as f32)
        .max(0.01)
}

pub(crate) fn draw_weather(
    mut commands: Commands,
    assets: Res<AssetServer>,
    windows: Query<&Window, With<bevy::window::PrimaryWindow>>,
    mut layer: ResMut<WeatherLayer>,
    mut sprites: Query<(&mut Sprite, &mut Transform), With<WeatherParticle>>,
) {
    let layer = &mut *layer;
    let scale = windows.single().map_or(1.0, source_scale);
    let visible = layer.fall.visible().cloned().collect::<Vec<_>>();
    while layer.sprites.len() > visible.len() {
        if let Some(entity) = layer.sprites.pop() {
            commands.entity(entity).despawn();
        }
    }
    for (index, item) in visible.iter().enumerate() {
        let Some(id) = layer.started.get(item.image) else {
            continue;
        };
        let Some(declaration) = layer.declarations.as_ref().and_then(|all| all.get(id)) else {
            continue;
        };
        let frames = layer.images.entry(id.clone()).or_insert_with(|| {
            declaration
                .frames
                .iter()
                .map(|url| {
                    crate::runtime_config::asset_urls::load_runtime_image(&assets, url.clone())
                })
                .collect()
        });
        let image = usize::try_from(item.frame)
            .ok()
            .and_then(|frame| frames.get(frame))
            .cloned()
            .unwrap_or_default();
        let size = Vec2::new(declaration.w.unwrap_or(10.0), declaration.h.unwrap_or(10.0));
        // `DrawTrans(X, Y)` puts the image centre point on the particle.
        let left = item.x as f32 - declaration.cx.unwrap_or(0.0);
        let top = item.y as f32 - declaration.cy.unwrap_or(0.0);
        let sprite = Sprite {
            image,
            custom_size: Some(size * scale),
            color: Color::srgba(1.0, 1.0, 1.0, item.alpha as f32 / OPAQUE_ALPHA as f32),
            ..default()
        };
        let transform = Transform::from_xyz(
            (left - (SCREEN_WIDTH / 2) as f32) * scale,
            -(top - (SCREEN_HEIGHT / 2) as f32) * scale,
            WEATHER_Z,
        );
        match layer.sprites.get(index) {
            Some(entity) => {
                if let Ok((mut current, mut placed)) = sprites.get_mut(*entity) {
                    *current = sprite;
                    *placed = transform;
                }
            }
            None => {
                let entity = commands
                    .spawn((
                        Name::new("weather.particle"),
                        WeatherParticle,
                        sprite,
                        Anchor::TOP_LEFT,
                        transform,
                    ))
                    .id();
                layer.sprites.push(entity);
            }
        }
    }
}
