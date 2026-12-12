use super::Platform;

/// `desktop-shell=electron` is the desktop shell; its `asset-source` is
/// `local` or `remote`. A shell page without the parameter (or with another
/// value) is local: every shell that reads a remote origin says so.
pub(crate) fn parse_platform(desktop_shell: Option<&str>, asset_source: Option<&str>) -> Platform {
    if desktop_shell.map(str::trim) != Some("electron") {
        return Platform::Web;
    }
    match asset_source.map(str::trim) {
        Some("remote") => Platform::DesktopRemote,
        _ => Platform::DesktopLocal,
    }
}
