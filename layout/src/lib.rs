//! German (QWERTZ) character to HID keystroke mapping, per target OS.
//!
//! The host interprets HID usage codes through its own keyboard layout, so this crate answers:
//! "which key presses produce character X on a host set to the German layout?"
//!
//! Resolution order per character (see plan F8/F12):
//! 1. a German key, AltGr/Option combination or dead-key sequence,
//! 2. the OS Unicode input method of the target (Linux, Windows), if any,
//! 3. a transliteration (typographic quotes, dashes, special spaces, …),
//! 4. otherwise the character is skipped.

/// One HID report: (modifier bits, key usage code); (0, 0) releases everything.
pub type Report = (u8, u8);

pub const MOD_CTRL: u8 = 0x01;
pub const MOD_SHIFT: u8 = 0x02;
pub const MOD_ALT: u8 = 0x04;
pub const MOD_GUI: u8 = 0x08;
pub const MOD_ALTGR: u8 = 0x40; // right Alt

const ENTER: u8 = 0x28;
const ESC: u8 = 0x29;
const BACKSPACE: u8 = 0x2a;
const TAB: u8 = 0x2b;
const SPACE: u8 = 0x2c;
const RIGHT: u8 = 0x4f;
const LEFT: u8 = 0x50;
const DOWN: u8 = 0x51;
const UP: u8 = 0x52;
const KP_PLUS: u8 = 0x57;
const KP_0: u8 = 0x62;
const KP_1: u8 = 0x59;

// US key positions of the German keys that differ from US labels.
const K_SZ: u8 = 0x2d; // ß ? \
const K_ACUTE: u8 = 0x2e; // ´ ` (dead)
const K_UE: u8 = 0x2f; // ü
const K_PLUS: u8 = 0x30; // + * ~
const K_HASH: u8 = 0x32; // # '
const K_OE: u8 = 0x33; // ö
const K_AE: u8 = 0x34; // ä
const K_CIRC: u8 = 0x35; // ^ ° (dead ^)
const K_COMMA: u8 = 0x36;
const K_DOT: u8 = 0x37;
const K_MINUS: u8 = 0x38; // - _
const K_LT: u8 = 0x64; // < > |

/// Target operating system, stored per device as its index.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Os {
    Windows = 0,
    WindowsHex = 1,
    Linux = 2,
    MacOs = 3,
    Ios = 4,
    Android = 5,
}

impl Os {
    pub const ALL: [Os; 6] = [Os::Windows, Os::WindowsHex, Os::Linux, Os::MacOs, Os::Ios, Os::Android];

    pub fn from_index(i: u8) -> Os {
        Os::ALL.get(i as usize).copied().unwrap_or(Os::Windows)
    }

    pub fn label(self) -> &'static str {
        match self {
            Os::Windows => "Windows",
            Os::WindowsHex => "Windows (HexNumpad)",
            Os::Linux => "Linux",
            Os::MacOs => "macOS",
            Os::Ios => "iOS",
            Os::Android => "Android",
        }
    }

    fn apple(self) -> bool {
        matches!(self, Os::MacOs | Os::Ios)
    }
}

/// How a character gets typed (or not).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Class {
    Direct,
    Unicode,
    Translit,
    Skip,
}

/// Reports to type `c` on `os`, and how it was resolved. Skipped characters yield no reports.
pub fn resolve(c: char, os: Os) -> (Class, Vec<Report>) {
    if let Some(r) = direct(c, os) {
        return (Class::Direct, r);
    }
    if let Some(r) = unicode(c, os) {
        return (Class::Unicode, r);
    }
    if let Some(t) = translit(c) {
        let mut out = Vec::new();
        for tc in t.chars() {
            match direct(tc, os) {
                Some(r) => out.extend(r),
                None => return (Class::Skip, Vec::new()),
            }
        }
        return (Class::Translit, out);
    }
    (Class::Skip, Vec::new())
}

/// Only the classification, for the pre-send check in the browser.
pub fn classify(c: char, os: Os) -> Class {
    resolve(c, os).0
}

/// Keys of the special-key bar in the web UI.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Special {
    Enter,
    Tab,
    Esc,
    Backspace,
    Left,
    Right,
    Up,
    Down,
    SelectAll,
}

impl Special {
    pub fn from_name(name: &str) -> Option<Special> {
        Some(match name {
            "enter" => Special::Enter,
            "tab" => Special::Tab,
            "esc" => Special::Esc,
            "backspace" => Special::Backspace,
            "left" => Special::Left,
            "right" => Special::Right,
            "up" => Special::Up,
            "down" => Special::Down,
            "selectall" => Special::SelectAll,
            _ => return None,
        })
    }

    pub fn reports(self, os: Os) -> Vec<Report> {
        match self {
            Special::Enter => tap(0, ENTER),
            Special::Tab => tap(0, TAB),
            Special::Esc => tap(0, ESC),
            Special::Backspace => tap(0, BACKSPACE),
            Special::Left => tap(0, LEFT),
            Special::Right => tap(0, RIGHT),
            Special::Up => tap(0, UP),
            Special::Down => tap(0, DOWN),
            // "a" is the same key on QWERTZ and QWERTY.
            Special::SelectAll => tap(if os.apple() { MOD_GUI } else { MOD_CTRL }, 0x04),
        }
    }
}

fn tap(m: u8, k: u8) -> Vec<Report> {
    vec![(m, k), (0, 0)]
}

/// Dead key followed by a second key (space for the accent itself).
fn dead(dm: u8, dk: u8, m: u8, k: u8) -> Vec<Report> {
    vec![(dm, dk), (0, 0), (m, k), (0, 0)]
}

/// Key of a lowercase letter on QWERTZ (y and z swapped against US).
fn letter_key(c: char) -> Option<u8> {
    match c {
        'y' => Some(0x1d),
        'z' => Some(0x1c),
        'a'..='x' => Some(0x04 + (c as u8 - b'a')),
        _ => None,
    }
}

fn digit_key(c: char) -> Option<u8> {
    match c {
        '0' => Some(0x27),
        '1'..='9' => Some(0x1e + (c as u8 - b'1')),
        _ => None,
    }
}

/// Unmodified key + shift flag for characters that are identical on all OSes.
fn base(c: char) -> Option<(u8, u8)> {
    if let Some(k) = letter_key(c) {
        return Some((0, k));
    }
    if c.is_ascii_uppercase() {
        return letter_key(c.to_ascii_lowercase()).map(|k| (MOD_SHIFT, k));
    }
    if let Some(k) = digit_key(c) {
        return Some((0, k));
    }
    let s = MOD_SHIFT;
    Some(match c {
        ' ' => (0, SPACE),
        '\n' => (0, ENTER),
        '\t' => (0, TAB),
        '!' => (s, 0x1e),
        '"' => (s, 0x1f),
        '§' => (s, 0x20),
        '$' => (s, 0x21),
        '%' => (s, 0x22),
        '&' => (s, 0x23),
        '/' => (s, 0x24),
        '(' => (s, 0x25),
        ')' => (s, 0x26),
        '=' => (s, 0x27),
        'ß' => (0, K_SZ),
        '?' => (s, K_SZ),
        'ü' => (0, K_UE),
        'Ü' => (s, K_UE),
        '+' => (0, K_PLUS),
        '*' => (s, K_PLUS),
        'ö' => (0, K_OE),
        'Ö' => (s, K_OE),
        'ä' => (0, K_AE),
        'Ä' => (s, K_AE),
        '#' => (0, K_HASH),
        '\'' => (s, K_HASH),
        ',' => (0, K_COMMA),
        ';' => (s, K_COMMA),
        '.' => (0, K_DOT),
        ':' => (s, K_DOT),
        '-' => (0, K_MINUS),
        '_' => (s, K_MINUS),
        '<' => (0, K_LT),
        '>' => (s, K_LT),
        '°' => (s, K_CIRC),
        _ => return None,
    })
}

/// AltGr (PC) or Option (Apple) combinations; `dead` marks dead keys needing a space.
fn third_level(c: char, os: Os) -> Option<(u8, u8, bool)> {
    if os.apple() {
        let o = MOD_ALT;
        return Some(match c {
            '@' => (o, 0x0f, false),             // Option+L
            '€' => (o, 0x08, false),             // Option+E
            '[' => (o, 0x22, false),             // Option+5
            ']' => (o, 0x23, false),             // Option+6
            '|' => (o, 0x24, false),             // Option+7
            '\\' => (o | MOD_SHIFT, 0x24, false), // Shift+Option+7
            '{' => (o, 0x25, false),             // Option+8
            '}' => (o, 0x26, false),             // Option+9
            '~' => (o, 0x11, true),              // Option+N (dead)
            'µ' => (o, 0x10, false),             // Option+M
            _ => return None,
        });
    }
    let g = MOD_ALTGR;
    Some(match c {
        '@' => (g, 0x14, false), // AltGr+Q
        '€' => (g, 0x08, false), // AltGr+E
        '²' => (g, 0x1f, false),
        '³' => (g, 0x20, false),
        '{' => (g, 0x24, false),
        '[' => (g, 0x25, false),
        ']' => (g, 0x26, false),
        '}' => (g, 0x27, false),
        '\\' => (g, K_SZ, false),
        '~' => (g, K_PLUS, os == Os::Linux), // dead tilde in the Linux "de" layout
        '|' => (g, K_LT, false),
        'µ' => (g, 0x10, false), // AltGr+M
        _ => return None,
    })
}

/// Accented letters via dead keys: (dead key mods, dead key, base letter).
fn accent(c: char, os: Os) -> Option<(u8, u8, char)> {
    const CIRC: &str = "âêîôûÂÊÎÔÛ";
    const ACUTE: &str = "áéíóúýÁÉÍÓÚÝ";
    const GRAVE: &str = "àèìòùÀÈÌÒÙ";
    const TILDE: &str = "ñãõÑÃÕ";
    const BASES: [(&str, &str); 4] = [(CIRC, "aeiouAEIOU"), (ACUTE, "aeiouyAEIOUY"), (GRAVE, "aeiouAEIOU"), (TILDE, "naoNAO")];
    for (i, (set, bases)) in BASES.iter().enumerate() {
        if let Some(pos) = set.chars().position(|x| x == c) {
            let b = bases.chars().nth(pos)?;
            return match i {
                0 => Some((0, K_CIRC, b)),
                1 => Some((0, K_ACUTE, b)),
                2 => Some((MOD_SHIFT, K_ACUTE, b)),
                // A dead tilde exists on Apple (Option+N) and Linux (AltGr++), not on Windows/Android.
                _ if os.apple() => Some((MOD_ALT, 0x11, b)),
                _ if os == Os::Linux => Some((MOD_ALTGR, K_PLUS, b)),
                _ => None,
            };
        }
    }
    None
}

fn direct(c: char, os: Os) -> Option<Vec<Report>> {
    match c {
        '\r' => return Some(Vec::new()), // CRLF: the LF does the line break
        '^' => return Some(dead(0, K_CIRC, 0, SPACE)),
        '´' => return Some(dead(0, K_ACUTE, 0, SPACE)),
        '`' => return Some(dead(MOD_SHIFT, K_ACUTE, 0, SPACE)),
        _ => {}
    }
    if let Some((m, k)) = base(c) {
        return Some(tap(m, k));
    }
    if let Some((m, k, is_dead)) = third_level(c, os) {
        return Some(if is_dead { dead(m, k, 0, SPACE) } else { tap(m, k) });
    }
    if let Some((dm, dk, b)) = accent(c, os) {
        let (m, k) = base(b)?;
        return Some(dead(dm, dk, m, k));
    }
    None
}

/// Hex digit key; `numpad` selects keypad digits (Windows HexNumpad).
fn hex_key(d: char, numpad: bool) -> Option<u8> {
    match d {
        '0' if numpad => Some(KP_0),
        '1'..='9' if numpad => Some(KP_1 + (d as u8 - b'1')),
        '0'..='9' => digit_key(d),
        'a'..='f' => letter_key(d),
        _ => None,
    }
}

fn unicode(c: char, os: Os) -> Option<Vec<Report>> {
    let code = c as u32;
    match os {
        Os::Linux => {
            // GTK/IBus: Ctrl+Shift+U, hex code, Space
            let mut r = tap(MOD_CTRL | MOD_SHIFT, 0x18);
            for d in format!("{code:x}").chars() {
                r.extend(tap(0, hex_key(d, false)?));
            }
            r.extend(tap(0, SPACE));
            Some(r)
        }
        Os::Windows => {
            // Alt held + keypad "0" + decimal code page 1252 value
            let v = cp1252(c)?;
            let mut r = vec![(MOD_ALT, 0)];
            for d in format!("0{v}").chars() {
                let k = if d == '0' { KP_0 } else { KP_1 + (d as u8 - b'1') };
                r.extend([(MOD_ALT, k), (MOD_ALT, 0)]);
            }
            r.push((0, 0));
            Some(r)
        }
        Os::WindowsHex if code <= 0xffff => {
            // Registry EnableHexNumpad=1: Alt held + keypad "+" + hex code
            let mut r = vec![(MOD_ALT, 0), (MOD_ALT, KP_PLUS), (MOD_ALT, 0)];
            for d in format!("{code:x}").chars() {
                r.extend([(MOD_ALT, hex_key(d, true)?), (MOD_ALT, 0)]);
            }
            r.push((0, 0));
            Some(r)
        }
        _ => None,
    }
}

/// Windows-1252 code of a non-ASCII character, if it has one.
fn cp1252(c: char) -> Option<u32> {
    let code = c as u32;
    if (0xa0..=0xff).contains(&code) {
        return Some(code);
    }
    const HIGH: [(char, u32); 27] = [
        ('€', 0x80), ('‚', 0x82), ('ƒ', 0x83), ('„', 0x84), ('…', 0x85), ('†', 0x86), ('‡', 0x87),
        ('ˆ', 0x88), ('‰', 0x89), ('Š', 0x8a), ('‹', 0x8b), ('Œ', 0x8c), ('Ž', 0x8e), ('‘', 0x91),
        ('’', 0x92), ('“', 0x93), ('”', 0x94), ('•', 0x95), ('–', 0x96), ('—', 0x97), ('˜', 0x98),
        ('™', 0x99), ('š', 0x9a), ('›', 0x9b), ('œ', 0x9c), ('ž', 0x9e), ('Ÿ', 0x9f),
    ];
    HIGH.iter().find(|(h, _)| *h == c).map(|(_, v)| *v)
}

fn translit(c: char) -> Option<&'static str> {
    Some(match c {
        '„' | '“' | '”' | '«' | '»' | '″' => "\"",
        '‚' | '‘' | '’' | '‹' | '›' | '′' => "'",
        '–' | '—' | '‒' | '―' | '−' => "-",
        '…' => "...",
        '\u{a0}' | '\u{2009}' | '\u{202f}' | '\u{2007}' => " ",
        '•' | '·' => "-",
        '\u{ad}' | '\u{200b}' | '\u{200c}' | '\u{200d}' | '\u{feff}' => "",
        _ => return None,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn keys(c: char, os: Os) -> Vec<Report> {
        resolve(c, os).1
    }

    #[test]
    fn y_and_z_are_swapped() {
        assert_eq!(keys('z', Os::Windows), vec![(0, 0x1c), (0, 0)]);
        assert_eq!(keys('Y', Os::Windows), vec![(MOD_SHIFT, 0x1d), (0, 0)]);
    }

    #[test]
    fn umlauts_and_shift_row() {
        assert_eq!(keys('ä', Os::Windows), vec![(0, K_AE), (0, 0)]);
        assert_eq!(keys('Ü', Os::MacOs), vec![(MOD_SHIFT, K_UE), (0, 0)]);
        assert_eq!(keys('ß', Os::Linux), vec![(0, K_SZ), (0, 0)]);
        assert_eq!(keys('"', Os::Windows), vec![(MOD_SHIFT, 0x1f), (0, 0)]);
        assert_eq!(keys('/', Os::Windows), vec![(MOD_SHIFT, 0x24), (0, 0)]);
    }

    #[test]
    fn third_level_differs_between_pc_and_apple() {
        assert_eq!(keys('@', Os::Windows), vec![(MOD_ALTGR, 0x14), (0, 0)]);
        assert_eq!(keys('@', Os::MacOs), vec![(MOD_ALT, 0x0f), (0, 0)]);
        assert_eq!(keys('{', Os::Linux), vec![(MOD_ALTGR, 0x24), (0, 0)]);
        assert_eq!(keys('{', Os::Ios), vec![(MOD_ALT, 0x25), (0, 0)]);
    }

    #[test]
    fn tilde_is_dead_on_linux_and_apple_only() {
        assert_eq!(keys('~', Os::Windows), vec![(MOD_ALTGR, K_PLUS), (0, 0)]);
        assert_eq!(keys('~', Os::Linux), vec![(MOD_ALTGR, K_PLUS), (0, 0), (0, SPACE), (0, 0)]);
        assert_eq!(keys('~', Os::MacOs), vec![(MOD_ALT, 0x11), (0, 0), (0, SPACE), (0, 0)]);
    }

    #[test]
    fn dead_keys_for_accents_and_literals() {
        assert_eq!(keys('é', Os::Windows), vec![(0, K_ACUTE), (0, 0), (0, 0x08), (0, 0)]);
        assert_eq!(keys('È', Os::Windows), vec![(MOD_SHIFT, K_ACUTE), (0, 0), (MOD_SHIFT, 0x08), (0, 0)]);
        assert_eq!(keys('^', Os::Windows), vec![(0, K_CIRC), (0, 0), (0, SPACE), (0, 0)]);
        assert_eq!(resolve('ñ', Os::MacOs).0, Class::Direct);
    }

    #[test]
    fn unicode_modes() {
        // Linux: Ctrl+Shift+U 2 0 1 e Space for „ (U+201E)
        let r = keys('„', Os::Linux);
        assert_eq!(resolve('„', Os::Linux).0, Class::Unicode);
        assert_eq!(r[0], (MOD_CTRL | MOD_SHIFT, 0x18));
        assert_eq!(r[r.len() - 2], (0, SPACE));
        // Windows: Alt + keypad 0132 for „
        assert_eq!(
            keys('„', Os::Windows),
            vec![(MOD_ALT, 0), (MOD_ALT, KP_0), (MOD_ALT, 0), (MOD_ALT, KP_1), (MOD_ALT, 0),
                 (MOD_ALT, KP_1 + 2), (MOD_ALT, 0), (MOD_ALT, KP_1 + 1), (MOD_ALT, 0), (0, 0)]
        );
        // ñ has no dead tilde on Windows but a CP1252 code
        assert_eq!(resolve('ñ', Os::Windows).0, Class::Unicode);
        // Windows HexNumpad: Alt + keypad "+" + 2 0 1 e (e on the letter key)
        let r = keys('„', Os::WindowsHex);
        assert_eq!(&r[..3], &[(MOD_ALT, 0), (MOD_ALT, KP_PLUS), (MOD_ALT, 0)]);
        assert!(r.contains(&(MOD_ALT, 0x08)));
    }

    #[test]
    fn transliteration_and_skips() {
        assert_eq!(resolve('„', Os::MacOs), (Class::Translit, vec![(MOD_SHIFT, 0x1f), (0, 0)]));
        assert_eq!(resolve('…', Os::Android).1.len(), 6);
        assert_eq!(resolve('\u{ad}', Os::MacOs), (Class::Translit, vec![]));
        assert_eq!(classify('😀', Os::MacOs), Class::Skip);
        assert_eq!(classify('😀', Os::WindowsHex), Class::Skip); // beyond the BMP
        assert_eq!(classify('😀', Os::Windows), Class::Skip); // not in CP1252
        assert_eq!(classify('😀', Os::Linux), Class::Unicode);
        assert_eq!(classify('ç', Os::Ios), Class::Skip);
    }

    #[test]
    fn control_characters() {
        assert_eq!(keys('\n', Os::Windows), vec![(0, ENTER), (0, 0)]);
        assert_eq!(keys('\r', Os::Windows), vec![]);
        assert_eq!(classify('\r', Os::Windows), Class::Direct);
    }

    #[test]
    fn special_keys() {
        assert_eq!(Special::SelectAll.reports(Os::MacOs), vec![(MOD_GUI, 0x04), (0, 0)]);
        assert_eq!(Special::SelectAll.reports(Os::Linux), vec![(MOD_CTRL, 0x04), (0, 0)]);
        assert_eq!(Special::from_name("left").map(|s| s.reports(Os::Windows)), Some(vec![(0, LEFT), (0, 0)]));
    }

    #[test]
    fn whole_ascii_printable_range_is_direct_on_every_os() {
        for os in Os::ALL {
            for c in (0x20u8..0x7f).map(char::from) {
                assert_eq!(classify(c, os), Class::Direct, "{c:?} on {os:?}");
            }
        }
    }
}
