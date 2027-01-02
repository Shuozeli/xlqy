//! The underlying error can contain private URLs, file paths and credentials.
//! Only fixed messages derived from the installer's classification reach the UI.
use xlqy_launcher_core::error::Kind;

pub(super) fn message(kind: Kind, installing: bool) -> &'static str {
    match kind {
        Kind::Network if installing => "更新下载中断，请检查网络后重新检测。已完成的部分会保留。",
        Kind::Network => "无法连接更新服务器，请切换网络后重新检测。",
        Kind::DiskFull => "手机存储空间不足，请释放空间后重新检测。请勿清除游戏数据。",
        Kind::Permission => "无法写入游戏目录，请检查设备存储权限后重新检测。",
        Kind::Signature | Kind::RootMismatch => {
            "更新签名验证失败，已停止安装。请稍后重试或使用群文件中的完整安装包。"
        }
        Kind::Integrity => "更新文件校验失败，请切换网络后重新检测。",
        Kind::Busy | Kind::GameRunning => "更新文件正被占用，请稍后重新检测。",
        Kind::LauncherTooOld => "当前安卓安装包版本过低，无法自动更新，请下载新版安装包覆盖安装。",
        Kind::Downgrade => "更新服务器提供的版本较旧，已阻止降级，请稍后重新检测。",
        Kind::Cancelled => "更新已取消，点「重新检测」继续。",
        Kind::Config => "自动更新配置不可用，请下载新版安卓安装包覆盖安装。",
        Kind::NotInstalled | Kind::PackFile => "安装文件不完整，请下载新版安卓安装包覆盖安装。",
        Kind::Internal if installing => {
            "安装更新失败，请重新检测。若仍失败，请用新版安装包覆盖安装。"
        }
        Kind::Internal => "读取更新信息失败，请重新检测。若仍失败，请用新版安装包覆盖安装。",
    }
}
