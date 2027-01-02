use super::super::super::PackageRead;
use super::{render, MountFrameError};

const PREFIX: &str = "xlqy://generated/mount/";
const ENLARGED: &str = "hd/";

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct MountFrameKey {
    pub(super) profession: &'static str,
    profession_slug: &'static str,
    pub(super) mount_id: u8,
    pub(super) gender: &'static str,
    gender_slug: &'static str,
    pub(super) action: &'static str,
    action_slug: &'static str,
    pub(super) direction: u32,
    pub(super) frame: u32,
    pub(super) cloth: u32,
    pub(super) weapon: u32,
    // Source m_WeaponClass; 0 unless the rider action declares its glow.
    pub(super) weapon_class: u32,
    // From the enlarged sheets, `layers::MOUNT` times as large.
    pub(super) enlarged: bool,
}

impl MountFrameKey {
    /// The same frame of the enlarged sheets, if every one of them is there.
    pub fn enlarged(self) -> Self {
        let key = Self { enlarged: true, ..self };
        let enlarged = key.required_sheets().is_ok();
        Self { enlarged, ..key }
    }

    #[allow(clippy::too_many_arguments)]
    pub fn new(
        profession: &str,
        mount_id: u8,
        gender: &str,
        action: &str,
        direction: u32,
        frame: u32,
        cloth: u32,
        weapon: u32,
    ) -> Result<Self, MountFrameError> {
        let (profession, profession_slug) = match profession {
            "武士" => ("武士", "warrior"),
            "道士" => ("道士", "taoist"),
            "法师" => ("法师", "mage"),
            _ => return Err(MountFrameError::InvalidKey),
        };
        let (gender, gender_slug) = match gender {
            "男" => ("男", "male"),
            "女" => ("女", "female"),
            _ => return Err(MountFrameError::InvalidKey),
        };
        let (action, action_slug) = match action {
            "骑站" => ("骑站", "stand"),
            "骑行" => ("骑行", "run"),
            _ => return Err(MountFrameError::InvalidKey),
        };
        if !(1..=10).contains(&mount_id) {
            return Err(MountFrameError::InvalidKey);
        }
        Ok(Self {
            profession,
            profession_slug,
            mount_id,
            gender,
            gender_slug,
            action,
            action_slug,
            direction: direction % 8,
            frame: frame % 10,
            cloth: (cloth & 0xff).max(1),
            weapon: weapon & 0xff,
            weapon_class: 0,
            enlarged: false,
        })
    }

    /// Construct a mount frame key from ASCII profession (`warrior`/`taoist`/`mage`),
    /// gender (`male`/`female`), and stand/run flag.
    #[allow(clippy::too_many_arguments)]
    pub fn from_slug(
        profession_slug: &str,
        mount_id: u8,
        gender_slug: &str,
        run: bool,
        direction: u32,
        frame: u32,
        cloth: u32,
        weapon: u32,
    ) -> Result<Self, MountFrameError> {
        let action_slug = if run { "run" } else { "stand" };
        let uri = format!(
            "{PREFIX}{profession_slug}/{mount_id}/{gender_slug}/{action_slug}/{}/{}/{}/{}.png",
            direction % 8,
            frame % 10,
            (cloth & 0xff).max(1),
            weapon & 0xff,
        );
        Self::parse(&uri)
    }

    /// Attach the source weapon class; only an armed rider whose action
    /// declares that class's glow keeps it, everything else normalizes to 0.
    pub fn with_weapon_class(mut self, class: u32) -> Self {
        let rider = format!("{}/{}", self.profession, self.gender);
        let declared = super::RIDER_VISUALS
            .iter()
            .filter(|visual| visual.key == rider)
            .map(|visual| match self.action {
                "骑行" => &visual.run,
                _ => &visual.stand,
            })
            .any(|action| action.weapon_effects.iter().any(|glow| glow.class == class));
        self.weapon_class = if self.weapon != 0 && declared { class } else { 0 };
        self
    }

    #[allow(clippy::too_many_arguments)]
    pub fn from_source_base(
        frame_base: &str,
        action: Option<&str>,
        direction: u32,
        frame: u32,
        cloth: u32,
        weapon: u32,
    ) -> Result<Self, MountFrameError> {
        let identity = frame_base
            .strip_prefix("mount/")
            .or_else(|| frame_base.strip_prefix("/mount/"))
            .ok_or(MountFrameError::InvalidKey)?;
        let mut parts = identity.split('-');
        let profession = parts.next().ok_or(MountFrameError::InvalidKey)?;
        let id = decimal(parts.next().ok_or(MountFrameError::InvalidKey)?)?;
        let gender = parts.next().ok_or(MountFrameError::InvalidKey)?;
        if parts.next().is_some() {
            return Err(MountFrameError::InvalidKey);
        }
        Self::new(
            profession,
            u8::try_from(id).map_err(|_| MountFrameError::InvalidKey)?,
            gender,
            action.filter(|name| !name.is_empty()).unwrap_or("骑站"),
            direction,
            frame,
            cloth,
            weapon,
        )
    }

    pub fn parse(uri: &str) -> Result<Self, MountFrameError> {
        let path = uri
            .strip_prefix(PREFIX)
            .ok_or(MountFrameError::InvalidKey)?;
        let path = path
            .strip_suffix(".png")
            .ok_or(MountFrameError::InvalidKey)?;
        let (enlarged, path) = match path.strip_prefix(ENLARGED) {
            Some(path) => (true, path),
            None => (false, path),
        };
        let mut parts = path.split('/').collect::<Vec<_>>();
        let class = match parts.len() {
            9 => parts
                .pop()
                .filter(|class| *class != "0")
                .ok_or(MountFrameError::InvalidKey)?,
            _ => "0",
        };
        let [profession, id, gender, action, direction, frame, cloth, weapon] =
            <[&str; 8]>::try_from(parts).map_err(|_| MountFrameError::InvalidKey)?;
        let profession = match profession {
            "warrior" => "武士",
            "taoist" => "道士",
            "mage" => "法师",
            _ => return Err(MountFrameError::InvalidKey),
        };
        let gender = match gender {
            "male" => "男",
            "female" => "女",
            _ => return Err(MountFrameError::InvalidKey),
        };
        let action = match action {
            "stand" => "骑站",
            "run" => "骑行",
            _ => return Err(MountFrameError::InvalidKey),
        };
        let key = Self::new(
            profession,
            u8::try_from(decimal(id)?).map_err(|_| MountFrameError::InvalidKey)?,
            gender,
            action,
            decimal(direction)?,
            decimal(frame)?,
            decimal(cloth)?,
            decimal(weapon)?,
        )?
        .with_weapon_class(decimal(class)?);
        let key = Self { enlarged, ..key };
        (key.uri() == uri)
            .then_some(key)
            .ok_or(MountFrameError::InvalidKey)
    }

    pub fn uri(&self) -> String {
        let class = match self.weapon_class {
            0 => String::new(),
            class => format!("/{class}"),
        };
        format!(
            "{PREFIX}{}{}/{}/{}/{}/{}/{}/{}/{}{class}.png",
            if self.enlarged { ENLARGED } else { "" },
            self.profession_slug,
            self.mount_id,
            self.gender_slug,
            self.action_slug,
            self.direction,
            self.frame,
            self.cloth,
            self.weapon
        )
    }

    #[cfg(test)]
    pub fn render_png(&self, package: &dyn PackageRead) -> Result<Vec<u8>, MountFrameError> {
        render::render_png(package, self, super::MOUNT_VISUALS, super::RIDER_VISUALS)
    }

    pub fn render_rgba(
        &self,
        package: &dyn PackageRead,
    ) -> Result<image::RgbaImage, MountFrameError> {
        render::render_rgba(package, self, super::MOUNT_VISUALS, super::RIDER_VISUALS)
    }

    /// Package sheets this frame reads, in paint order.
    #[allow(dead_code)]
    pub fn required_sheets(&self) -> Result<Vec<&'static str>, MountFrameError> {
        render::plan(self, super::MOUNT_VISUALS, super::RIDER_VISUALS)?
            .layers
            .into_iter()
            .map(|layer| match self.enlarged {
                true => layer.enlarged_sheet(self.direction).map(|(sheet, _)| sheet),
                false => Ok(layer.sheet()),
            })
            .collect()
    }
}

fn decimal(raw: &str) -> Result<u32, MountFrameError> {
    if raw.is_empty()
        || (raw.len() > 1 && raw.starts_with('0'))
        || !raw.bytes().all(|byte| byte.is_ascii_digit())
    {
        return Err(MountFrameError::InvalidKey);
    }
    raw.parse().map_err(|_| MountFrameError::InvalidKey)
}
