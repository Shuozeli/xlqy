//! Pure `KmFallItem` particle model, mirrored statement by statement from
//! `KmFallItem::Start/Running/Draw` including its source quirks: the shared
//! `m_Timer` is decremented once per particle on every 25th tick, and a
//! particle is deleted only once it has faded out after that timer ends.

/// Source screen size the particles live in.
pub(crate) const SCREEN_WIDTH: i32 = 800;
pub(crate) const SCREEN_HEIGHT: i32 = 600;
/// `KmGame::OnAnimation` runs at 25 Hz; `m_EventTimer % 25` is one second.
pub(crate) const TICK_MS: u64 = 40;
const TICKS_PER_SECOND: u64 = 25;
/// `Item->nAlpha = 31`: fully drawn and not fading.
pub(crate) const OPAQUE_ALPHA: i32 = 31;
/// `Item->Interval = 2`: `Timer++ > Interval` steps the frame every 4th tick.
const FRAME_INTERVAL: i32 = 2;

/// `运动`: 0 垂直, 1 斜下, 2 斜飘.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum FallMode {
    Vertical,
    Diagonal,
    Drifting,
    /// Any other `运动` value falls through every source branch: no motion.
    Still,
}

impl FallMode {
    pub(crate) fn from_source(motion: i32) -> Self {
        match motion {
            0 => Self::Vertical,
            1 => Self::Diagonal,
            2 => Self::Drifting,
            _ => Self::Still,
        }
    }
}

/// The 15-bit `rand()` of the source C runtime and `GmRandom`
/// (blade/src/GmSystem.cpp 182-187), seeded per layer.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct SourceRandom(u32);

impl SourceRandom {
    pub(crate) fn new(seed: u32) -> Self {
        Self(seed)
    }

    pub(crate) fn rand(&mut self) -> i32 {
        self.0 = self.0.wrapping_mul(214_013).wrapping_add(2_531_011);
        ((self.0 >> 16) & 0x7fff) as i32
    }

    /// `Min + rand() % (Max - Min + 1)` with `Max` raised to `Min`.
    pub(crate) fn gm_random(&mut self, min: i32, max: i32) -> i32 {
        let max = max.max(min);
        min + self.rand() % (max - min + 1)
    }
}

/// One `FallItem`. `image` indexes the layer's started definitions.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct FallItem {
    pub x: i32,
    pub y: i32,
    pub speed: i32,
    pub life: i32,
    pub frame: i32,
    pub frame_count: i32,
    pub alpha: i32,
    pub timer: i32,
    pub wave: i32,
    pub mode: FallMode,
    pub image: usize,
}

/// `KmFallItem`: one list shared by every started weather.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct FallLayer {
    started: bool,
    items: Vec<FallItem>,
    max_fall: i32,
    timer: i32,
    deleted: i32,
    screen: (i32, i32),
    event_timer: u64,
    random: SourceRandom,
}

impl Default for FallLayer {
    fn default() -> Self {
        Self::new(SourceRandom::new(1))
    }
}

/// `KmFallItem::Start` arguments, from one weather declaration.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct FallStart {
    pub mode: FallMode,
    pub image: usize,
    pub frame_count: i32,
    pub max_fall: i32,
    pub speed: i32,
    pub timer_seconds: i32,
}

impl FallLayer {
    pub(crate) fn new(random: SourceRandom) -> Self {
        Self {
            started: false,
            items: Vec::new(),
            max_fall: 0,
            timer: 0,
            deleted: 0,
            screen: (0, 0),
            event_timer: 0,
            random,
        }
    }

    #[cfg(test)]
    pub(crate) fn started(&self) -> bool {
        self.started
    }

    #[cfg(test)]
    pub(crate) fn items(&self) -> &[FallItem] {
        &self.items
    }

    /// `KmFallItem::Start`; `screen` is the map point at the screen origin.
    pub(crate) fn start(&mut self, start: FallStart, screen: (i32, i32)) {
        self.max_fall += start.max_fall;
        self.timer = start.timer_seconds;
        self.started = true;
        for _ in 0..start.max_fall.max(0) {
            let x = self.random.rand() % SCREEN_WIDTH + self.random.rand() % 16;
            let y = self.random.rand() % SCREEN_HEIGHT - SCREEN_HEIGHT;
            let life = self.random.gm_random(5, self.timer);
            let frame = self.random.gm_random(0, start.frame_count - 1);
            // `m_List.AddHead`: the newest particle is visited first.
            self.items.insert(
                0,
                FallItem {
                    x,
                    y,
                    speed: start.speed,
                    life,
                    frame,
                    frame_count: start.frame_count,
                    alpha: OPAQUE_ALPHA,
                    timer: 0,
                    wave: 0,
                    mode: start.mode,
                    image: start.image,
                },
            );
        }
        self.screen = screen;
    }

    /// `KmFallItem::Stop`.
    pub(crate) fn stop(&mut self) {
        if !self.started {
            return;
        }
        self.started = false;
        self.max_fall = 0;
        self.deleted = 0;
        self.items.clear();
    }

    /// One `KmFallItem::Running` source tick at screen origin `screen`.
    pub(crate) fn running(&mut self, screen: (i32, i32)) {
        if !self.started {
            return;
        }
        self.event_timer = self.event_timer.wrapping_add(1);
        let offset = (self.screen.0 - screen.0, self.screen.1 - screen.1);
        self.screen = screen;
        let second = self.event_timer % TICKS_PER_SECOND == 0;
        let mut index = 0;
        while index < self.items.len() {
            if self.step(index, second, offset) {
                self.items.remove(index);
                self.deleted += 1;
                if self.deleted == self.max_fall {
                    self.stop();
                    return;
                }
            } else {
                index += 1;
            }
        }
    }

    /// One particle's tick; true when the source deletes it.
    fn step(&mut self, index: usize, second: bool, offset: (i32, i32)) -> bool {
        let timer = &mut self.timer;
        let random = &mut self.random;
        let item = &mut self.items[index];
        if second {
            if item.y > 0 || *timer == 0 {
                item.life -= 1;
            }
            if item.life == 0 {
                item.alpha = OPAQUE_ALPHA - 1;
            }
            if *timer != 0 {
                *timer -= 1;
            }
        }
        let elapsed = item.timer;
        item.timer += 1;
        if elapsed > FRAME_INTERVAL {
            item.timer = 0;
            item.frame += 1;
            if item.frame >= item.frame_count {
                item.frame = 0;
            }
            if item.mode == FallMode::Drifting {
                item.wave = if random.gm_random(1, 2) == 1 {
                    random.gm_random(0, item.speed)
                } else {
                    -random.gm_random(0, item.speed)
                };
            }
            if item.alpha != OPAQUE_ALPHA {
                item.alpha = (item.alpha - 1).max(0);
                if item.alpha == 0 && *timer != 0 {
                    item.alpha = OPAQUE_ALPHA;
                    item.y = random.rand() % SCREEN_HEIGHT - SCREEN_HEIGHT;
                    item.life = random.gm_random(5, *timer);
                }
            }
        }
        match item.mode {
            FallMode::Vertical => item.y += item.speed,
            FallMode::Diagonal => {
                item.y += item.speed;
                item.x += item.speed;
            }
            FallMode::Drifting => {
                item.x += item.speed + item.wave;
                item.y += item.speed;
            }
            FallMode::Still => {}
        }
        item.x += offset.0;
        item.y += offset.1;
        if item.x > SCREEN_WIDTH {
            item.x -= SCREEN_WIDTH;
        } else if item.x < -10 {
            item.x = SCREEN_WIDTH + offset.0;
        }
        if item.y > SCREEN_HEIGHT {
            item.y -= random.rand() % SCREEN_HEIGHT + SCREEN_HEIGHT;
        }
        item.alpha == 0 && *timer == 0
    }

    /// `KmFallItem::Draw`: every particle whose alpha is nonzero.
    pub(crate) fn visible(&self) -> impl Iterator<Item = &FallItem> {
        self.started
            .then_some(self.items.iter())
            .into_iter()
            .flatten()
            .filter(|item| item.alpha != 0)
    }
}
