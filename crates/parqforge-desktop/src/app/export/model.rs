//! Snapshot a window's data grid, even when Fields or Metadata is on top.
use super::super::{
    ParqForgeApp, Tab,
    document::{Catalog, Pages, Target},
    preview::Cells,
    table::GridSelection,
    tr,
};
use gpui_kit::App;
use parqforge_core as core;
use std::{
    ops::Range,
    path::{Path, PathBuf},
    sync::Arc,
};

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(super) enum Scope {
    File,
    Partition,
    Dataset,
    Page,
    Rows,
    Range,
}

impl Scope {
    pub fn label(self, filtered: bool) -> String {
        tr(match self {
            Self::File => "export.file",
            Self::Partition => "export.partition",
            Self::Dataset => "export.dataset",
            Self::Page if filtered => "export.matches",
            Self::Page => "export.page",
            Self::Rows => "export.rows",
            Self::Range => "export.range",
        })
    }
}

#[derive(Clone)]
pub(super) struct Field {
    pub index: usize,
    pub name: String,
    pub kind: String,
}

impl Field {
    pub fn list(info: &core::SchemaInfo) -> Vec<Self> {
        info.columns
            .iter()
            .enumerate()
            .map(|(index, c)| Self {
                index,
                name: c.name.clone(),
                kind: c.display_type.clone(),
            })
            .collect()
    }
}

pub(super) struct Snapshot {
    pub root: PathBuf,
    pub current: Scope,
    pub pages: Arc<Pages>,
    pub cells: Arc<Cells>,
    pub filtered: bool,
    pub sorted: bool,
    pub range: Option<Range<usize>>,
    catalog: Arc<Catalog>,
    target: Option<Target>,
    visible: Vec<usize>,
    selected: Vec<usize>,
}

impl Snapshot {
    pub fn capture(app: &ParqForgeApp, cx: &App) -> Option<Self> {
        let target = app.nav.current;
        let current = match target {
            Some(Target::All) => Scope::Dataset,
            Some(Target::Partition(_)) => Scope::Partition,
            _ => Scope::File,
        };
        let grid = app.data_table.read(cx);
        let table = grid.delegate();
        let visible: Vec<_> = (0..table.visible_count())
            .filter_map(|i| table.original_index(i))
            .collect();
        let (selected, range) = match GridSelection::read(grid, cx) {
            GridSelection::Rows(_) if app.tab == Tab::Data => (
                grid.selected_rows(cx)
                    .into_iter()
                    .filter_map(|i| table.original_index(i))
                    .collect(),
                None,
            ),
            GridSelection::Range { rows, cols } if app.tab == Tab::Data => {
                (visible[rows].to_vec(), Some(cols.start - 1..cols.end - 1))
            }
            _ => (Vec::new(), None),
        };
        Some(Self {
            root: app.source()?.path.clone(),
            current,
            target,
            catalog: app.nav.catalog.clone(),
            pages: app.pages.clone()?,
            cells: table.cells.clone(),
            visible,
            selected,
            range,
            filtered: table.filtered(),
            sorted: table.sorted(),
        })
    }

    pub fn scopes(&self) -> (Vec<Scope>, Scope) {
        let mut scopes = vec![self.current];
        if self.target.is_some() && self.current != Scope::Dataset {
            scopes.push(Scope::Dataset);
        }
        scopes.push(Scope::Page);
        let default = if !self.selected.is_empty() {
            let choice = if self.range.is_some() {
                Scope::Range
            } else {
                Scope::Rows
            };
            scopes.push(choice);
            choice
        } else if self.filtered {
            Scope::Page
        } else {
            self.current
        };
        (scopes, default)
    }

    pub fn page_rows(&self, scope: Scope) -> Option<&[usize]> {
        match scope {
            Scope::Page => Some(&self.visible),
            Scope::Range | Scope::Rows => Some(&self.selected),
            _ => None,
        }
    }

    pub fn total(&self, scope: Scope) -> Option<usize> {
        if scope == self.current {
            Some(self.pages.info.num_rows)
        } else {
            self.page_rows(scope).map(<[_]>::len)
        }
    }

    pub fn dataset(&self) -> core::DataSource {
        self.catalog.source(&self.root, Target::All)
    }

    pub fn path(&self) -> &Path {
        match &self.pages.source {
            core::DataSource::File(path) => path,
            _ => &self.root,
        }
    }

    pub fn source_path(&self, scope: Scope) -> PathBuf {
        if scope != Scope::Dataset
            && let Some(target) = self.target
            && let Some(rel) = self.catalog.relative_path(target)
        {
            return self.root.join(rel);
        }
        self.root.clone()
    }

    pub fn default_name(&self, scope: Scope) -> String {
        let path = self.source_path(scope);
        let stem = if scope != Scope::Dataset && self.current == Scope::File {
            path.file_stem()
        } else {
            path.file_name()
        };
        stem.and_then(|s| s.to_str()).unwrap_or("export").to_owned()
    }
}
