//! Turns tokens into the entries of a config.

use std::rc::Rc;

use crate::color::Color;
use crate::error::{Pos, Result, err};
use crate::lexer::{Tok, Token};

#[derive(Clone, Debug)]
pub struct Expr {
    pub pos: Pos,
    pub kind: ExprKind,
}

#[derive(Clone, Debug)]
pub enum ExprKind {
    Num(f64),
    Str(String),
    Color(Color),
    Name(String),
    List(Vec<Expr>),
    /// `linear(#fff, #000)`
    Call(String, Vec<Arg>),
}

#[derive(Clone, Debug)]
pub struct Arg {
    pub name: Option<String>,
    pub value: Expr,
}

pub type Block = Rc<Vec<Entry>>;

#[derive(Clone, Debug)]
pub struct Entry {
    pub pos: Pos,
    pub kind: EntryKind,
}

#[derive(Clone, Debug)]
pub enum EntryKind {
    /// `gold = #ffc531`
    Name(String, Expr),
    /// `at: 10, 20`
    Setting(String, Vec<Arg>),
    /// `circle eye { ... }`
    Object {
        kind: String,
        name: Option<String>,
        body: Block,
    },
    /// `object gem { ... }`
    Define(String, Block),
    /// `use "gems.lconf"`
    Use(String),
}

/// How deep blocks and brackets can go, so that odd input can't overflow the stack.
const MAX_DEPTH: usize = 64;

pub fn parse(tokens: Vec<Token>) -> Result<Vec<Entry>> {
    let mut parser = Parser {
        tokens,
        at: 0,
        depth: 0,
        brackets: 0,
    };
    let mut entries = Vec::new();
    while parser.skip_separators().tok != Tok::End {
        entries.push(parser.entry()?);
    }
    Ok(entries)
}

struct Parser {
    tokens: Vec<Token>,
    at: usize,
    depth: usize,
    /// Inside brackets, line ends don't finish anything.
    brackets: usize,
}

impl Parser {
    fn peek(&self) -> &Token {
        &self.tokens[self.at]
    }

    fn next(&mut self) -> Token {
        let token = self.tokens[self.at].clone();
        self.at = (self.at + 1).min(self.tokens.len() - 1);
        token
    }

    /// Whether the entry goes on with this.
    fn sees(&self, p: &str) -> bool {
        let token = self.peek();
        matches!(token.tok, Tok::Punct(seen) if seen == p) && (self.brackets > 0 || !token.first)
    }

    fn eat(&mut self, p: &str) -> bool {
        let seen = self.sees(p);
        self.at += usize::from(seen);
        seen
    }

    fn ident(&mut self, what: &str) -> Result<String> {
        let token = self.next();
        match token.tok {
            Tok::Ident(name) => Ok(name),
            other => err(
                token.pos,
                format!("expected {what}, found {}", describe(&other)),
            ),
        }
    }

    fn skip_separators(&mut self) -> &Token {
        while self.peek().tok == Tok::Punct(";") {
            self.at += 1;
        }
        self.peek()
    }

    fn deeper<T>(&mut self, f: impl FnOnce(&mut Self) -> Result<T>) -> Result<T> {
        if self.depth >= MAX_DEPTH {
            return err(self.peek().pos, "this is nested too deep");
        }
        self.depth += 1;
        let result = f(self);
        self.depth -= 1;
        result
    }

    fn block(&mut self) -> Result<Block> {
        let open = self.next();
        if open.tok != Tok::Punct("{") {
            return err(
                open.pos,
                format!("expected a `{{`, found {}", describe(&open.tok)),
            );
        }
        let mut entries = Vec::new();
        loop {
            match self.skip_separators().tok {
                Tok::End => return err(open.pos, "this block is never closed with a `}`"),
                Tok::Punct("}") => break,
                _ => entries.push(self.deeper(Self::entry)?),
            }
        }
        self.at += 1;
        Ok(Rc::new(entries))
    }

    fn entry(&mut self) -> Result<Entry> {
        let pos = self.peek().pos;
        let word = self.ident("a setting or an object")?;
        let kind = if self.eat(":") {
            EntryKind::Setting(word, self.args()?)
        } else if self.eat("=") {
            EntryKind::Name(word, self.value()?)
        } else if word == "use" {
            let token = self.next();
            match token.tok {
                Tok::Str(path) => EntryKind::Use(path),
                _ => return err(token.pos, "expected a file, like `use \"gems.lconf\"`"),
            }
        } else if word == "object" {
            EntryKind::Define(self.ident("a name for the object")?, self.block()?)
        } else {
            let name = match &self.peek().tok {
                Tok::Ident(name) if !self.peek().first => Some(name.clone()),
                _ => None,
            };
            self.at += usize::from(name.is_some());
            let body = if self.sees("{") {
                self.block()?
            } else {
                Block::default()
            };
            EntryKind::Object {
                kind: word,
                name,
                body,
            }
        };
        let token = self.peek();
        if !token.first && !matches!(token.tok, Tok::Punct(";" | "}") | Tok::End) {
            return err(
                token.pos,
                format!(
                    "{} doesn't belong here. Values need a `,` between them, and the next entry its own line or a `;`",
                    describe(&token.tok)
                ),
            );
        }
        Ok(Entry { pos, kind })
    }

    /// Values with commas between them. The next line can go on after a comma.
    fn args(&mut self) -> Result<Vec<Arg>> {
        let mut args = Vec::new();
        loop {
            args.push(self.arg()?);
            if !self.eat(",") {
                return Ok(args);
            }
        }
    }

    fn arg(&mut self) -> Result<Arg> {
        let mut name = None;
        if let Tok::Ident(word) = &self.peek().tok
            && self.tokens[self.at + 1].tok == Tok::Punct("=")
        {
            name = Some(word.clone());
            self.at += 2;
        }
        Ok(Arg {
            name,
            value: self.value()?,
        })
    }

    /// What's between brackets, and the closing one.
    fn inside<T>(
        &mut self,
        open: Pos,
        close: &str,
        item: impl Fn(&mut Self) -> Result<T>,
    ) -> Result<Vec<T>> {
        self.brackets += 1;
        let mut items = Vec::new();
        while !self.sees(close) {
            items.push(item(self)?);
            if !self.eat(",") {
                break;
            }
        }
        let closed = self.eat(close);
        self.brackets -= 1;
        if !closed {
            let token = self.peek();
            return match token.tok {
                Tok::End => err(open, format!("this is never closed with a `{close}`")),
                ref tok => err(
                    token.pos,
                    format!("expected `,` or `{close}`, found {}", describe(tok)),
                ),
            };
        }
        Ok(items)
    }

    fn value(&mut self) -> Result<Expr> {
        let Token { tok, pos, .. } = self.next();
        let kind = match tok {
            Tok::Num(n) => ExprKind::Num(n),
            Tok::Punct("-") => match self.next().tok {
                Tok::Num(n) => ExprKind::Num(-n),
                _ => return err(pos, "expected a number after the `-`"),
            },
            Tok::Str(s) => ExprKind::Str(s),
            Tok::Color(c) => ExprKind::Color(c),
            Tok::Ident(name) => {
                let open = self.peek().pos;
                if self.eat("(") {
                    ExprKind::Call(name, self.deeper(|p| p.inside(open, ")", Self::arg))?)
                } else {
                    ExprKind::Name(name)
                }
            }
            Tok::Punct(open @ ("(" | "[")) => {
                let close = if open == "(" { ")" } else { "]" };
                ExprKind::List(self.deeper(|p| p.inside(pos, close, Self::value))?)
            }
            other => {
                return err(pos, format!("expected a value, found {}", describe(&other)));
            }
        };
        Ok(Expr { pos, kind })
    }
}

fn describe(tok: &Tok) -> String {
    match tok {
        Tok::Num(n) => format!("`{n}`"),
        Tok::Str(s) => format!("the text \"{s}\""),
        Tok::Color(_) => "a color".into(),
        Tok::Ident(name) => format!("`{name}`"),
        Tok::Punct(p) => format!("`{p}`"),
        Tok::End => "the end of the file".into(),
    }
}
