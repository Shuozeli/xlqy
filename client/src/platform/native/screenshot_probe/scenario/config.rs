use std::path::PathBuf;

const DIR_ENV: &str = "XLQY_NATIVE_E2E_DIR";
const MODE_ENV: &str = "XLQY_NATIVE_E2E_PHASE";
const ACCOUNT_ENV: &str = "XLQY_NATIVE_E2E_ACCOUNT";
const CHARACTER_ENV: &str = "XLQY_NATIVE_E2E_CHARACTER";

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Mode {
    Fresh,
    Resume,
}

impl Mode {
    pub(super) fn label(self) -> &'static str {
        match self {
            Self::Fresh => "fresh",
            Self::Resume => "resume",
        }
    }
}

pub(crate) struct Config {
    pub(super) dir: PathBuf,
    pub(super) mode: Mode,
    pub(super) account: String,
    pub(super) character: String,
}

impl Config {
    pub(crate) fn from_env() -> Result<Option<Self>, String> {
        let Some(dir) = std::env::var_os(DIR_ENV) else {
            return Ok(None);
        };
        // Never run this account-creating scenario against a remote server.
        // The solo launcher sets this only for its private, local Unix socket.
        if std::env::var_os("XLQY_NATIVE_UNIX_SOCKET").is_none() {
            return Err(format!(
                "{DIR_ENV} requires XLQY_NATIVE_UNIX_SOCKET from the solo launcher"
            ));
        }
        let mode =
            std::env::var(MODE_ENV).map_err(|_| format!("{MODE_ENV} must be fresh or resume"))?;
        let account = std::env::var(ACCOUNT_ENV)
            .map_err(|_| format!("{ACCOUNT_ENV} is required for native E2E"))?;
        let character = std::env::var(CHARACTER_ENV)
            .map_err(|_| format!("{CHARACTER_ENV} is required for native E2E"))?;
        let config = Self::parse(PathBuf::from(dir), &mode, account, character)?;
        config.validate_outputs()?;
        Ok(Some(config))
    }

    fn parse(dir: PathBuf, mode: &str, account: String, character: String) -> Result<Self, String> {
        if !dir.is_absolute() || !dir.is_dir() {
            return Err(format!("{DIR_ENV} must be an existing absolute directory"));
        }
        let mode = match mode {
            "fresh" => Mode::Fresh,
            "resume" => Mode::Resume,
            _ => return Err(format!("{MODE_ENV} must be fresh or resume")),
        };
        if !(2..=30).contains(&account.len())
            || !account
                .bytes()
                .all(|byte| byte.is_ascii_alphanumeric() || byte == b'_')
        {
            return Err(format!(
                "{ACCOUNT_ENV} must be 2-30 ASCII letters, digits, or underscores"
            ));
        }
        if !(2..=14).contains(&character.chars().count()) || character.chars().any(char::is_control)
        {
            return Err(format!("{CHARACTER_ENV} must be 2-14 visible characters"));
        }
        Ok(Self {
            dir,
            mode,
            account,
            character,
        })
    }

    pub(super) fn path(&self, label: &str, extension: &str) -> PathBuf {
        self.dir
            .join(format!("{}-{label}.{extension}", self.mode.label()))
    }

    pub(crate) fn login_path(&self) -> PathBuf {
        self.path("login", "png")
    }

    pub(super) fn result_path(&self) -> PathBuf {
        self.path("result", "txt")
    }

    pub(super) fn prior_result_path(&self) -> PathBuf {
        self.dir.join("fresh-result.txt")
    }

    fn validate_outputs(&self) -> Result<(), String> {
        if self.mode == Mode::Resume && !self.prior_result_path().is_file() {
            return Err(format!(
                "resume requires {} from the fresh run",
                self.prior_result_path().display()
            ));
        }
        for label in ["login", "select", "create", "game", "inventory", "moved"] {
            let path = self.path(label, "png");
            if path.exists() {
                return Err(format!("native E2E would overwrite {}", path.display()));
            }
        }
        for label in ["result", "error"] {
            let path = self.path(label, "txt");
            if path.exists() {
                return Err(format!("native E2E would overwrite {}", path.display()));
            }
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn rejects_relative_directory_and_invalid_identity() {
        // Arrange
        let absolute = std::env::temp_dir();

        // Act
        let relative = Config::parse(
            PathBuf::from("relative"),
            "fresh",
            "e2e_a".into(),
            "Hero".into(),
        );
        let account = Config::parse(absolute.clone(), "fresh", "a b".into(), "Hero".into());
        let character = Config::parse(absolute, "fresh", "e2e_a".into(), "H".into());

        // Assert
        assert!(relative.is_err());
        assert!(account.is_err());
        assert!(character.is_err());
    }

    #[test]
    fn fresh_and_resume_use_distinct_output_names() {
        // Arrange
        let dir = std::env::temp_dir();
        let fresh = Config::parse(dir.clone(), "fresh", "e2e_a".into(), "Hero".into()).unwrap();
        let resume = Config::parse(dir, "resume", "e2e_a".into(), "Hero".into()).unwrap();

        // Act
        let fresh_login = fresh.login_path();
        let resume_login = resume.login_path();

        // Assert
        assert_eq!(fresh_login.file_name().unwrap(), "fresh-login.png");
        assert_eq!(resume_login.file_name().unwrap(), "resume-login.png");
        assert_ne!(fresh_login, resume_login);
    }
}
