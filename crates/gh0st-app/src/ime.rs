use gh0st_core::config::{key, Config};
use gh0st_core::i18n::tr;
use gh0st_core::keys::{code, Key, Nav, State};
use gh0st_ui::widgets;
use gh0st_ui::{Canvas, Rect, Theme};
use std::ops::Range;
use std::sync::OnceLock;

const PER_PAGE: usize = 5;
const DICTIONARY: &str = "/usr/share/gh0st/ime/pinyin.tsv";
const INITIALS: &str = "pinyin-initials.tsv";
const PAIR_COUNT: usize = 26 * 26;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum PinyinScheme {
    #[default]
    Full,
    Flypy,
}

impl PinyinScheme {
    pub const ALL: [Self; 2] = [Self::Full, Self::Flypy];

    pub fn from_code(code: &str) -> Option<Self> {
        Self::ALL.into_iter().find(|scheme| scheme.code() == code)
    }

    pub fn of(config: &Config) -> Self {
        config
            .get_str(key::PINYIN_SCHEME)
            .and_then(Self::from_code)
            .unwrap_or_default()
    }

    pub fn code(self) -> &'static str {
        match self {
            Self::Full => "full",
            Self::Flypy => "flypy",
        }
    }

    pub fn name(self) -> &'static str {
        tr(match self {
            Self::Full => "Full Pinyin",
            Self::Flypy => "Flypy (Double Pinyin)",
        })
    }

    fn indicator(self) -> &'static str {
        match self {
            Self::Full => "Pinyin",
            Self::Flypy => "Flypy",
        }
    }
}

#[derive(Default)]
pub(crate) struct Ime {
    enabled: bool,
    scheme: PinyinScheme,
    spelling: String,
    page: usize,
}

pub(crate) enum Input {
    Pass,
    Handled,
    Toggled(&'static str),
    Unavailable,
    Commit(String),
}

struct Dictionary {
    text: String,
    offsets: [usize; 27],
    flypy: OnceLock<Box<[Option<Range<usize>>; PAIR_COUNT]>>,
}

impl Dictionary {
    fn new(text: String) -> Self {
        let mut offsets = [text.len(); 27];
        let mut pos = 0;
        for line in text.split_inclusive('\n') {
            if let Some(c @ b'a'..=b'z') = line.as_bytes().first() {
                let start = &mut offsets[usize::from(c - b'a')];
                *start = (*start).min(pos);
            }
            pos += line.len();
        }
        for i in (0..26).rev() {
            offsets[i] = offsets[i].min(offsets[i + 1]);
        }
        Self { text, offsets, flypy: OnceLock::new() }
    }

    fn lookup(&self, spelling: &str) -> &str {
        let Some(c @ b'a'..=b'z') = spelling.bytes().next() else {
            return "";
        };
        let first = usize::from(c - b'a');
        self.text[self.offsets[first]..self.offsets[first + 1]]
            .lines()
            .filter_map(|line| line.split_once('\t'))
            .find_map(|(code, candidates)| (code == spelling).then_some(candidates))
            .unwrap_or("")
    }

    fn flypy_spelling(&self, keys: &str) -> Option<String> {
        let flypy = self.flypy.get_or_init(|| flypy_syllables(&self.text));
        let mut spelling = String::with_capacity(keys.len());
        for part in keys.split('\'') {
            let pairs = part.as_bytes().chunks_exact(2);
            if !pairs.remainder().is_empty() {
                return None;
            }
            for pair in pairs {
                let syllable = flypy[pair_index(pair[0], pair[1])?].as_ref()?;
                spelling.push_str(&self.text[syllable.clone()]);
            }
        }
        Some(spelling)
    }
}

fn flypy_syllables(text: &str) -> Box<[Option<Range<usize>>; PAIR_COUNT]> {
    let mut table = Box::new(std::array::from_fn(|_| None));
    let mut start = 0;
    for line in text.split_inclusive('\n') {
        if let Some((spelling, words)) = line.trim_end_matches('\n').split_once('\t')
            && let Some(pair) = flypy_pair(spelling)
            && words.split('\t').any(|word| word.len() <= 4 && word.chars().count() == 1)
        {
            // A single-character candidate identifies a syllable, even
            // where the same spelling can also look like a phrase.
            let syllable = start..start + spelling.len();
            table[pair] = Some(syllable.clone());
            if matches!(spelling, "ju" | "qu" | "xu" | "yu")
                && let Some(alias) = pair_index(spelling.as_bytes()[0], b'v')
            {
                table[alias] = Some(syllable);
            }
        }
        start += line.len();
    }
    table
}

fn pair_index(first: u8, second: u8) -> Option<usize> {
    (first.is_ascii_lowercase() && second.is_ascii_lowercase())
        .then(|| usize::from(first - b'a') * 26 + usize::from(second - b'a'))
}

/// Flypy keyboard layout and zero-initial rules (https://flypy.cc/).
fn flypy_pair(spelling: &str) -> Option<usize> {
    let first = *spelling.as_bytes().first()?;
    if matches!(first, b'a' | b'e' | b'o') {
        return match spelling.as_bytes() {
            [a] => pair_index(*a, *a),
            [a, b] => pair_index(*a, *b),
            _ => pair_index(first, flypy_final(spelling)?),
        };
    }
    // Keep the standard luo and neng codes for lo and ng, their rare
    // interjection homographs in the dictionary.
    if matches!(spelling, "lo" | "ng") {
        return None;
    }
    let (initial, final_) = if let Some(rest) = spelling.strip_prefix("zh") {
        (b'v', rest)
    } else if let Some(rest) = spelling.strip_prefix("ch") {
        (b'i', rest)
    } else if let Some(rest) = spelling.strip_prefix("sh") {
        (b'u', rest)
    } else {
        (first, spelling.get(1..)?)
    };
    pair_index(initial, flypy_final(final_)?)
}

fn flypy_final(final_: &str) -> Option<u8> {
    Some(match final_ {
        "ao" => b'c',
        "ai" => b'd',
        "en" => b'f',
        "eng" => b'g',
        "ang" => b'h',
        "an" => b'j',
        "ing" | "uai" => b'k',
        "iang" | "uang" => b'l',
        "ian" => b'm',
        "iao" => b'n',
        "uo" => b'o',
        "ie" => b'p',
        "iu" => b'q',
        "uan" => b'r',
        "ong" | "iong" => b's',
        "ue" | "ve" => b't',
        "ui" => b'v',
        "ei" => b'w',
        "ia" | "ua" => b'x',
        "un" => b'y',
        "ou" => b'z',
        "in" => b'b',
        _ => match final_.as_bytes() {
            [key] => *key,
            _ => return None,
        },
    })
}

fn dictionary() -> Option<&'static Dictionary> {
    static DICTIONARY_DATA: OnceLock<Option<Dictionary>> = OnceLock::new();
    DICTIONARY_DATA.get_or_init(|| read_dictionary(dictionary_path())).as_ref()
}

fn initials() -> Option<&'static Dictionary> {
    static DATA: OnceLock<Option<Dictionary>> = OnceLock::new();
    DATA.get_or_init(|| read_dictionary(dictionary_path().with_file_name(INITIALS))).as_ref()
}

fn dictionary_path() -> std::path::PathBuf {
    std::env::var_os("GH0ST_PINYIN_DICT").map_or_else(|| DICTIONARY.into(), Into::into)
}

fn read_dictionary(path: std::path::PathBuf) -> Option<Dictionary> {
    std::fs::read_to_string(path)
        .ok()
        .filter(|text| !text.is_empty())
        .map(Dictionary::new)
}

impl Ime {
    pub fn enabled(&self) -> bool {
        self.enabled
    }

    pub fn set_scheme(&mut self, scheme: PinyinScheme) {
        if self.scheme != scheme {
            self.clear();
            self.scheme = scheme;
        }
    }

    pub fn indicator(&self) -> &'static str {
        if self.enabled {
            self.scheme.indicator()
        } else {
            "ABC"
        }
    }

    pub fn composing(&self) -> bool {
        !self.spelling.is_empty()
    }

    pub fn clear(&mut self) {
        self.spelling.clear();
        self.page = 0;
    }

    fn choices(&self) -> impl Iterator<Item = &'static str> + Clone {
        let (full, abbreviated) = match self.scheme {
            PinyinScheme::Full => {
                let spelling = self.spelling.replace('\'', "");
                let full = dictionary().map_or("", |d| d.lookup(&spelling));
                let abbreviated = if (2..=4).contains(&spelling.len()) {
                    initials().map_or("", |d| d.lookup(&spelling))
                } else {
                    ""
                };
                (full, abbreviated)
            }
            PinyinScheme::Flypy => (
                dictionary().map_or("", |d| d.flypy_spelling(&self.spelling).map_or("", |s| d.lookup(&s))),
                "",
            ),
        };
        full.split_terminator('\t').chain(
            abbreviated
                .split_terminator('\t')
                .filter(move |word| !full.split_terminator('\t').any(|exact| exact == *word)),
        )
    }

    pub fn key(&mut self, key: &Key) -> Input {
        if key.state == State::Release {
            return Input::Pass;
        }
        if key.code == code::SPACE && key.ctrl && !key.alt && !key.fn_ {
            if key.state == State::Repeat {
                return Input::Handled;
            }
            self.clear();
            if dictionary().is_none() {
                return Input::Unavailable;
            }
            self.enabled = !self.enabled;
            return Input::Toggled(if self.enabled {
                self.scheme.indicator()
            } else {
                "Direct input"
            });
        }
        if !self.enabled || key.ctrl || key.alt {
            self.clear();
            return Input::Pass;
        }
        if !key.fn_
            && let Some(c) = key.ch.filter(|c| c.is_ascii_lowercase() || *c == '\'')
        {
            if c != '\'' || !self.spelling.is_empty() {
                if self.spelling.len() < 32 {
                    self.spelling.push(c);
                }
                self.page = 0;
                return Input::Handled;
            }
        }
        if self.spelling.is_empty() {
            return Input::Pass;
        }
        match (key.code, key.nav(false), key.ch) {
            (code::ESC, _, _) => self.clear(),
            (code::BACKSPACE, _, _) => {
                self.spelling.pop();
                self.page = 0;
            }
            (code::PAGEUP, _, _) | (_, Some(Nav::Left), _) => {
                self.page = self.page.saturating_sub(1)
            }
            (code::PAGEDOWN, _, _) | (_, Some(Nav::Right), _) => {
                if self.choices().nth((self.page + 1) * PER_PAGE).is_some() {
                    self.page += 1;
                }
            }
            (code::ENTER | code::SPACE, _, _) => return self.commit(0, true),
            (_, None, Some(n @ '1'..='5')) if !key.fn_ => {
                return self.commit(usize::from(n as u8 - b'1'), false);
            }
            _ => return Input::Pass,
        }
        Input::Handled
    }

    fn commit(&mut self, index: usize, use_spelling: bool) -> Input {
        let choice = self.choices().nth(self.page * PER_PAGE + index);
        if let Some(choice) = choice {
            self.clear();
            Input::Commit(choice.into())
        } else if use_spelling {
            self.page = 0;
            Input::Commit(std::mem::take(&mut self.spelling))
        } else {
            Input::Handled
        }
    }

    pub fn draw(&self, c: &mut Canvas, t: &Theme, area: Rect) {
        if self.spelling.is_empty() {
            return;
        }
        let width = area.w - 16;
        let panel = Rect::new(area.x + 8, area.bottom() - 39, width, 34);
        c.round_rect(panel, 5, t.c.surface);
        c.stroke_round_rect(panel, 5, t.c.accent);
        widgets::text_in(
            c,
            t.f.small,
            Rect::new(panel.x + 6, panel.y + 1, panel.w - 12, 14),
            &self.spelling,
            t.c.accent,
        );
        let cell = (panel.w - 12) / PER_PAGE as i32;
        let items = self.choices().skip(self.page * PER_PAGE).take(PER_PAGE);
        if items.clone().next().is_none() {
            widgets::text_in(
                c,
                t.f.small,
                Rect::new(panel.x + 6, panel.y + 15, panel.w - 12, 16),
                tr("No candidates"),
                t.c.muted,
            );
        }
        for (i, word) in items.enumerate() {
            let r = Rect::new(panel.x + 6 + i as i32 * cell, panel.y + 15, cell - 2, 16);
            widgets::text_in(c, t.f.small, r, &format!("{} {word}", i + 1), t.c.fg);
        }
    }
}
