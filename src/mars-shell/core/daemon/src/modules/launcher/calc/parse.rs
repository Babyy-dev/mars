use std::sync::LazyLock;

use num_bigint::BigInt;
use regex::Regex;

#[derive(Clone, Debug, PartialEq)]
pub(super) enum Lit {
    Int(BigInt),
    Float(f64),
    Bool(bool),
}

#[derive(Clone, Debug, PartialEq)]
pub(super) enum Node {
    Lit(Lit),
    Name(String),
    Bin(Op, Box<Node>, Box<Node>),
    Neg(Box<Node>),
    Pos(Box<Node>),
    Call(String, Vec<Node>),
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub(super) enum Op {
    Add,
    Sub,
    Mul,
    Div,
    FloorDiv,
    Mod,
    Pow,
}

#[derive(Clone, Debug, PartialEq)]
enum Tok {
    Num(Lit),
    Name(String),
    Op(&'static str),
}

const MAX_PARENS: usize = 200;
const MAX_NESTING: usize = 900;

static XID_START: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r"^[_\p{XID_Start}]$").expect("the name start pattern is a valid regex")
});
static XID_CONTINUE: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r"^\p{XID_Continue}$").expect("the name continue pattern is a valid regex")
});

fn name_start(c: char) -> bool {
    if c.is_ascii() {
        c.is_ascii_alphabetic() || c == '_'
    } else {
        XID_START.is_match(c.encode_utf8(&mut [0; 4]))
    }
}

fn name_continue(c: char) -> bool {
    if c.is_ascii() {
        c.is_ascii_alphanumeric() || c == '_'
    } else {
        XID_CONTINUE.is_match(c.encode_utf8(&mut [0; 4]))
    }
}

const KEYWORDS: [&str; 35] = [
    "False", "None", "True", "and", "as", "assert", "async", "await", "break", "class", "continue",
    "def", "del", "elif", "else", "except", "finally", "for", "from", "global", "if", "import",
    "in", "is", "lambda", "nonlocal", "not", "or", "pass", "raise", "return", "try", "while",
    "with", "yield",
];

pub(super) fn parse(text: &str) -> Option<Node> {
    let toks = tokenize(text)?;
    let mut p = Parser { toks, at: 0 };
    let node = p.expr(0)?;
    (p.at == p.toks.len()).then_some(node)
}

fn tokenize(text: &str) -> Option<Vec<Tok>> {
    let chars: Vec<char> = text.chars().collect();
    let mut tokens = Vec::new();
    let mut at = 0;
    let mut depth = 0usize;
    while at < chars.len() {
        let rest = &chars[at..];
        if matches!(rest[0], ' ' | '\t' | '\x0c') {
            at += 1;
            continue;
        }
        let (token, length) = if starts_number(rest) {
            number_token(rest)?
        } else if name_start(rest[0]) {
            name_token(rest)?
        } else {
            operator_token(rest)?
        };
        if let Tok::Op(op) = token {
            depth = nesting_after(depth, op)?;
        }
        tokens.push(token);
        at += length;
    }
    Some(tokens)
}

fn starts_number(c: &[char]) -> bool {
    c[0].is_ascii_digit() || (c[0] == '.' && c.get(1).is_some_and(char::is_ascii_digit))
}

fn number_token(c: &[char]) -> Option<(Tok, usize)> {
    let (literal, length) = number(c)?;
    if c.get(length)
        .is_some_and(|&next| name_continue(next) || next == '.')
    {
        return None;
    }
    Some((Tok::Num(literal), length))
}

fn name_token(c: &[char]) -> Option<(Tok, usize)> {
    let length = c.iter().take_while(|&&ch| name_continue(ch)).count();
    let name: String = c[..length].iter().collect();
    let token = match name.as_str() {
        "True" => Tok::Num(Lit::Bool(true)),
        "False" => Tok::Num(Lit::Bool(false)),
        keyword if KEYWORDS.contains(&keyword) => return None,
        _ => Tok::Name(name),
    };
    Some((token, length))
}

fn operator_token(c: &[char]) -> Option<(Tok, usize)> {
    let pair: String = c[..c.len().min(2)].iter().collect();
    let op: &'static str = match (pair.as_str(), c[0]) {
        ("**", _) => "**",
        ("//", _) => "//",
        (_, '+') => "+",
        (_, '-') => "-",
        (_, '*') => "*",
        (_, '/') => "/",
        (_, '%') => "%",
        (_, '(') => "(",
        (_, ')') => ")",
        (_, ',') => ",",
        _ => return None,
    };
    if c.get(op.len()) == Some(&'=') {
        return None;
    }
    Some((Tok::Op(op), op.len()))
}

fn nesting_after(depth: usize, op: &str) -> Option<usize> {
    match op {
        "(" => Some(depth + 1).filter(|&deeper| deeper <= MAX_PARENS),
        ")" => depth.checked_sub(1),
        _ => Some(depth),
    }
}

fn number(c: &[char]) -> Option<(Lit, usize)> {
    if c.len() > 1 && c[0] == '0' && matches!(c[1], 'x' | 'X' | 'o' | 'O' | 'b' | 'B') {
        let radix = match c[1] {
            'x' | 'X' => 16,
            'o' | 'O' => 8,
            _ => 2,
        };
        let (digits, len) = digit_run(&c[2..], radix, true)?;
        return Some((
            Lit::Int(BigInt::parse_bytes(digits.as_bytes(), radix)?),
            len + 2,
        ));
    }
    let (int_part, mut len) = if c[0] == '.' {
        (String::new(), 0)
    } else {
        digit_run(c, 10, false)?
    };
    let mut float = false;
    let mut text = int_part.clone();
    if c.get(len) == Some(&'.') {
        float = true;
        text.push('.');
        len += 1;
        if c.get(len).is_some_and(char::is_ascii_digit) {
            let (frac, flen) = digit_run(&c[len..], 10, false)?;
            text += &frac;
            len += flen;
        } else if int_part.is_empty() {
            return None;
        }
    }
    if matches!(c.get(len), Some('e' | 'E')) {
        let mut k = len + 1;
        let mut exp = String::from("e");
        if let Some(&sign @ ('+' | '-')) = c.get(k) {
            exp.push(sign);
            k += 1;
        }
        if c.get(k).is_some_and(char::is_ascii_digit) {
            let (digits, dlen) = digit_run(&c[k..], 10, false)?;
            exp += &digits;
            text += &exp;
            len = k + dlen;
            float = true;
        } else {
            return None;
        }
    }
    if matches!(c.get(len), Some('j' | 'J')) {
        return None;
    }
    if float {
        return Some((Lit::Float(text.parse().ok()?), len));
    }
    if int_part.len() > 1 && int_part.starts_with('0') && int_part.bytes().any(|b| b != b'0') {
        return None;
    }
    Some((Lit::Int(BigInt::parse_bytes(int_part.as_bytes(), 10)?), len))
}

fn digit_run(c: &[char], radix: u32, lead_underscore: bool) -> Option<(String, usize)> {
    let mut out = String::new();
    let mut i = 0;
    let mut last_digit = lead_underscore;
    while i < c.len() {
        if c[i] == '_' {
            if !last_digit || !c.get(i + 1).is_some_and(|d| d.is_digit(radix)) {
                return None;
            }
            last_digit = false;
        } else if c[i].is_digit(radix) {
            out.push(c[i]);
            last_digit = true;
        } else if c[i].is_ascii_digit() || (radix == 16 && c[i].is_ascii_hexdigit()) {
            return None;
        } else {
            break;
        }
        i += 1;
    }
    (!out.is_empty()).then_some((out, i))
}

struct Parser {
    toks: Vec<Tok>,
    at: usize,
}

impl Parser {
    fn peek(&self) -> Option<&Tok> {
        self.toks.get(self.at)
    }

    fn eat(&mut self, op: &'static str) -> bool {
        let found = self.peek() == Some(&Tok::Op(op));
        if found {
            self.at += 1;
        }
        found
    }

    fn expr(&mut self, depth: usize) -> Option<Node> {
        let mut left = self.term(depth)?;
        loop {
            let op = if self.eat("+") {
                Op::Add
            } else if self.eat("-") {
                Op::Sub
            } else {
                return Some(left);
            };
            left = Node::Bin(op, Box::new(left), Box::new(self.term(depth)?));
        }
    }

    fn term(&mut self, depth: usize) -> Option<Node> {
        let mut left = self.factor(depth)?;
        loop {
            let op = if self.eat("*") {
                Op::Mul
            } else if self.eat("//") {
                Op::FloorDiv
            } else if self.eat("/") {
                Op::Div
            } else if self.eat("%") {
                Op::Mod
            } else {
                return Some(left);
            };
            left = Node::Bin(op, Box::new(left), Box::new(self.factor(depth)?));
        }
    }

    fn factor(&mut self, depth: usize) -> Option<Node> {
        if depth > MAX_NESTING {
            return None;
        }
        if self.eat("-") {
            return Some(Node::Neg(Box::new(self.factor(depth + 1)?)));
        }
        if self.eat("+") {
            return Some(Node::Pos(Box::new(self.factor(depth + 1)?)));
        }
        self.power(depth)
    }

    fn power(&mut self, depth: usize) -> Option<Node> {
        let base = self.primary(depth)?;
        if self.eat("**") {
            return Some(Node::Bin(
                Op::Pow,
                Box::new(base),
                Box::new(self.factor(depth + 1)?),
            ));
        }
        Some(base)
    }

    fn primary(&mut self, depth: usize) -> Option<Node> {
        let node = match self.peek()?.clone() {
            Tok::Num(l) => {
                self.at += 1;
                Node::Lit(l)
            }
            Tok::Name(n) => {
                self.at += 1;
                if self.eat("(") {
                    let mut args = Vec::new();
                    while !self.eat(")") {
                        args.push(self.expr(depth + 1)?);
                        if !self.eat(",") {
                            if !self.eat(")") {
                                return None;
                            }
                            break;
                        }
                    }
                    Node::Call(n, args)
                } else {
                    Node::Name(n)
                }
            }
            Tok::Op("(") => {
                self.at += 1;
                let inner = self.expr(depth + 1)?;
                if !self.eat(")") {
                    return None;
                }
                inner
            }
            Tok::Op(_) => return None,
        };
        if matches!(self.peek(), Some(Tok::Op("("))) {
            return None;
        }
        Some(node)
    }
}
