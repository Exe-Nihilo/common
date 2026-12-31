//! A small pop-up in the corner of a program, or of the screen, that tells
//! something and may have a button. All of Sanctum's programs use the same one.
//!
//! `show` puts it there, and `follow` has to be called now and then: it keeps
//! the pop-up in its corner and says what was clicked.

use crate::{gfx::*, win::*};
use std::cell::RefCell;
use theme::{Notice, Theme};

const CLASS: &str = "SanctumNotice";

struct Open {
    hwnd: H,
    /// The window it belongs to. 0: the screen.
    owner: H,
    canvas: Canvas,
    notice: Notice,
    look: Theme,
    at: Rect,
    /// The button and the cross.
    hits: [Rect; 2],
    hot: Option<usize>,
    clicked: Option<usize>,
}

impl Drop for Open {
    fn drop(&mut self) {
        // SAFETY: our own window, on the thread that made it.
        unsafe { DestroyWindow(self.hwnd) };
    }
}

thread_local! {
    static OPEN: RefCell<Option<Open>> = const { RefCell::new(None) };
}

/// Shows it, in place of the one before. `owner` 0 is for the corner of the
/// main screen.
pub fn show(owner: H, notice: Notice, t: &Theme) {
    let mut o = match OPEN.take() {
        Some(o) if o.owner == owner => o,
        _ => {
            register(CLASS, proc);
            // No button in the taskbar, never takes the keyboard.
            let hwnd = create(CLASS, "", 0x0800_0080, Rect::default());
            if owner != 0 {
                belongs_to(hwnd, owner);
            }
            Open { hwnd, owner, canvas: Canvas::new(1, 1), notice: Notice::default(), look: t.clone(), at: Rect::default(), hits: [Rect::default(); 2], hot: None, clicked: None }
        }
    };
    (o.notice, o.look, o.at) = (notice, t.clone(), Rect::default());
    o.place();
    OPEN.set(Some(o));
}

pub fn hide() {
    drop(OPEN.take());
}

/// Whether its button was clicked. The cross only closes it.
pub fn follow(t: &Theme) -> bool {
    let Some(mut o) = OPEN.take() else { return false };
    match o.clicked.take() {
        Some(1) => return false,
        Some(_) => {
            OPEN.set(Some(o));
            return true;
        }
        None => {}
    }
    if o.look != *t {
        (o.look, o.at) = (t.clone(), Rect::default());
    }
    o.place();
    OPEN.set(Some(o));
    false
}

/// Breaks a text into lines of at most this width.
fn wrap(text: &str, most: i32, wide: impl Fn(&str) -> i32) -> Vec<String> {
    let mut v: Vec<String> = vec![];
    for word in text.split_whitespace() {
        match v.last_mut() {
            Some(l) if wide(&format!("{l} {word}")) <= most => {
                l.push(' ');
                l.push_str(word);
            }
            _ => v.push(word.to_owned()),
        }
    }
    v
}

impl Open {
    /// Draws it where it belongs, if that isn't where it is.
    fn place(&mut self) {
        let owner = if self.owner == 0 { free_screen() } else { Some(window_rect(self.owner)) };
        let Some(area) = owner.filter(|r| r.w() > 0) else { return };
        let Some(m) = monitor_at(Point { x: area.r - 1, y: area.b - 1 }).or_else(|| monitors().into_iter().next()) else { return };
        let away = (Notice::AWAY * m.scale) as i32;
        let corner = Point { x: area.r - away, y: area.b - away };
        if (self.at.r, self.at.b) == (corner.x, corner.y) {
            return;
        }
        let (w, h) = self.draw(m.scale);
        self.at = Rect::new(corner.x - w, corner.y - h, w, h);
        glass(self.hwnd, theme::Blur::None, (self.look.radius * m.scale) as i32, self.at);
        // SAFETY: our own window. 0x54 = show, don't activate, keep the order.
        unsafe { SetWindowPos(self.hwnd, if self.owner == 0 { TOPMOST } else { 0 }, self.at.l, self.at.t, w, h, if self.owner == 0 { 0x50 } else { 0x54 }) };
        self.canvas.show(self.hwnd);
    }

    fn draw(&mut self, s: f32) -> (i32, i32) {
        // It lies on other text, so nothing shines through.
        let mut t = self.look.clone();
        (t.blur, t.opacity) = (theme::Blur::None, 1.0);
        let n = &self.notice;
        let px = |n: f32| (n * s).round() as i32;
        let font = t.font_size * s;
        let (w, pad, row) = (px(Notice::WIDTH), px(Notice::PAD), (font * 1.5) as i32);
        let wide = |s: &str| self.canvas.measure(&t.font, font, s);
        let cross = px(22.0);
        let title = wrap(&n.title, w - pad * 2 - cross, wide);
        let text = wrap(&n.text, w - pad * 2, wide);
        let (button, high) = (wide(&n.button) + px(24.0), (font * 2.0) as i32);
        let rows = (title.len() + text.len()) as i32;
        let h = pad * 2 + rows * row + if text.is_empty() { 0 } else { px(4.0) } + if n.button.is_empty() { 0 } else { px(10.0) + high };
        if (self.canvas.w, self.canvas.h) != (w, h) {
            self.canvas = Canvas::new(w, h);
        }
        let c = &mut self.canvas;
        c.clear();
        panel(c, &t, s, if n.bad { t.ansi[3] } else { t.accent });
        let mut y = pad;
        for l in &title {
            c.text(Rect::new(pad, y, w - pad * 2, row), Align::Left, &t.font, font, if n.bad { t.ansi[3] } else { t.fg }, l);
            y += row;
        }
        y += if text.is_empty() { 0 } else { px(4.0) };
        for l in &text {
            c.text(Rect::new(pad, y, w - pad * 2, row), Align::Left, &t.font, font, t.muted(), l);
            y += row;
        }
        let small = (t.radius * 0.5).min(8.0) * s;
        let x = Rect::new(w - pad - cross + px(4.0), pad + (row - cross) / 2, cross, cross);
        if self.hot == Some(1) {
            let (color, a) = t.hover();
            c.fill(x, small, color, a);
        }
        c.text(x, Align::Center, GLYPHS, 9.0 * s, if self.hot == Some(1) { t.fg } else { t.muted() }, "\u{E8BB}");
        self.hits = [Rect::default(), x];
        if !n.button.is_empty() {
            let b = Rect::new(w - pad - button, h - pad - high, button, high);
            c.fill(b, small, if self.hot == Some(0) { t.accent.mix(t.fg, 0.2) } else { t.accent }, 1.0);
            c.text(b, Align::Center, &t.font, font, t.bg, &n.button);
            self.hits[0] = b;
        }
        (w, h)
    }
}

extern "system" fn proc(w: H, m: u32, wp: usize, lp: isize) -> isize {
    let (x, y) = (lp as i16 as i32, (lp >> 16) as i16 as i32);
    // Windows also asks while one is being placed. Then there is nothing to do.
    let with = |f: &dyn Fn(&mut Open)| {
        OPEN.with(|o| {
            if let Ok(mut o) = o.try_borrow_mut()
                && let Some(o) = o.as_mut().filter(|o| o.hwnd == w)
            {
                f(o);
            }
        })
    };
    match m {
        // Clicks without taking the keyboard from anyone.
        0x0021 => return 3,
        0x0014 => return 1,
        0x0200 | 0x02A3 => {
            track_leave(w);
            with(&|o| {
                let hot = o.hits.iter().position(|r| m == 0x0200 && r.has(x, y));
                if hot != o.hot {
                    o.hot = hot;
                    let scale = o.at.w() as f32 / Notice::WIDTH;
                    o.draw(scale);
                    o.canvas.show(w);
                }
            });
        }
        0x0202 => with(&|o| o.clicked = o.hits.iter().position(|r| r.has(x, y)).or(o.clicked)),
        0x000F => {
            // SAFETY: marks our window as painted.
            unsafe { ValidateRect(w, std::ptr::null()) };
            with(&|o| o.canvas.show(w));
        }
        // SAFETY: the default for everything else.
        _ => return unsafe { DefWindowProcW(w, m, wp, lp) },
    }
    0
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn long_texts_are_broken_between_words() {
        let wide = |s: &str| s.len() as i32;
        assert_eq!(wrap("one two  three", 7, wide), ["one two", "three"]);
        assert_eq!(wrap("incredible a", 4, wide), ["incredible", "a"]);
        assert!(wrap(" ", 4, wide).is_empty());
    }

    #[test]
    fn a_click_is_told_once() {
        start();
        let t = Theme::default();
        let n = Notice { title: "A title".into(), text: "And a text that is long enough to need more than one line of it".into(), button: "Do it".into(), ..Notice::default() };
        show(0, n.clone(), &t);
        let (w, hits, at) = OPEN.with_borrow(|o| o.as_ref().map(|o| (o.hwnd, o.hits, o.at))).unwrap();
        assert_eq!(at, window_rect(w));
        assert!(!follow(&t));
        let click = |r: Rect| proc(w, 0x0202, 0, (((r.t + r.b) / 2) << 16 | ((r.l + r.r) / 2)) as isize);
        click(hits[0]);
        assert!(follow(&t) && !follow(&t));
        // Another text in the same window, and then the cross.
        show(0, Notice { button: String::new(), ..n }, &t);
        let (same, hits, less) = OPEN.with_borrow(|o| o.as_ref().map(|o| (o.hwnd, o.hits, o.at))).unwrap();
        assert!(same == w && less.b == at.b && less.h() < at.h());
        click(hits[1]);
        assert!(!follow(&t) && OPEN.with_borrow(|o| o.is_none()));
    }
}
