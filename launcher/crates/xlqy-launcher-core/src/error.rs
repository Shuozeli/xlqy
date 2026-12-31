//! Failure classification and the Chinese messages shown to players
//! (design §4.3 error page). Code attaches a [`Failure`] to an
//! `anyhow::Error`; front-ends call [`kind_of`] / [`zh_message`].

use std::fmt;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Kind {
    Network,
    Signature,
    Integrity,
    DiskFull,
    Permission,
    GameRunning,
    NotInstalled,
    Busy,
    LauncherTooOld,
    Downgrade,
    Cancelled,
    Config,
    Internal,
    /// `keys.xsg` carries no signature by any root key built into this
    /// launcher: the launcher and the download server do not belong together.
    RootMismatch,
    /// A file for 从文件安装 cannot be used; the detail is the whole message.
    PackFile,
}

impl Kind {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Network => "network",
            Self::Signature => "signature",
            Self::Integrity => "integrity",
            Self::DiskFull => "disk-full",
            Self::Permission => "permission",
            Self::GameRunning => "game-running",
            Self::NotInstalled => "not-installed",
            Self::Busy => "busy",
            Self::LauncherTooOld => "launcher-too-old",
            Self::Downgrade => "downgrade",
            Self::Cancelled => "cancelled",
            Self::Config => "config",
            Self::Internal => "internal",
            Self::RootMismatch => "root-mismatch",
            Self::PackFile => "pack-file",
        }
    }

    /// Process exit code used by the headless CLI.
    pub fn exit_code(self) -> i32 {
        10 + self as i32
    }

    /// Player-facing explanation and what to do next.
    pub fn zh(self) -> &'static str {
        match self {
            Self::Network => "网络连接失败，无法从下载服务器获取数据。请检查网络后重试，已下载完成的部分会保留。",
            Self::Signature => "签名校验失败：服务器返回的版本信息不可信，已拒绝安装。请稍后再试；如果持续出现，请联系我们。",
            Self::Integrity => "文件校验失败：数据已损坏或被篡改，已拒绝使用。当前已安装的版本没有被改动。",
            Self::DiskFull => "磁盘空间不足。请释放空间或更换安装位置后重试。",
            Self::Permission => "没有写入安装目录的权限。请换一个安装位置，或检查杀毒软件是否拦截了启动器。",
            Self::GameRunning => "游戏正在运行。请先退出游戏再执行此操作。",
            Self::NotInstalled => "游戏尚未安装，请先安装。",
            Self::Busy => "另一个启动器正在使用此安装目录，请稍后再试。",
            Self::LauncherTooOld => "启动器版本过旧，无法安装这个游戏版本。请先更新启动器。",
            Self::Downgrade => "服务器提供的版本比已安装的版本更旧，已拒绝降级。",
            Self::Cancelled => "操作已取消。已下载完成的部分会保留，下次继续。",
            Self::Config => "启动器配置有误。",
            Self::Internal => "启动器发生内部错误。",
            Self::RootMismatch => "这个启动器版本与下载服务器不匹配，请到官网下载最新的启动器。",
            Self::PackFile => "这个文件不能用。",
        }
    }
}

/// A classified failure carried inside an `anyhow::Error` chain.
#[derive(Debug)]
pub struct Failure {
    pub kind: Kind,
    pub detail: String,
}

impl fmt::Display for Failure {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{}", self.detail)
    }
}

impl std::error::Error for Failure {}

pub fn fail(kind: Kind, detail: impl Into<String>) -> anyhow::Error {
    anyhow::Error::new(Failure {
        kind,
        detail: detail.into(),
    })
}

/// Extension for tagging any error with a kind.
pub trait Classify<T> {
    fn kind(self, kind: Kind) -> anyhow::Result<T>;
}

impl<T, E: Into<anyhow::Error>> Classify<T> for Result<T, E> {
    fn kind(self, kind: Kind) -> anyhow::Result<T> {
        self.map_err(|e| {
            let e: anyhow::Error = e.into();
            if e.downcast_ref::<Failure>().is_some() {
                e
            } else {
                let detail = format!("{e:#}");
                e.context(Failure { kind, detail })
            }
        })
    }
}

/// The outermost classified kind; I/O errors map by their `ErrorKind`.
pub fn kind_of(err: &anyhow::Error) -> Kind {
    // `downcast_ref` also sees through `.context(..)` layers.
    if let Some(f) = err.downcast_ref::<Failure>() {
        return f.kind;
    }
    for cause in err.chain() {
        if let Some(f) = cause.downcast_ref::<Failure>() {
            return f.kind;
        }
    }
    for cause in err.chain() {
        if let Some(io) = cause.downcast_ref::<std::io::Error>() {
            match io.kind() {
                std::io::ErrorKind::StorageFull => return Kind::DiskFull,
                std::io::ErrorKind::PermissionDenied | std::io::ErrorKind::ReadOnlyFilesystem => {
                    return Kind::Permission
                }
                _ => {}
            }
        }
    }
    Kind::Internal
}

/// Full Chinese message: explanation plus technical detail.
pub fn zh_message(err: &anyhow::Error) -> String {
    if let Some(f) = err.downcast_ref::<Failure>().filter(|f| f.kind == Kind::PackFile) {
        return f.detail.clone();
    }
    format!("{}\n（详情：{err:#}）", kind_of(err).zh())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn classified_failure_survives_added_context() {
        // Arrange
        let err = fail(Kind::Integrity, "blob abc: stored sha256 mismatch");

        // Act
        let wrapped = err.context("install 42");

        // Assert
        assert_eq!(kind_of(&wrapped), Kind::Integrity);
        assert!(zh_message(&wrapped).contains("文件校验失败"));
    }

    #[test]
    fn io_storage_full_maps_to_disk_full() {
        // Arrange
        let io = std::io::Error::new(std::io::ErrorKind::StorageFull, "no space");

        // Act
        let kind = kind_of(&anyhow::Error::new(io).context("write file"));

        // Assert
        assert_eq!(kind, Kind::DiskFull);
    }

    #[test]
    fn classify_keeps_the_innermost_kind() {
        // Arrange
        let inner: anyhow::Result<()> = Err(fail(Kind::Signature, "bad sig"));

        // Act
        let outer = inner.kind(Kind::Network).unwrap_err();

        // Assert
        assert_eq!(kind_of(&outer), Kind::Signature);
    }
}
