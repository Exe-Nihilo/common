//! A small JSON reader and writer, shared by the shell and Grimoire.

use std::fmt::Write;

#[derive(Clone, Debug, PartialEq, Default)]
pub enum Json {
    #[default]
    Null,
    Bool(bool),
    Num(f64),
    Str(String),
    Arr(Vec<Json>),
    Obj(Vec<(String, Json)>),
}

static NULL: Json = Json::Null;

/// `obj([("a", 1.into())])`
pub fn obj<const N: usize>(items: [(&str, Json); N]) -> Json {
    Json::Obj(items.into_iter().map(|(k, v)| (k.to_owned(), v)).collect())
}

impl From<&str> for Json {
    fn from(s: &str) -> Self {
        Self::Str(s.into())
    }
}
impl From<String> for Json {
    fn from(s: String) -> Self {
        Self::Str(s)
    }
}
impl From<f64> for Json {
    fn from(n: f64) -> Self {
        Self::Num(n)
    }
}
impl From<usize> for Json {
    fn from(n: usize) -> Self {
        Self::Num(n as f64)
    }
}
impl From<bool> for Json {
    fn from(b: bool) -> Self {
        Self::Bool(b)
    }
}

impl Json {
    /// Missing keys read as null, so lookups can be chained.
    pub fn get(&self, key: &str) -> &Json {
        match self {
            Self::Obj(v) => v.iter().find(|(k, _)| k == key).map_or(&NULL, |(_, v)| v),
            _ => &NULL,
        }
    }
    pub fn str(&self) -> Option<&str> {
        if let Self::Str(s) = self { Some(s) } else { None }
    }
    pub fn num(&self) -> Option<usize> {
        if let Self::Num(n) = self { Some(*n as usize) } else { None }
    }
    pub fn float(&self) -> Option<f64> {
        if let Self::Num(n) = self { Some(*n) } else { None }
    }
    pub fn bool(&self) -> Option<bool> {
        if let Self::Bool(b) = self { Some(*b) } else { None }
    }
    /// Takes a value out of nested objects.
    pub fn remove(&mut self, path: &[&str]) {
        let (Self::Obj(v), Some((first, rest))) = (self, path.split_first()) else { return };
        if rest.is_empty() {
            v.retain(|(k, _)| k != first);
        } else if let Some((_, x)) = v.iter_mut().find(|(k, _)| k == first) {
            x.remove(rest);
        }
    }
    /// Sets a value inside nested objects, creating them when needed.
    pub fn set(&mut self, path: &[&str], value: Json) {
        let Some((first, rest)) = path.split_first() else {
            *self = value;
            return;
        };
        if !matches!(self, Self::Obj(_)) {
            *self = Self::Obj(vec![]);
        }
        let Self::Obj(v) = self else { return };
        let i = v.iter().position(|(k, _)| k == first).unwrap_or_else(|| {
            v.push(((*first).to_owned(), Json::Null));
            v.len() - 1
        });
        v[i].1.set(rest, value);
    }
    /// Indented, for files that people edit by hand.
    pub fn pretty(&self) -> String {
        let mut s = String::new();
        self.put_pretty(0, &mut s);
        s.push('\n');
        s
    }
    fn put_pretty(&self, depth: usize, out: &mut String) {
        let pad = "  ".repeat(depth + 1);
        let end = "  ".repeat(depth);
        match self {
            Self::Obj(v) if !v.is_empty() => {
                out.push_str("{\n");
                for (i, (k, x)) in v.iter().enumerate() {
                    out.push_str(&pad);
                    put_str(k, out);
                    out.push_str(": ");
                    x.put_pretty(depth + 1, out);
                    out.push_str(if i + 1 < v.len() { ",\n" } else { "\n" });
                }
                out.push_str(&end);
                out.push('}');
            }
            Self::Arr(v) if v.iter().any(|x| matches!(x, Self::Obj(_))) || v.len() > 8 => {
                out.push_str("[\n");
                for (i, x) in v.iter().enumerate() {
                    out.push_str(&pad);
                    x.put_pretty(depth + 1, out);
                    out.push_str(if i + 1 < v.len() { ",\n" } else { "\n" });
                }
                out.push_str(&end);
                out.push(']');
            }
            _ => self.put(out),
        }
    }
    pub fn arr(&self) -> &[Json] {
        if let Self::Arr(v) = self { v } else { &[] }
    }
    pub fn is_null(&self) -> bool {
        *self == Self::Null
    }

    pub fn write(&self) -> String {
        let mut s = String::new();
        self.put(&mut s);
        s
    }
    fn put(&self, out: &mut String) {
        match self {
            Self::Null => out.push_str("null"),
            Self::Bool(b) => out.push_str(if *b { "true" } else { "false" }),
            Self::Num(n) => {
                let _ = write!(out, "{n}");
            }
            Self::Str(s) => put_str(s, out),
            Self::Arr(v) => {
                out.push('[');
                for (i, x) in v.iter().enumerate() {
                    if i > 0 {
                        out.push(',');
                    }
                    x.put(out);
                }
                out.push(']');
            }
            Self::Obj(v) => {
                out.push('{');
                for (i, (k, x)) in v.iter().enumerate() {
                    if i > 0 {
                        out.push(',');
                    }
                    put_str(k, out);
                    out.push(':');
                    x.put(out);
                }
                out.push('}');
            }
        }
    }

    pub fn parse(s: &str) -> Option<Json> {
        let mut p = Parser { s, b: s.as_bytes(), i: 0 };
        let v = p.value(0)?;
        p.space();
        (p.i == p.b.len()).then_some(v)
    }
}

fn put_str(s: &str, out: &mut String) {
    out.push('"');
    for c in s.chars() {
        match c {
            '"' => out.push_str("\\\""),
            '\\' => out.push_str("\\\\"),
            '\n' => out.push_str("\\n"),
            '\r' => out.push_str("\\r"),
            '\t' => out.push_str("\\t"),
            c if (c as u32) < 32 => {
                let _ = write!(out, "\\u{:04x}", c as u32);
            }
            c => out.push(c),
        }
    }
    out.push('"');
}

struct Parser<'a> {
    s: &'a str,
    b: &'a [u8],
    i: usize,
}

impl Parser<'_> {
    fn space(&mut self) {
        while self.b.get(self.i).is_some_and(|c| b" \t\r\n".contains(c)) {
            self.i += 1;
        }
    }
    fn eat(&mut self, c: u8) -> bool {
        self.space();
        let hit = self.b.get(self.i) == Some(&c);
        self.i += hit as usize;
        hit
    }
    fn word(&mut self, w: &str, v: Json) -> Option<Json> {
        self.s.get(self.i..)?.starts_with(w).then(|| {
            self.i += w.len();
            v
        })
    }
    fn value(&mut self, depth: usize) -> Option<Json> {
        self.space();
        if depth > 200 {
            return None;
        }
        match *self.b.get(self.i)? {
            b'n' => self.word("null", Json::Null),
            b't' => self.word("true", Json::Bool(true)),
            b'f' => self.word("false", Json::Bool(false)),
            b'"' => self.string().map(Json::Str),
            b'[' => {
                self.i += 1;
                let mut v = vec![];
                if self.eat(b']') {
                    return Some(Json::Arr(v));
                }
                loop {
                    v.push(self.value(depth + 1)?);
                    if self.eat(b']') {
                        return Some(Json::Arr(v));
                    }
                    if !self.eat(b',') {
                        return None;
                    }
                }
            }
            b'{' => {
                self.i += 1;
                let mut v = vec![];
                if self.eat(b'}') {
                    return Some(Json::Obj(v));
                }
                loop {
                    self.space();
                    let k = self.string()?;
                    if !self.eat(b':') {
                        return None;
                    }
                    v.push((k, self.value(depth + 1)?));
                    if self.eat(b'}') {
                        return Some(Json::Obj(v));
                    }
                    if !self.eat(b',') {
                        return None;
                    }
                }
            }
            _ => {
                let start = self.i;
                while self.b.get(self.i).is_some_and(|c| c.is_ascii_digit() || b"+-.eE".contains(c)) {
                    self.i += 1;
                }
                self.s[start..self.i].parse().ok().map(Json::Num)
            }
        }
    }
    fn hex4(&mut self) -> Option<u32> {
        let v = u32::from_str_radix(self.s.get(self.i..self.i + 4)?, 16).ok()?;
        self.i += 4;
        Some(v)
    }
    fn string(&mut self) -> Option<String> {
        if self.b.get(self.i) != Some(&b'"') {
            return None;
        }
        self.i += 1;
        let mut out = String::new();
        loop {
            let start = self.i;
            while !matches!(self.b.get(self.i)?, b'"' | b'\\') {
                self.i += 1;
            }
            out.push_str(&self.s[start..self.i]);
            self.i += 1;
            if self.b[self.i - 1] == b'"' {
                return Some(out);
            }
            let c = *self.b.get(self.i)?;
            self.i += 1;
            out.push(match c {
                b'n' => '\n',
                b't' => '\t',
                b'r' => '\r',
                b'b' => '\u{8}',
                b'f' => '\u{c}',
                b'"' | b'\\' | b'/' => c as char,
                b'u' => {
                    let mut u = self.hex4()?;
                    if (0xD800..0xDC00).contains(&u) && self.s.get(self.i..self.i + 2) == Some("\\u") {
                        self.i += 2;
                        let low = self.hex4()?;
                        u = 0x10000 + ((u - 0xD800) << 10) + (low.wrapping_sub(0xDC00) & 0x3FF);
                    }
                    char::from_u32(u).unwrap_or('\u{FFFD}')
                }
                _ => return None,
            });
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn round_trips_and_rejects_garbage() {
        let v = obj([("a\"\\\n\u{1}é🙂", Json::Arr(vec![Json::Null, true.into(), Json::Num(-1.5), 7.into()])), ("b", obj([]))]);
        assert_eq!(Json::parse(&v.write()), Some(v));
        assert_eq!(Json::parse(r#" "\ud83d\ude42\/" "#), Some("🙂/".into()));
        for bad in ["", "{", "[1,]", "{\"a\"}", "\"x", "1 2", "nul", "\"\\u12", "[é"] {
            assert_eq!(Json::parse(bad), None, "{bad}");
        }
        assert!(Json::parse(&"[".repeat(100_000)).is_none());
    }
}
