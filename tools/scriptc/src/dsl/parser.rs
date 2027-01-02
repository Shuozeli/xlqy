//! Recursive-descent parser for `.xlqy` script DSL files.

use crate::dsl::ast::*;
use crate::dsl::lexer::{tokenize, Token, TokenKind};
use crate::input::IrSource;
use anyhow::{bail, Result};

struct Parser {
    tokens: Vec<Token>,
    pos: usize,
}

impl Parser {
    fn new(tokens: Vec<Token>) -> Self {
        Self { tokens, pos: 0 }
    }

    fn peek_kind(&self) -> &TokenKind {
        &self.tokens[self.pos].kind
    }

    fn line(&self) -> u32 {
        self.tokens[self.pos].line
    }

    fn bump(&mut self) -> Token {
        let tok = self.tokens[self.pos].clone();
        if self.pos + 1 < self.tokens.len() {
            self.pos += 1;
        }
        tok
    }

    fn expect(&mut self, expected: TokenKind) -> Result<()> {
        if *self.peek_kind() == expected {
            self.bump();
            Ok(())
        } else {
            bail!(
                "line {}: expected {:?}, found {:?}",
                self.line(),
                expected,
                self.peek_kind()
            )
        }
    }

    fn expect_ident(&mut self) -> Result<String> {
        match self.bump() {
            Token {
                kind: TokenKind::Ident(s),
                ..
            } => Ok(s),
            other => bail!("line {}: expected identifier, found {:?}", other.line, other.kind),
        }
    }

    fn expect_name_or_int(&mut self) -> Result<String> {
        match self.bump() {
            Token {
                kind: TokenKind::Ident(s),
                ..
            } => Ok(s),
            Token {
                kind: TokenKind::Int(n),
                ..
            } => Ok(n.to_string()),
            Token {
                kind: TokenKind::Str(s),
                ..
            } => Ok(s),
            other => bail!("line {}: expected name, found {:?}", other.line, other.kind),
        }
    }

    fn expect_str(&mut self) -> Result<String> {
        match self.bump() {
            Token {
                kind: TokenKind::Str(s),
                ..
            } => Ok(s),
            other => bail!("line {}: expected string, found {:?}", other.line, other.kind),
        }
    }

    fn expect_int(&mut self) -> Result<i64> {
        match self.bump() {
            Token {
                kind: TokenKind::Int(n),
                ..
            } => Ok(n),
            other => bail!("line {}: expected integer, found {:?}", other.line, other.kind),
        }
    }

    fn expect_var(&mut self) -> Result<String> {
        match self.bump() {
            Token {
                kind: TokenKind::Var(v),
                ..
            } => Ok(v),
            other => bail!("line {}: expected $variable, found {:?}", other.line, other.kind),
        }
    }

    fn eat_ident(&mut self, name: &str) -> bool {
        if matches!(self.peek_kind(), TokenKind::Ident(s) if s == name) {
            self.bump();
            true
        } else {
            false
        }
    }

    fn parse_opt_raw_tag(&mut self) -> Result<Option<String>> {
        if *self.peek_kind() == TokenKind::RawTag {
            self.bump();
            self.expect(TokenKind::LParen)?;
            let s = self.expect_str()?;
            self.expect(TokenKind::RParen)?;
            Ok(Some(s))
        } else {
            Ok(None)
        }
    }

    fn parse_file(&mut self) -> Result<DslFile> {
        let attrs = self.parse_attrs()?;
        let header = self.parse_header()?;
        self.expect(TokenKind::LBrace)?;
        let body = self.parse_block_stmts()?;
        self.expect(TokenKind::RBrace)?;
        self.expect(TokenKind::Eof)?;
        Ok(DslFile {
            attrs,
            header,
            body,
        })
    }

    fn parse_attrs(&mut self) -> Result<DslAttrs> {
        let mut attrs = DslAttrs::default();
        while *self.peek_kind() == TokenKind::Hash {
            self.bump();
            self.expect(TokenKind::LBracket)?;
            let name = self.expect_ident()?;
            match name.as_str() {
                "keep_raw" => attrs.keep_raw = true,
                "no_implicit_proc" => attrs.no_implicit_proc = true,
                "allow" => {
                    self.expect(TokenKind::LParen)?;
                    loop {
                        let flag = self.expect_ident()?;
                        match flag.as_str() {
                            "legacy_consume" => attrs.allow_legacy_consume = true,
                            "legacy_unbalanced" => attrs.allow_legacy_unbalanced = true,
                            "legacy_truncated" => attrs.allow_legacy_truncated = true,
                            other => bail!("line {}: unknown allow flag '{other}'", self.line()),
                        }
                        if *self.peek_kind() == TokenKind::Comma {
                            self.bump();
                        } else {
                            break;
                        }
                    }
                    self.expect(TokenKind::RParen)?;
                }
                "entry" => {
                    self.expect(TokenKind::LParen)?;
                    attrs.entry_procedure = Some(self.expect_str()?);
                    self.expect(TokenKind::RParen)?;
                }
                "status" => {
                    self.expect(TokenKind::LParen)?;
                    attrs.parse_status = Some(self.expect_str()?);
                    if *self.peek_kind() == TokenKind::Comma {
                        self.bump();
                        let k = self.expect_ident()?;
                        if k != "first_invalid_line" {
                            bail!("line {}: unknown status arg '{k}'", self.line());
                        }
                        self.expect(TokenKind::Eq)?;
                        attrs.first_invalid_line = Some(self.expect_int()? as u32);
                    }
                    self.expect(TokenKind::RParen)?;
                }
                "source" => {
                    self.expect(TokenKind::LParen)?;
                    let mut src = IrSource::default();
                    while *self.peek_kind() != TokenKind::RParen {
                        let k = self.expect_ident()?;
                        self.expect(TokenKind::Eq)?;
                        match k.as_str() {
                            "path" => src.path = self.expect_str()?,
                            "sha256" => src.sha256 = self.expect_str()?,
                            "bytes" => src.bytes = self.expect_int()? as usize,
                            "encoding" => src.encoding = self.expect_str()?,
                            "decode_replacement" => {
                                let b = self.expect_ident()?;
                                src.decode_replacement = b == "true";
                            }
                            other => bail!("line {}: unknown source key '{other}'", self.line()),
                        }
                        if *self.peek_kind() == TokenKind::Comma {
                            self.bump();
                        } else {
                            break;
                        }
                    }
                    self.expect(TokenKind::RParen)?;
                    attrs.source = Some(src);
                }
                other => bail!("line {}: unknown attribute '#[{other}]'", self.line()),
            }
            self.expect(TokenKind::RBracket)?;
        }
        Ok(attrs)
    }

    fn parse_header(&mut self) -> Result<ScriptHeader> {
        let kw = self.expect_ident()?;
        match kw.as_str() {
            "on_use" => {
                let kind = self.expect_ident()?;
                if kind != "item" {
                    bail!("line {}: expected 'item' after 'on_use'", self.line());
                }
                self.expect(TokenKind::LParen)?;
                let item_name = self.expect_str()?;
                self.expect(TokenKind::RParen)?;
                let id = if self.eat_ident("id") {
                    self.expect_str()?
                } else {
                    format!(r"task\物品\{item_name}.txt")
                };
                let virtual_path = if self.eat_ident("vpath") {
                    self.expect_str()?
                } else {
                    format!("task/物品/{item_name}.txt")
                };
                Ok(ScriptHeader::OnUse {
                    item_name,
                    id,
                    virtual_path,
                })
            }
            "on_talk" => {
                let kind = self.expect_ident()?;
                if kind != "npc" {
                    bail!("line {}: expected 'npc' after 'on_talk'", self.line());
                }
                self.expect(TokenKind::LParen)?;
                let npc_path = self.expect_str()?;
                self.expect(TokenKind::RParen)?;
                let id = if self.eat_ident("id") {
                    self.expect_str()?
                } else {
                    format!("talk\\{}.txt", npc_path.replace('/', "\\"))
                };
                let virtual_path = if self.eat_ident("vpath") {
                    self.expect_str()?
                } else {
                    format!("talk/{}.txt", npc_path.replace('\\', "/"))
                };
                Ok(ScriptHeader::OnTalk {
                    npc_path,
                    id,
                    virtual_path,
                })
            }
            "script" => {
                let runtime = self.expect_ident()?;
                if runtime != "server" && runtime != "client" {
                    bail!("line {}: expected 'server' or 'client' runtime", self.line());
                }
                let id = self.expect_str()?;
                let virtual_path = if self.eat_ident("vpath") {
                    self.expect_str()?
                } else {
                    id.replace('\\', "/")
                };
                Ok(ScriptHeader::Script {
                    runtime,
                    id,
                    virtual_path,
                })
            }
            other => bail!("line {}: expected script header (on_use / on_talk / script), found '{other}'", self.line()),
        }
    }

    fn parse_block_stmts(&mut self) -> Result<Vec<DslStmt>> {
        let mut stmts = Vec::new();
        while !matches!(self.peek_kind(), TokenKind::RBrace | TokenKind::Eof) {
            if *self.peek_kind() == TokenKind::Semicolon {
                self.bump();
                continue;
            }
            stmts.push(self.parse_stmt()?);
        }
        Ok(stmts)
    }

    fn parse_stmt(&mut self) -> Result<DslStmt> {
        let explicit_line = if let TokenKind::LineTag(n) = *self.peek_kind() {
            self.bump();
            Some(n)
        } else {
            None
        };
        let line = explicit_line.unwrap_or_else(|| self.line());
        let kw = self.expect_ident()?;

        let kind = match kw.as_str() {
            "proc" => {
                let name = self.expect_name_or_int()?;
                let _open_raw = self.parse_opt_raw_tag()?;
                self.expect(TokenKind::LBrace)?;
                let body = self.parse_block_stmts()?;
                let close_tok_line = self.line();
                self.expect(TokenKind::RBrace)?;
                let end_line = if let TokenKind::LineTag(n) = *self.peek_kind() {
                    self.bump();
                    n
                } else {
                    close_tok_line
                };
                let end_raw = self.parse_opt_raw_tag()?;
                return Ok(DslStmt {
                    line,
                    raw: _open_raw,
                    kind: DslStmtKind::Proc {
                        name,
                        body,
                        end_line,
                        end_raw,
                    },
                });
            }
            "proc_open" => {
                let name = self.expect_name_or_int()?;
                DslStmtKind::ProcOpen { name }
            }
            "end_proc" => DslStmtKind::EndProc,
            "label" => {
                let name = self.expect_name_or_int()?;
                self.expect(TokenKind::Colon)?;
                DslStmtKind::Label { name }
            }
            "let" => {
                let var = self.expect_var()?;
                let target_raw = self.parse_opt_raw_tag()?;
                self.expect(TokenKind::Eq)?;
                let value = self.expect_int()?;
                DslStmtKind::Let {
                    var,
                    value,
                    target_raw,
                    value_raw: None,
                }
            }
            "if" => return self.parse_if(line, false),
            "if_open" => return self.parse_if(line, true),
            "end_if" => DslStmtKind::EndIf,
            "call" => {
                let target = self.expect_name_or_int()?;
                DslStmtKind::Call {
                    target,
                    target_raw: None,
                }
            }
            "goto" => {
                let target = self.expect_name_or_int()?;
                DslStmtKind::Goto {
                    target,
                    target_raw: None,
                }
            }
            "return" => DslStmtKind::Return,
            "consume_self" => {
                self.expect(TokenKind::LParen)?;
                self.expect(TokenKind::RParen)?;
                DslStmtKind::ConsumeSelf
            }
            "keep_item" => {
                self.expect(TokenKind::LParen)?;
                self.expect(TokenKind::RParen)?;
                DslStmtKind::KeepItem
            }
            "say" => self.parse_say()?,
            "choose" => self.parse_choose()?,
            "prompt_choice" => self.parse_prompt_choice()?,
            "read_choice" => self.parse_read_choice()?,
            "run_task" => self.parse_handoff("RunTask", "server")?,
            "run_script" => self.parse_handoff("RunScript", "client")?,
            "comment" => {
                self.expect(TokenKind::LParen)?;
                let text = self.expect_str()?;
                self.expect(TokenKind::RParen)?;
                DslStmtKind::Comment(text)
            }
            "unsupported" => self.parse_unsupported()?,
            other => {
                self.expect(TokenKind::LParen)?;
                let args = self.parse_arg_list()?;
                self.expect(TokenKind::RParen)?;
                DslStmtKind::HostCall {
                    host_name: other.to_owned(),
                    args,
                }
            }
        };
        let raw = self.parse_opt_raw_tag()?;
        Ok(DslStmt { line, raw, kind })
    }

    fn parse_cond_operand(&mut self) -> Result<DslCondOperand> {
        match self.peek_kind().clone() {
            TokenKind::Var(name) => {
                self.bump();
                let raw = self.parse_opt_raw_tag()?;
                Ok(DslCondOperand::Var { name, raw })
            }
            TokenKind::Int(value) => {
                self.bump();
                let raw = self.parse_opt_raw_tag()?;
                Ok(DslCondOperand::Int { value, raw })
            }
            TokenKind::Ident(ref k) if k == "invalid" => {
                self.bump();
                self.expect(TokenKind::LParen)?;
                let name = self.expect_str()?;
                let raw = if *self.peek_kind() == TokenKind::Comma {
                    self.bump();
                    let rk = self.expect_ident()?;
                    if rk != "raw" {
                        bail!("line {}: expected raw= in invalid()", self.line());
                    }
                    self.expect(TokenKind::Eq)?;
                    self.expect_str()?
                } else {
                    name.clone()
                };
                self.expect(TokenKind::RParen)?;
                Ok(DslCondOperand::Invalid { name, raw })
            }
            other => bail!("line {}: expected condition operand, found {:?}", self.line(), other),
        }
    }

    fn parse_if(&mut self, line: u32, open_only: bool) -> Result<DslStmt> {
        self.expect(TokenKind::LParen)?;
        let left = self.parse_cond_operand()?;
        let op = match self.bump() {
            Token {
                kind: TokenKind::Op(op),
                ..
            } => op,
            other => bail!("line {}: expected comparison operator, found {:?}", other.line, other.kind),
        };
        let right = self.parse_cond_operand()?;
        self.expect(TokenKind::RParen)?;
        let open_raw = self.parse_opt_raw_tag()?;
        if open_only {
            return Ok(DslStmt {
                line,
                raw: open_raw,
                kind: DslStmtKind::IfOpen { left, op, right },
            });
        }
        self.expect(TokenKind::LBrace)?;
        let then_body = self.parse_block_stmts()?;
        let close_line = self.line();
        self.expect(TokenKind::RBrace)?;
        let end_line = if let TokenKind::LineTag(n) = *self.peek_kind() {
            self.bump();
            n
        } else {
            close_line
        };
        let end_raw = self.parse_opt_raw_tag()?;
        let else_body = if self.eat_ident("else") {
            self.expect(TokenKind::LBrace)?;
            let body = self.parse_block_stmts()?;
            self.expect(TokenKind::RBrace)?;
            Some(body)
        } else {
            None
        };
        Ok(DslStmt {
            line,
            raw: open_raw,
            kind: DslStmtKind::If {
                left,
                op,
                right,
                then_body,
                else_body,
                end_line,
                end_raw,
            },
        })
    }

    fn parse_text(&mut self) -> Result<DslText> {
        if self.eat_ident("tr") {
            self.expect(TokenKind::LParen)?;
            let key = self.expect_str()?;
            self.expect(TokenKind::Comma)?;
            let zh_default = self.expect_str()?;
            self.expect(TokenKind::RParen)?;
            Ok(DslText::Tr { key, zh_default })
        } else {
            Ok(DslText::Plain(self.expect_str()?))
        }
    }

    fn parse_say(&mut self) -> Result<DslStmtKind> {
        self.expect(TokenKind::LParen)?;
        let speaker = self.expect_str()?;
        self.expect(TokenKind::Comma)?;
        let text = self.parse_text()?;
        let mut portrait = String::new();
        let mut id = String::new();
        let mut explicit_args = None;
        while *self.peek_kind() == TokenKind::Comma {
            self.bump();
            if *self.peek_kind() == TokenKind::RParen {
                break;
            }
            let k = self.expect_ident()?;
            self.expect(TokenKind::Eq)?;
            match k.as_str() {
                "portrait" => portrait = self.expect_str()?,
                "id" => id = self.expect_str()?,
                "args" => {
                    self.expect(TokenKind::LBracket)?;
                    explicit_args = Some(self.parse_arg_list_until(TokenKind::RBracket)?);
                    self.expect(TokenKind::RBracket)?;
                }
                other => bail!("line {}: unknown say() parameter '{other}'", self.line()),
            }
        }
        self.expect(TokenKind::RParen)?;
        Ok(DslStmtKind::Say {
            id,
            portrait,
            speaker,
            text,
            explicit_args,
        })
    }

    fn parse_choose(&mut self) -> Result<DslStmtKind> {
        self.expect(TokenKind::LParen)?;
        let mut speaker = String::new();
        let mut portrait = String::new();
        let mut id = String::new();
        let mut into_var = "S".to_owned();
        let mut first = true;
        while *self.peek_kind() != TokenKind::RParen {
            if !first {
                self.expect(TokenKind::Comma)?;
                if *self.peek_kind() == TokenKind::RParen {
                    break;
                }
            }
            first = false;
            if let TokenKind::Str(s) = self.peek_kind().clone() {
                self.bump();
                speaker = s;
                continue;
            }
            let k = self.expect_ident()?;
            self.expect(TokenKind::Eq)?;
            match k.as_str() {
                "speaker" => speaker = self.expect_str()?,
                "portrait" => portrait = self.expect_str()?,
                "id" => id = self.expect_str()?,
                "into" => into_var = self.expect_var()?,
                other => bail!("line {}: unknown choose() parameter '{other}'", self.line()),
            }
        }
        self.expect(TokenKind::RParen)?;
        self.expect(TokenKind::LBrace)?;
        let mut options = Vec::new();
        while *self.peek_kind() != TokenKind::RBrace {
            let opt_line = self.line();
            let kw = self.expect_ident()?;
            if kw != "option" {
                bail!("line {opt_line}: expected 'option' inside choose block, found '{kw}'");
            }
            let label = self.parse_text()?;
            self.expect(TokenKind::FatArrow)?;
            let body = if *self.peek_kind() == TokenKind::LBrace {
                self.bump();
                let stmts = self.parse_block_stmts()?;
                self.expect(TokenKind::RBrace)?;
                stmts
            } else {
                vec![self.parse_stmt()?]
            };
            options.push(ChooseOption {
                line: opt_line,
                label,
                body,
            });
        }
        self.expect(TokenKind::RBrace)?;
        Ok(DslStmtKind::Choose {
            id,
            portrait,
            speaker,
            into_var,
            options,
        })
    }

    fn parse_prompt_choice(&mut self) -> Result<DslStmtKind> {
        self.expect(TokenKind::LParen)?;
        let mut speaker = String::new();
        let mut portrait = String::new();
        let mut id = String::new();
        let mut choices = Vec::new();
        let mut explicit_args = None;
        while *self.peek_kind() != TokenKind::RParen {
            if *self.peek_kind() == TokenKind::LBracket {
                self.bump();
                while *self.peek_kind() != TokenKind::RBracket {
                    let ordinal = self.expect_int()?;
                    self.expect(TokenKind::FatArrow)?;
                    self.expect(TokenKind::LParen)?;
                    let cid = self.expect_str()?;
                    self.expect(TokenKind::Comma)?;
                    let label = self.parse_text()?;
                    self.expect(TokenKind::RParen)?;
                    choices.push(PromptChoiceEntry {
                        ordinal,
                        id: cid,
                        label,
                    });
                    if *self.peek_kind() == TokenKind::Comma {
                        self.bump();
                    } else {
                        break;
                    }
                }
                self.expect(TokenKind::RBracket)?;
            } else {
                let k = self.expect_ident()?;
                self.expect(TokenKind::Eq)?;
                match k.as_str() {
                    "speaker" => speaker = self.expect_str()?,
                    "portrait" => portrait = self.expect_str()?,
                    "id" => id = self.expect_str()?,
                    "args" => {
                        self.expect(TokenKind::LBracket)?;
                        explicit_args = Some(self.parse_arg_list_until(TokenKind::RBracket)?);
                        self.expect(TokenKind::RBracket)?;
                    }
                    other => bail!("line {}: unknown prompt_choice parameter '{other}'", self.line()),
                }
            }
            if *self.peek_kind() == TokenKind::Comma {
                self.bump();
            }
        }
        self.expect(TokenKind::RParen)?;
        Ok(DslStmtKind::PromptChoice {
            id,
            portrait,
            speaker,
            choices,
            explicit_args,
        })
    }

    fn parse_read_choice(&mut self) -> Result<DslStmtKind> {
        self.expect(TokenKind::LParen)?;
        let var = self.expect_var()?;
        let mut explicit_args = None;
        if *self.peek_kind() == TokenKind::Comma {
            self.bump();
            let k = self.expect_ident()?;
            if k != "args" {
                bail!("line {}: unknown read_choice parameter '{k}'", self.line());
            }
            self.expect(TokenKind::Eq)?;
            self.expect(TokenKind::LBracket)?;
            explicit_args = Some(self.parse_arg_list_until(TokenKind::RBracket)?);
            self.expect(TokenKind::RBracket)?;
        }
        self.expect(TokenKind::RParen)?;
        Ok(DslStmtKind::ReadChoice { var, explicit_args })
    }

    fn parse_handoff(&mut self, host_name: &str, target_runtime: &str) -> Result<DslStmtKind> {
        self.expect(TokenKind::LParen)?;
        let path = self.expect_str()?;
        let mut normalized_target = None;
        let mut resolution = None;
        let mut explicit_args = None;
        while *self.peek_kind() == TokenKind::Comma {
            self.bump();
            if *self.peek_kind() == TokenKind::RParen {
                break;
            }
            let k = self.expect_ident()?;
            self.expect(TokenKind::Eq)?;
            match k.as_str() {
                "target" => normalized_target = Some(self.expect_str()?),
                "resolution" => resolution = Some(self.expect_str()?),
                "args" => {
                    self.expect(TokenKind::LBracket)?;
                    explicit_args = Some(self.parse_arg_list_until(TokenKind::RBracket)?);
                    self.expect(TokenKind::RBracket)?;
                }
                other => bail!("line {}: unknown handoff parameter '{other}'", self.line()),
            }
        }
        self.expect(TokenKind::RParen)?;
        Ok(DslStmtKind::ScriptHandoff {
            host_name: host_name.to_owned(),
            target_runtime: target_runtime.to_owned(),
            path,
            normalized_target,
            resolution,
            explicit_args,
        })
    }

    fn parse_unsupported(&mut self) -> Result<DslStmtKind> {
        self.expect(TokenKind::LParen)?;
        let mut token = String::new();
        let mut reason = String::new();
        while *self.peek_kind() != TokenKind::RParen {
            let k = self.expect_ident()?;
            self.expect(TokenKind::Eq)?;
            match k.as_str() {
                "token" => token = self.expect_str()?,
                "reason" => reason = self.expect_str()?,
                other => bail!("line {}: unknown unsupported parameter '{other}'", self.line()),
            }
            if *self.peek_kind() == TokenKind::Comma {
                self.bump();
            } else {
                break;
            }
        }
        self.expect(TokenKind::RParen)?;
        Ok(DslStmtKind::Unsupported { token, reason })
    }

    fn parse_arg_list(&mut self) -> Result<Vec<DslArg>> {
        self.parse_arg_list_until(TokenKind::RParen)
    }

    fn parse_arg_list_until(&mut self, end: TokenKind) -> Result<Vec<DslArg>> {
        let mut args = Vec::new();
        while *self.peek_kind() != end {
            args.push(self.parse_arg()?);
            if *self.peek_kind() == TokenKind::Comma {
                self.bump();
                if *self.peek_kind() == end {
                    break;
                }
            } else {
                break;
            }
        }
        Ok(args)
    }

    fn parse_arg(&mut self) -> Result<DslArg> {
        let kind = match self.peek_kind().clone() {
            TokenKind::Int(n) => {
                self.bump();
                DslArgKind::Int(n)
            }
            TokenKind::Str(s) => {
                self.bump();
                DslArgKind::String(s)
            }
            TokenKind::Var(v) => {
                self.bump();
                DslArgKind::Var(v)
            }
            TokenKind::Underscore => {
                self.bump();
                DslArgKind::Empty
            }
            TokenKind::Ident(ref id) if id == "true" => {
                self.bump();
                DslArgKind::Bool(true)
            }
            TokenKind::Ident(ref id) if id == "false" => {
                self.bump();
                DslArgKind::Bool(false)
            }
            TokenKind::Ident(ref id) if id == "tr" => {
                self.bump();
                self.expect(TokenKind::LParen)?;
                let key = self.expect_str()?;
                self.expect(TokenKind::Comma)?;
                let zh_default = self.expect_str()?;
                self.expect(TokenKind::RParen)?;
                DslArgKind::Tr { key, zh_default }
            }
            TokenKind::Ident(ref id)
                if matches!(id.as_str(), "item" | "npc" | "map" | "skill" | "quest") =>
            {
                let tag = id.clone();
                self.bump();
                self.expect(TokenKind::LParen)?;
                let value = self.expect_str()?;
                self.expect(TokenKind::RParen)?;
                DslArgKind::TypedRef { kind: tag, value }
            }
            TokenKind::Ident(ref id) if id == "malformed" => {
                self.bump();
                self.expect(TokenKind::LParen)?;
                let value = self.expect_str()?;
                self.expect(TokenKind::RParen)?;
                DslArgKind::MalformedString(value)
            }
            TokenKind::Ident(ref id) if id == "var" => {
                self.bump();
                self.expect(TokenKind::LParen)?;
                let value = self.expect_str()?;
                self.expect(TokenKind::RParen)?;
                DslArgKind::Var(value)
            }
            TokenKind::Ident(ref id) if id == "raw" => {
                self.bump();
                self.expect(TokenKind::LParen)?;
                let value = self.expect_str()?;
                self.expect(TokenKind::RParen)?;
                DslArgKind::Raw(value)
            }
            other => bail!("line {}: unexpected argument token {:?}", self.line(), other),
        };
        let raw_override = self.parse_opt_raw_tag()?;
        Ok(DslArg { kind, raw_override })
    }
}

pub fn parse_dsl(source: &str) -> Result<DslFile> {
    let tokens = tokenize(source)?;
    let mut parser = Parser::new(tokens);
    parser.parse_file()
}
