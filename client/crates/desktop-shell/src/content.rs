//! The game content directory (desktop/electron/content.js): `data/` for the
//! local server and `assets/` for both. The launcher passes
//! `--xlqy-content <dir>` (or `=<dir>`, or `XLQY_CONTENT_DIR`); without one
//! the packaged layout next to the executable is used.

use std::path::{Path, PathBuf};

use crate::{Environment, ShellError};

const FLAG: &str = "--xlqy-content";
const VARIABLE: &str = "XLQY_CONTENT_DIR";
const HINT: &str =
    "请在启动器中选择“验证并修复”，或用 --xlqy-content <目录> 指定完整的游戏内容目录。";

/// Paths every content directory must have: `(relative path, is a directory)`.
const REQUIRED: [(&str, bool); 4] = [
    ("data", true),
    ("assets", true),
    ("assets/asset-registry.json", false),
    ("data/tasks/task_ir.json", false),
];

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Content {
    pub root: PathBuf,
    pub data: PathBuf,
    pub assets: PathBuf,
}

fn requested(args: &[String], environment: &Environment) -> Result<Option<PathBuf>, ShellError> {
    let missing = || ShellError(format!("启动参数 {FLAG} 缺少内容目录。"));
    for (index, arg) in args.iter().enumerate() {
        if arg == FLAG {
            return match args.get(index + 1) {
                Some(next) if !next.is_empty() && !next.starts_with("--") => Ok(Some(next.into())),
                _ => Err(missing()),
            };
        }
        if let Some(dir) = arg
            .strip_prefix(FLAG)
            .and_then(|rest| rest.strip_prefix('='))
        {
            return if dir.is_empty() {
                Err(missing())
            } else {
                Ok(Some(dir.into()))
            };
        }
    }
    Ok(environment.path(VARIABLE).map(PathBuf::from))
}

fn validate(dir: &Path) -> Result<Content, ShellError> {
    let shown = dir.display();
    if !dir.exists() {
        return Err(ShellError(format!("找不到游戏内容目录：{shown}\n{HINT}")));
    }
    if !dir.is_dir() {
        return Err(ShellError(format!("游戏内容路径不是目录：{shown}\n{HINT}")));
    }
    let problems: Vec<String> = REQUIRED
        .iter()
        .filter_map(|&(relative, wants_directory)| problem(dir, relative, wants_directory))
        .collect();
    if !problems.is_empty() {
        return Err(ShellError(format!(
            "游戏内容目录不完整：{shown}\n{}\n{HINT}",
            problems.join("\n")
        )));
    }
    Ok(Content {
        root: dir.to_path_buf(),
        data: dir.join("data"),
        assets: dir.join("assets"),
    })
}

fn problem(root: &Path, relative: &str, wants_directory: bool) -> Option<String> {
    let path = root.join(relative);
    let Ok(metadata) = std::fs::metadata(&path) else {
        return Some(format!("缺少 {relative}"));
    };
    if metadata.is_dir() != wants_directory {
        let wanted = if wants_directory { "目录" } else { "文件" };
        return Some(format!("{relative} 类型不对（应为{wanted}）"));
    }
    let readable = if wants_directory {
        std::fs::read_dir(&path).is_ok()
    } else {
        std::fs::File::open(&path).is_ok()
    };
    (!readable).then(|| format!("无法读取 {relative}"))
}

/// The content directory: an explicit request (relative to `cwd`), else the
/// packaged one. A bad request never falls back to the packaged content.
pub fn resolve_content(
    args: &[String],
    environment: &Environment,
    cwd: &Path,
    packaged: &Path,
) -> Result<Content, ShellError> {
    match requested(args, environment)? {
        Some(dir) => validate(&cwd.join(dir)),
        None => validate(packaged).map_err(|_| {
            ShellError(format!(
                "未找到游戏内容（{}）。\n请通过启动器启动游戏，或用 --xlqy-content <目录> ／环境变量 {VARIABLE} 指定游戏内容目录。",
                packaged.display()
            ))
        }),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::store::tests::TemporaryDirectory;

    fn complete(name: &str) -> TemporaryDirectory {
        let directory = TemporaryDirectory::new(name);
        std::fs::create_dir_all(directory.path().join("data/tasks")).unwrap();
        std::fs::create_dir_all(directory.path().join("assets")).unwrap();
        std::fs::write(directory.path().join("assets/asset-registry.json"), "{}").unwrap();
        std::fs::write(directory.path().join("data/tasks/task_ir.json"), "{}").unwrap();
        directory
    }

    fn args(values: &[&str]) -> Vec<String> {
        values.iter().map(|value| (*value).to_owned()).collect()
    }

    #[test]
    fn the_argument_wins_over_the_environment_and_both_spellings_work() {
        // Arrange
        let content = complete("content-argument");
        let parent = content.path().parent().unwrap();
        let name = content.path().file_name().unwrap().to_str().unwrap();
        let environment = Environment::from_pairs(&[(VARIABLE, "/nowhere")]);

        // Act
        let split = resolve_content(&args(&[FLAG, name]), &environment, parent, parent);
        let joined = resolve_content(
            &args(&[&format!("{FLAG}={name}")]),
            &environment,
            parent,
            parent,
        );

        // Assert
        assert_eq!(split.unwrap().assets, content.path().join("assets"));
        assert_eq!(joined.unwrap().data, content.path().join("data"));
    }

    #[test]
    fn packaged_content_is_used_without_a_request() {
        // Arrange
        let content = complete("content-packaged");

        // Act
        let found = resolve_content(&[], &Environment::default(), Path::new("/"), content.path());

        // Assert
        assert_eq!(found.unwrap().root, content.path());
    }

    #[test]
    fn an_incomplete_request_names_the_problem_and_never_falls_back() {
        // Arrange
        let packaged = complete("content-fallback");
        let broken = complete("content-broken");
        std::fs::remove_file(broken.path().join("data/tasks/task_ir.json")).unwrap();
        let flag = format!("{FLAG}={}", broken.path().display());

        // Act
        let error = resolve_content(
            &args(&[&flag]),
            &Environment::default(),
            Path::new("/"),
            packaged.path(),
        )
        .unwrap_err();

        // Assert
        assert!(error.0.contains("缺少 data/tasks/task_ir.json"), "{error}");
        assert!(error.0.contains("验证并修复"), "{error}");
    }

    #[test]
    fn a_flag_without_a_directory_is_refused() {
        // Arrange
        let cases = [
            args(&[FLAG]),
            args(&[FLAG, "--offline"]),
            args(&["--xlqy-content="]),
        ];

        // Act
        let results = cases.map(|args| {
            resolve_content(
                &args,
                &Environment::default(),
                Path::new("/"),
                Path::new("/"),
            )
        });

        // Assert
        assert!(results.iter().all(Result::is_err));
    }
}
