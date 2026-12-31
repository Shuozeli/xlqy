use std::fmt;

use super::PlayerFrameError;

const PREFIX: &str = "xlqy://generated/player/";
const ENLARGED: &str = "hd/";

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct PlayerFrameKey {
    pub(super) variant: String,
    pub(super) action: Option<String>,
    pub(super) direction: u32,
    pub(super) frame: u32,
    pub(super) cloth: u32,
    pub(super) weapon: u32,
    // Source m_WeaponClass; 0 unless this action declares that class's glow.
    pub(super) weapon_class: u32,
    // From the enlarged sheets, `layers::PLAYER` times as large.
    pub(super) enlarged: bool,
}

impl PlayerFrameKey {
    /// The same frame of the enlarged sheets, if every one of them is there.
    pub fn enlarged(self) -> Self {
        let key = Self { enlarged: true, ..self };
        let enlarged = key.required_sheets().is_ok();
        Self { enlarged, ..key }
    }

    pub fn new(
        variant: &str,
        action: Option<&str>,
        direction: u32,
        frame: u32,
        cloth: u32,
        weapon: u32,
    ) -> Result<Self, PlayerFrameError> {
        if !matches!(
            variant,
            "warrior-male"
                | "warrior-female"
                | "taoist-male"
                | "taoist-female"
                | "mage-male"
                | "mage-female"
        ) {
            return Err(PlayerFrameError::InvalidKey);
        }
        let action = action.filter(|name| !name.is_empty() && *name != "站立");
        if action.is_some_and(|name| name.len() > 64 || name.chars().any(char::is_control)) {
            return Err(PlayerFrameError::InvalidKey);
        }
        Ok(Self {
            variant: variant.to_owned(),
            action: action.map(str::to_owned),
            direction,
            frame,
            cloth,
            weapon,
            weapon_class: 0,
            enlarged: false,
        })
    }

    /// Attach the source weapon class (`m_WeaponClass`). The glow only exists
    /// with a weapon and for the actions whose `.Img` the original ships, so
    /// every other combination normalizes to 0 and shares the plain frame.
    pub fn with_weapon_class(mut self, class: u32) -> Self {
        let action = self.action.as_deref().unwrap_or("站立");
        let declared = super::PLAYER_VARIANTS
            .iter()
            .filter(|variant| variant.name == self.variant)
            .flat_map(|variant| variant.actions.iter())
            .filter(|entry| entry.name == action)
            .any(|entry| entry.weapon_effects.iter().any(|layer| layer.id == class));
        self.weapon_class = if self.weapon != 0 && declared { class } else { 0 };
        self
    }

    pub fn from_source_base(
        frame_base: &str,
        action: Option<&str>,
        direction: u32,
        frame: u32,
        cloth: u32,
        weapon: u32,
    ) -> Result<Self, PlayerFrameError> {
        let variant = frame_base
            .strip_prefix("player/")
            .or_else(|| frame_base.strip_prefix("/player/"))
            .ok_or(PlayerFrameError::InvalidKey)?;
        Self::new(variant, action, direction, frame, cloth, weapon)
    }

    pub fn parse(uri: &str) -> Result<Self, PlayerFrameError> {
        let path = uri
            .strip_prefix(PREFIX)
            .ok_or(PlayerFrameError::InvalidKey)?;
        let (enlarged, path) = match path.strip_prefix(ENLARGED) {
            Some(path) => (true, path),
            None => (false, path),
        };
        let parts = path
            .strip_suffix(".png")
            .ok_or(PlayerFrameError::InvalidKey)?
            .split('/')
            .collect::<Vec<_>>();
        let (variant, action, direction, frame, cloth, weapon, class) = match parts.as_slice() {
            [variant, action, direction, frame, cloth, weapon] => {
                (variant, action, direction, frame, cloth, weapon, "0")
            }
            [variant, action, direction, frame, cloth, weapon, class] if *class != "0" => {
                (variant, action, direction, frame, cloth, weapon, *class)
            }
            _ => return Err(PlayerFrameError::InvalidKey),
        };
        let action = decode_action(action)?;
        let key = Self::new(
            variant,
            action.as_deref(),
            decimal(direction)?,
            decimal(frame)?,
            decimal(cloth)?,
            decimal(weapon)?,
        )?
        .with_weapon_class(decimal(class)?);
        let key = Self { enlarged, ..key };
        (key.uri() == uri)
            .then_some(key)
            .ok_or(PlayerFrameError::InvalidKey)
    }

    pub fn uri(&self) -> String {
        let action = self.action.as_ref().map_or_else(
            || "0".to_owned(),
            |name| {
                let mut result = String::from("1");
                for byte in name.as_bytes() {
                    use fmt::Write as _;
                    write!(result, "{byte:02x}").expect("writing to String");
                }
                result
            },
        );
        let class = match self.weapon_class {
            0 => String::new(),
            class => format!("/{class}"),
        };
        format!(
            "{PREFIX}{}{}/{action}/{}/{}/{}/{}{class}.png",
            if self.enlarged { ENLARGED } else { "" },
            self.variant, self.direction, self.frame, self.cloth, self.weapon
        )
    }
}

fn decimal(raw: &str) -> Result<u32, PlayerFrameError> {
    if raw.is_empty()
        || (raw.len() > 1 && raw.starts_with('0'))
        || !raw.bytes().all(|byte| byte.is_ascii_digit())
    {
        return Err(PlayerFrameError::InvalidKey);
    }
    raw.parse().map_err(|_| PlayerFrameError::InvalidKey)
}

fn decode_action(raw: &str) -> Result<Option<String>, PlayerFrameError> {
    if raw == "0" {
        return Ok(None);
    }
    let hex = raw.strip_prefix('1').ok_or(PlayerFrameError::InvalidKey)?;
    if hex.is_empty() || hex.len() > 128 || hex.len() % 2 != 0 {
        return Err(PlayerFrameError::InvalidKey);
    }
    let mut bytes = Vec::with_capacity(hex.len() / 2);
    for pair in hex.as_bytes().chunks_exact(2) {
        let text = std::str::from_utf8(pair).map_err(|_| PlayerFrameError::InvalidKey)?;
        bytes.push(u8::from_str_radix(text, 16).map_err(|_| PlayerFrameError::InvalidKey)?);
    }
    String::from_utf8(bytes)
        .map(Some)
        .map_err(|_| PlayerFrameError::InvalidKey)
}
