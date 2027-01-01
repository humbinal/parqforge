//! Terminal formatting. Stop Arrow's nested formatter as soon as the cell is full.
use std::fmt::{self, Write};

use unicode_segmentation::UnicodeSegmentation;
use unicode_width::UnicodeWidthStr;

struct Cell {
    text: String,
    width: usize,
    ascii: bool,
    clipped: bool,
}

impl Write for Cell {
    fn write_str(&mut self, s: &str) -> fmt::Result {
        // Do not scan an entire large value for control characters.
        let limit = self.width.saturating_mul(16).saturating_add(64);
        let prefix = &s[..s.floor_char_boundary(s.len().min(limit))];
        let mut start = 0;
        for (i, c) in prefix.char_indices().filter(|(_, c)| c.is_control()) {
            self.push(&s[start..i])?;
            self.push(&c.escape_default().to_string())?;
            start = i + c.len_utf8();
        }
        self.push(&s[start..])
    }
}

impl Cell {
    fn push(&mut self, s: &str) -> fmt::Result {
        // Inspect only a prefix, even if Arrow hands us a multi-megabyte string.
        if self.ascii {
            let remaining = self.width - self.text.len();
            self.ascii = s.as_bytes()[..s.len().min(remaining.saturating_add(1))].is_ascii();
        }
        // Combining marks can span writes and have zero width. Bound lookahead
        // independently of the input, then measure whole graphemes once.
        let cap = if self.ascii {
            self.width
        } else {
            self.width.saturating_mul(16).saturating_add(64)
        };
        let remaining = cap - self.text.len();
        if s.len() <= remaining {
            self.text.push_str(s);
            return Ok(());
        }
        self.text.push_str(&s[..s.floor_char_boundary(remaining)]);
        self.clipped = true;
        Err(fmt::Error)
    }
}

pub(crate) fn cell(value: impl fmt::Display, width: usize) -> Result<String, fmt::Error> {
    let mut buf = Cell {
        text: String::new(),
        width,
        ascii: true,
        clipped: false,
    };
    if let Err(err) = write!(buf, "{value}")
        && !buf.clipped
    {
        return Err(err);
    }
    if buf.ascii {
        if buf.clipped {
            buf.text.truncate(width - 1);
            buf.text.push('…');
        }
    } else if buf.clipped || buf.text.width() > width {
        let mut left = width - 1;
        let mut end = 0;
        for (i, g) in buf.text.grapheme_indices(true) {
            let Some(next) = left.checked_sub(g.width()) else {
                break;
            };
            // A grapheme straddling the lookahead boundary may be incomplete.
            if buf.clipped && i + g.len() == buf.text.len() {
                break;
            }
            end = i + g.len();
            left = next;
        }
        buf.text.truncate(end);
        buf.text.push('…');
    }
    Ok(buf.text)
}

pub(crate) fn format_bytes(size: u64) -> String {
    const UNITS: [&str; 4] = ["B", "KiB", "MiB", "GiB"];
    let mut value = size as f64;
    let mut unit = 0;
    while value >= 1024.0 && unit < UNITS.len() - 1 {
        value /= 1024.0;
        unit += 1;
    }
    if unit == 0 {
        format!("{} {}", size, UNITS[unit])
    } else {
        format!("{value:.1} {}", UNITS[unit])
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn respects_terminal_width_and_graphemes() {
        assert_eq!(cell("abc", 3).unwrap(), "abc");
        assert_eq!(cell("abcd", 3).unwrap(), "ab…");
        assert_eq!(cell("abc", 1).unwrap(), "…");
        assert_eq!(cell("上海", 4).unwrap(), "上海");
        assert_eq!(cell("上海", 3).unwrap(), "上…");
        assert_eq!(cell("a👩‍💻bc", 4).unwrap(), "a👩‍💻…");
        assert_eq!(cell("ae\u{301}bc", 3).unwrap(), "ae\u{301}…");
        assert_eq!(cell("a…", 2).unwrap(), "a…");
    }

    #[test]
    fn stops_formatting_before_the_tail() {
        struct LongList;
        impl fmt::Display for LongList {
            fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
                f.write_str("[123, ")?;
                f.write_str("456, ")?;
                panic!("visited the tail")
            }
        }
        assert_eq!(cell(LongList, 7).unwrap(), "[123, …");
    }
}
