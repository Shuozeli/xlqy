//! 教程 on the desktop: the system's own way to open a web page. The address
//! comes from the fixed table of `xlqy_core::guide_links`.

use std::process::Command;

use xlqy_core::guide_links::{self, Opening, WebsitePage};

/// Looking the website up may take seconds without a network, so not here.
pub fn open(page: WebsitePage) {
    std::thread::spawn(move || {
        crate::runtime::guide_page::report(page, try_open(&page.url()));
    });
}

fn try_open(url: &str) -> Opening {
    if !guide_links::website_in_reach() {
        return Opening::Offline;
    }
    match opener(url).status() {
        Ok(status) if status.success() => Opening::Opened,
        _ => Opening::Failed,
    }
}

/// No shell takes part, so the address stays one argument.
fn opener(url: &str) -> Command {
    let (program, arguments): (&str, &[&str]) = if cfg!(target_os = "windows") {
        ("rundll32.exe", &["url.dll,FileProtocolHandler"])
    } else if cfg!(target_os = "macos") {
        ("/usr/bin/open", &[])
    } else {
        ("xdg-open", &[])
    };
    let mut command = Command::new(program);
    command.args(arguments).arg(url);
    command
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_address_is_the_last_single_argument() {
        // Arrange
        let url = xlqy_core::guide_links::url(xlqy_core::guide_links::GuideTopic::Alchemy);

        // Act
        let command = opener(&url);

        // Assert
        assert_eq!(command.get_args().last().unwrap(), url.as_str());
    }
}
