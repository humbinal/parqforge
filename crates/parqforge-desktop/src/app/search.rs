//! Search the immutable preview in file order. Sorting only changes the row mapping.
use super::{ParqForgeApp, Tab, preview::Cells, table::PreviewState};
use gpui_kit::{Context, Task, Window};
use regex::RegexBuilder;
use std::{
    cell::RefCell,
    collections::HashMap,
    ops::Range,
    sync::{
        Arc,
        atomic::{AtomicU64, Ordering},
    },
    time::Duration,
};

#[derive(Default)]
pub(super) struct Search {
    pub options: Options,
    pub pending: Option<Task<()>>,
    generation: Arc<AtomicU64>,
    step: Option<bool>,
}

// Keep only the first hit per row, even for very common search terms.
// Highlight ranges are computed on demand and keyed by original row, not sort order.
type Highlights = HashMap<(usize, usize), Arc<[Range<usize>]>>;

pub(super) struct Matches {
    pub first: Vec<Option<usize>>,
    matcher: Matcher,
    cache: RefCell<Highlights>,
}

#[derive(Clone, Copy, Default)]
pub(super) struct Options {
    pub case_sensitive: bool,
    pub whole_word: bool,
    pub exact: bool,
}

enum Matcher {
    // The context menu can supply a very long literal. Don't compile it into a regex.
    Exact(String),
    Pattern(regex::Regex),
}

impl Matcher {
    fn is_match(&self, value: &str) -> bool {
        match self {
            Self::Exact(s) => s == value,
            Self::Pattern(re) => re.is_match(value),
        }
    }
    fn highlights(&self, value: &str) -> Arc<[Range<usize>]> {
        match self {
            Self::Exact(s) if s == value && !value.is_empty() => {
                Arc::from_iter(std::iter::once(0..value.len()))
            }
            Self::Exact(_) => Arc::default(),
            Self::Pattern(re) => re.find_iter(value).take(128).map(|m| m.range()).collect(),
        }
    }
}

impl Matches {
    pub fn scan(
        cells: &Cells,
        skip: usize,
        query: &str,
        options: Options,
        cancelled: impl Fn() -> bool,
    ) -> Option<Self> {
        let matcher = if options.exact && options.case_sensitive {
            Matcher::Exact(query.to_owned())
        } else {
            let literal = regex::escape(query);
            let pattern = if options.exact {
                format!(r"\A{literal}\z")
            } else if options.whole_word {
                format!(r"\b{{start-half}}{literal}\b{{end-half}}")
            } else {
                literal
            };
            Matcher::Pattern(
                RegexBuilder::new(&pattern)
                    .case_insensitive(!options.case_sensitive)
                    .build()
                    .ok()?,
            )
        };
        let mut result = Vec::with_capacity(cells.rows.len());
        for (i, row) in cells.rows.iter().enumerate() {
            if cancelled() {
                return None;
            }
            result.push((skip..row.len()).find(|&col| matcher.is_match(&cells.full(i, col))));
        }
        Some(Self {
            first: result,
            matcher,
            cache: RefCell::default(),
        })
    }
    pub fn highlights<'a>(
        &self,
        row: usize,
        col: usize,
        value: impl FnOnce() -> std::borrow::Cow<'a, str>,
    ) -> Option<Arc<[Range<usize>]>> {
        if col < self.first.get(row).copied().flatten()? {
            return None;
        }
        let mut cache = self.cache.borrow_mut();
        if cache.len() >= 4096 {
            cache.clear();
        }
        let hits = cache
            .entry((row, col))
            .or_insert_with(|| self.matcher.highlights(&value()));
        (!hits.is_empty()).then(|| hits.clone())
    }
}

impl ParqForgeApp {
    pub(super) fn find_same(&mut self, value: String, window: &mut Window, cx: &mut Context<Self>) {
        self.open_find(window, cx);
        self.lookup.options.exact = true;
        self.lookup.options.case_sensitive = true;
        self.lookup.options.whole_word = false;
        self.search
            .update(cx, |input, cx| input.set_value(value, window, cx));
        self.recompute_matches(cx);
    }

    pub(super) fn recompute_matches(&mut self, cx: &mut Context<Self>) {
        let version = self.lookup.generation.clone();
        let id = version.fetch_add(1, Ordering::Relaxed) + 1;
        self.lookup.pending = None;
        self.lookup.step = None;
        let query = self.search.read(cx).value().to_string();
        let options = self.lookup.options;
        if !self.find_open || (query.is_empty() && !options.exact) {
            self.data_table
                .update(cx, |table, cx| table.apply_matches(None, cx));
            cx.notify();
            return;
        }
        let rows = self.data_table.read(cx).delegate().cells.clone();
        let executor = cx.background_executor().clone();
        self.lookup.pending = Some(cx.spawn(async move |this, cx| {
            executor.timer(Duration::from_millis(125)).await;
            let hits = executor
                .spawn(async move {
                    Matches::scan(&rows, 1, &query, options, || {
                        version.load(Ordering::Relaxed) != id
                    })
                })
                .await;
            let _ = this.update(cx, |this, cx| {
                if this.lookup.generation.load(Ordering::Relaxed) != id {
                    return;
                }
                this.lookup.pending = None;
                this.data_table
                    .update(cx, |table, cx| table.apply_matches(hits, cx));
                if let Some(forward) = this.lookup.step.take() {
                    this.find_step(forward, cx);
                }
                cx.notify();
            });
        }));
        cx.notify();
    }

    pub(super) fn find_step(&mut self, forward: bool, cx: &mut Context<Self>) {
        if !self.find_open || self.tab != Tab::Data || self.load.pending() {
            return;
        }
        if self.lookup.pending.is_some() {
            self.lookup.step = Some(forward);
            return;
        }
        self.data_table.update(cx, |table, cx| {
            let count = table.delegate().visible_count();
            if count == 0 {
                return;
            }
            let row = match table.selected_cell() {
                Some((row, _)) if forward => (row + 1) % count,
                Some((row, _)) => (row + count - 1) % count,
                None if forward => 0,
                None => count - 1,
            };
            if let Some(col) = table.delegate().match_column(row) {
                table.set_selected_cell(row, col, cx);
                table.scroll_to_row(row, cx);
                table.scroll_to_col(col, cx);
            }
        });
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn literal_matching_keeps_utf8_offsets_and_skips_row_number() {
        let rows = Cells::plain(vec![vec!["a.b".into(), "猫 A.b a.B axb".into()]]);
        let hits = Matches::scan(&rows, 1, "a.b", Options::default(), || false).unwrap();
        assert_eq!(hits.first, [Some(1)]);
        assert_eq!(
            &*hits.highlights(0, 1, || rows.full(0, 1)).unwrap(),
            &[4..7, 8..11]
        );
        assert!(hits.highlights(0, 0, || rows.full(0, 0)).is_none());
    }

    #[test]
    fn word_boundaries_and_case_are_independent() {
        let rows = [
            "10086", "ID-100", "100.25", "A100", "100_1", "猫猫", "猫", "Cat",
        ]
        .map(|s| vec![s.into()]);
        let rows = Cells::plain(rows.into());
        let word = Options {
            whole_word: true,
            ..Default::default()
        };
        let scan = |query: &str, opt| Matches::scan(&rows, 0, query, opt, || false).unwrap().first;
        assert_eq!(
            scan("100", word),
            [None, Some(0), Some(0), None, None, None, None, None]
        );
        assert_eq!(&scan("猫", word)[5..7], &[None, Some(0)]);
        assert_eq!(scan("cat", word)[7], Some(0));
        assert_eq!(
            scan(
                "cat",
                Options {
                    case_sensitive: true,
                    ..word
                }
            )[7],
            None
        );
    }

    #[test]
    fn exact_mode_preserves_whitespace_and_cancellation_discards_results() {
        let rows = ["", " x ", "x", "X"].map(|s| vec![s.into()]);
        let rows = Cells::plain(rows.into());
        let opt = Options {
            exact: true,
            case_sensitive: true,
            whole_word: false,
        };
        for (i, value) in rows.rows.iter().enumerate() {
            let hits = Matches::scan(&rows, 0, &value[0], opt, || false).unwrap();
            assert_eq!(hits.first[i], Some(0));
            assert_eq!(hits.first.iter().flatten().count(), 1);
        }
        assert!(Matches::scan(&rows, 0, "x", opt, || true).is_none());
    }
}
