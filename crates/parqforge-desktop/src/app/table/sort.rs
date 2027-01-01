//! Compute a stable row permutation off the UI thread. Only the newest sort wins.
use super::{Cells, PreviewState, StringTable};
use arrow::{
    array::ArrayRef,
    compute::{SortColumn, SortOptions, concat, lexsort_to_indices},
};
use gpui_kit::{
    Context, Window,
    component::table::{ColumnSort, TableState},
};
use std::sync::Arc;

impl StringTable {
    pub(super) fn sort_preview(&mut self, window: &mut Window, cx: &mut Context<TableState<Self>>) {
        if self.cells.batch.is_none() {
            return;
        }
        self.sort_generation += 1;
        let generation = self.sort_generation;
        let keys = self.sort.clone();
        let cells = self.cells.clone();
        let task = cx
            .background_executor()
            .spawn(async move { sort_rows(&cells, &keys) });
        cx.spawn_in(window, async move |state, cx| {
            let order = task.await;
            let _ = state.update(cx, |table, cx| {
                let delegate = table.delegate_mut();
                if delegate.sort_generation != generation {
                    return;
                }
                delegate.order = order;
                delegate.filter_rows();
                table.rows_reordered(cx);
            });
        })
        .detach();
    }
}

fn sort_rows(cells: &Cells, keys: &[(usize, ColumnSort)]) -> Option<Vec<usize>> {
    let batch = cells.batch.as_ref()?;
    if keys.is_empty() {
        return None;
    }
    let mut columns = Vec::with_capacity(keys.len() + 1);
    for &(col, direction) in keys {
        let arrays = batch.batches.iter().map(|b| b.column(col - 1));

        let options = SortOptions {
            descending: direction == ColumnSort::Descending,
            nulls_first: false,
        };
        let joined = match batch.batches.as_slice() {
            [only] => Some(only.column(col - 1).clone()),
            _ => concat(&arrays.clone().map(AsRef::as_ref).collect::<Vec<_>>()).ok(),
        };
        // Unsupported nested types fall back to displayed values for this key only.
        let values = match joined {
            Some(array)
                if arrow::array::make_comparator(array.as_ref(), array.as_ref(), options)
                    .is_ok() =>
            {
                array
            }
            _ => {
                let nulls = arrays.flat_map(|a| (0..a.len()).map(|i| a.is_null(i)));
                Arc::new(arrow::array::StringArray::from_iter(
                    nulls
                        .enumerate()
                        .map(|(row, null)| (!null).then(|| cells.full(row, col))),
                )) as ArrayRef
            }
        };
        columns.push(SortColumn {
            values,
            options: Some(options),
        });
    }
    let len = cells.rows.len();
    // Stable ties always follow the original file order.
    columns.push(SortColumn {
        values: Arc::new(arrow::array::UInt64Array::from_iter_values(0..len as u64)),
        options: None,
    });
    Some(
        lexsort_to_indices(&columns, None)
            .map(|indices| indices.values().iter().map(|&i| i as usize).collect())
            .unwrap_or_else(|_| (0..len).collect()),
    )
}

#[cfg(test)]
mod tests {
    use super::*;
    use ColumnSort::{Ascending, Descending};
    use arrow::{array::Int64Array, record_batch::RecordBatch};
    use parqforge_core::Batch;

    fn cells(batches: Vec<RecordBatch>) -> Cells {
        Cells::from_batch(Batch {
            schema: batches[0].schema(),
            batches,
        })
        .unwrap()
    }

    #[test]
    fn arrow_sort_preserves_numeric_order_across_batches() {
        let batch = |values| {
            RecordBatch::try_from_iter([("id", Arc::new(Int64Array::from(values)) as ArrayRef)])
                .unwrap()
        };
        let data = cells(vec![
            batch(vec![Some(9), Some(10)]),
            batch(vec![None, Some(-1)]),
        ]);
        assert_eq!(sort_rows(&data, &[(1, Ascending)]).unwrap(), [3, 0, 1, 2]);
        assert_eq!(sort_rows(&data, &[(1, Descending)]).unwrap(), [1, 0, 3, 2]);
        assert!(sort_rows(&data, &[]).is_none());
    }

    #[test]
    fn multi_sort_orders_numbers_with_nulls_last_and_stable_ties() {
        let first = Arc::new(Int64Array::from(vec![
            Some(1),
            Some(1),
            Some(1),
            None,
            Some(0),
        ])) as ArrayRef;
        let second = Arc::new(Int64Array::from(vec![2, 10, 10, 8, 0])) as ArrayRef;
        let data = cells(vec![
            RecordBatch::try_from_iter([("a", first), ("b", second)]).unwrap(),
        ]);
        assert_eq!(
            sort_rows(&data, &[(1, Ascending), (2, Descending)]).unwrap(),
            [4, 1, 2, 0, 3]
        );
    }
}
