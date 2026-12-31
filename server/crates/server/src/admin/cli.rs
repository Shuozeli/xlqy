//! The words of the admin tool. The client checks them, and the server
//! again: both are the same program.

use std::path::PathBuf;

use clap::{Args, Parser, Subcommand};

/// 管理命令：在服务器运行时查看和修正角色的物品。
/// 会改数据的命令默认只预览，加 --apply 才真的改。
#[derive(Parser, Debug, Clone)]
#[command(name = "server admin", disable_help_subcommand = true)]
pub struct AdminArgs {
    /// 服务器的管理 socket（和服务器的 --admin-socket 相同）
    #[arg(long, env = "XLQY_ADMIN_SOCKET", value_name = "PATH", global = true)]
    pub(super) socket: Option<PathBuf>,
    #[command(subcommand)]
    pub(super) command: AdminCommand,
}

#[derive(Subcommand, Debug, Clone)]
pub(super) enum AdminCommand {
    /// 查物品：全服有多少，在哪些角色的哪个位置
    Find {
        /// 物品名
        item: String,
    },
    /// 看角色：等级、战力、钱、装备等
    Show {
        /// 角色名
        character: String,
    },
    /// 删物品
    Remove {
        /// 物品名
        item: String,
        #[command(flatten)]
        whom: Whom,
        /// 最多删几个（只能和 --character 一起用），不写就全删
        #[arg(long, conflicts_with = "all", value_parser = clap::value_parser!(u32).range(1..))]
        count: Option<u32>,
        #[command(flatten)]
        apply: Apply,
    },
    /// 发物品：发一封带附件的游戏邮件
    Give {
        /// 物品名
        item: String,
        /// 每个角色发几个
        #[arg(long, value_parser = clap::value_parser!(u32).range(1..))]
        count: u32,
        #[command(flatten)]
        whom: Whom,
        /// 邮件标题
        #[arg(long)]
        title: Option<String>,
        /// 邮件正文
        #[arg(long)]
        text: Option<String>,
        #[command(flatten)]
        apply: Apply,
    },
    /// 停服更新前在游戏里通知所有人：现在、还剩 1 分钟、还剩 10 秒各一次。
    /// 只通知，不停服；到时间自己停
    RestartNotice {
        /// 还有几秒停服
        #[arg(long = "in", value_name = "SECONDS", default_value_t = 300,
              value_parser = clap::value_parser!(u32).range(5..=3600), conflicts_with = "cancel")]
        seconds: u32,
        /// 不停了：告诉所有人
        #[arg(long)]
        cancel: bool,
    },
    /// 列出以前的改动；加编号看那一次的详情
    History {
        /// 改动编号
        id: Option<i64>,
        /// 列出最近几次
        #[arg(long, default_value_t = 20)]
        limit: u32,
    },
    /// 物品账本：某个角色或某样东西，什么时候、因为什么、多了或少了多少。
    /// 只读。保留 90 天，从账本开始记录的那天算起
    Ledger(LedgerArgs),
    /// 撤销某一次改动
    Undo {
        /// 改动编号
        id: i64,
        #[command(flatten)]
        apply: Apply,
    },
    /// 按需向在线客户端发起脱敏诊断日志收集，或查看最近请求状态
    DiagLog(DiagLogArgs),
}

#[derive(Args, Debug, Clone)]
#[command(args_conflicts_with_subcommands = true)]
pub(super) struct LedgerArgs {
    #[command(subcommand)]
    pub command: Option<LedgerCommand>,
    /// 角色名
    #[arg(long, value_name = "NAME")]
    pub character: Option<String>,
    /// 物品名，或者 仙币、元宝、元神、声望、寻宝积分、文采
    #[arg(long)]
    pub item: Option<String>,
    /// 从什么时候起：2026-01-02、"2026-01-02 15:04"、3d（3 天前）、12h、30m
    #[arg(long, value_name = "TIME")]
    pub since: Option<String>,
    /// 到什么时候为止，写法一样；只写日期就包括那一天
    #[arg(long, value_name = "TIME")]
    pub until: Option<String>,
    /// 来源里有这几个字：交易、邮件、怪物名、脚本名……
    #[arg(long)]
    pub source: Option<String>,
    /// 一件装备、宠物或坐骑的账本编号（每行里 # 后面的数字）
    #[arg(long, value_name = "ID")]
    pub instance: Option<i64>,
    /// 只列最近几行；合计总是算全部
    #[arg(long, default_value_t = 50, value_parser = clap::value_parser!(u32).range(1..=5000))]
    pub limit: u32,
}

#[derive(Subcommand, Debug, Clone)]
pub(super) enum LedgerCommand {
    /// 某一天谁得到最多，从哪里来
    Top {
        /// 物品名，或者 仙币、元宝、元神、声望、寻宝积分、文采
        #[arg(long)]
        item: String,
        /// 哪一天：2026-01-02、today、yesterday
        #[arg(long, value_name = "DAY", default_value = "today")]
        day: String,
        /// 列出几个角色
        #[arg(long, default_value_t = 20, value_parser = clap::value_parser!(u32).range(1..=1000))]
        limit: u32,
    },
}

#[derive(Args, Debug, Clone)]
pub(super) struct DiagLogArgs {
    #[command(subcommand)]
    pub command: DiagLogCommand,
}

#[derive(Subcommand, Debug, Clone)]
pub(super) enum DiagLogCommand {
    /// 向指定在线角色发送一次性诊断日志上传指令（玩家关闭“发送错误报告”时客户端静默忽略）
    Request {
        /// 目标在线角色名
        #[arg(long, value_name = "NAME")]
        character: String,
        /// 令牌有效期（秒，60..=3600）
        #[arg(long, default_value_t = crate::diag_log::DEFAULT_TTL_SECS, value_parser = clap::value_parser!(u32).range(60..=3600))]
        ttl: u32,
        /// 压缩后最大上传体积（KB，1..=1024）
        #[arg(long, default_value_t = crate::diag_log::DEFAULT_MAX_BYTES / 1024, value_parser = clap::value_parser!(u32).range(1..=1024))]
        max_kb: u32,
        /// 日志范围（逗号分隔，如 game,launcher）
        #[arg(long, default_value = "game,launcher")]
        include: String,
        /// 上传接口 URL（未传时读取 XLQY_DIAG_UPLOAD_URL 环境变量）
        #[arg(long, env = "XLQY_DIAG_UPLOAD_URL", value_name = "URL")]
        upload_url: Option<String>,
    },
    /// 列出最近的诊断日志请求状态
    List {
        /// 最多显示条数
        #[arg(long, default_value_t = 20, value_parser = clap::value_parser!(u32).range(1..=200))]
        limit: u32,
    },
}

#[derive(Args, Debug, Clone)]
#[group(required = true, multiple = false)]
pub(super) struct Whom {
    /// 只对这个角色
    #[arg(long, value_name = "NAME")]
    pub character: Option<String>,
    /// 对所有角色
    #[arg(long)]
    pub all: bool,
}

#[derive(Args, Debug, Clone)]
pub(super) struct Apply {
    /// 真的改。不加就只预览
    #[arg(long, requires = "reason")]
    pub apply: bool,
    /// 为什么改，记进日志（和 --apply 一起必填）
    #[arg(long)]
    pub reason: Option<String>,
}

/// The words of a command, as the log keeps them: without the socket.
pub(super) fn as_typed(words: &[String]) -> String {
    let mut typed = Vec::new();
    let mut words = words.iter();
    while let Some(word) = words.next() {
        if word == "--socket" {
            words.next();
        } else if word.starts_with("--socket=") {
        } else if word.is_empty() || word.contains(char::is_whitespace) {
            typed.push(format!("'{word}'"));
        } else {
            typed.push(word.clone());
        }
    }
    typed.join(" ")
}
