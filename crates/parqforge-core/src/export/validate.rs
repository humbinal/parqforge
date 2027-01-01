//! Reject conversions that would silently change values in structured output.
//! Build checks once per array. Plain columns and their lists need no row loop.
use std::collections::HashSet;

use anyhow::{Context, Result, bail, ensure};
use arrow::{
    array::{Array, AsArray, ListLikeArray},
    datatypes::{DataType, Float16Type, Float32Type, Float64Type},
    record_batch::RecordBatch,
    util::display::{ArrayFormatter, FormatOptions},
};

pub(crate) fn batch(batch: &RecordBatch, json: bool, start: usize) -> Result<()> {
    for (field, array) in batch.schema().fields().iter().zip(batch.columns()) {
        let Some(mut check) = validator(array.as_ref(), json)
            .with_context(|| format!("column {:?}", field.name()))?
        else {
            continue;
        };
        for row in 0..array.len() {
            if array.is_valid(row) {
                check(row).with_context(|| {
                    format!("output row {}, column {:?}", start + row + 1, field.name())
                })?;
            }
        }
    }
    Ok(())
}

type Check<'a> = Box<dyn FnMut(usize) -> Result<()> + 'a>;

fn list(array: &dyn ListLikeArray) -> Result<Option<Check<'_>>> {
    let values = array.values();
    let Some(mut check) = validator(values.as_ref(), true)? else {
        return Ok(None);
    };
    Ok(Some(Box::new(move |row| {
        for index in array.element_range(row) {
            if values.is_valid(index) {
                check(index)?;
            }
        }
        Ok(())
    })))
}

fn finite<'a>(is_finite: impl Fn(usize) -> bool + 'a) -> Check<'a> {
    Box::new(move |row| {
        ensure!(
            is_finite(row),
            "non-finite float (NaN or infinity) cannot be encoded as a JSON number"
        );
        Ok(())
    })
}

fn validator<'a>(array: &'a dyn Array, json: bool) -> Result<Option<Check<'a>>> {
    use DataType::*;
    let check: Check<'_> = match array.data_type() {
        List(_) => return list(array.as_list::<i32>()),
        LargeList(_) => return list(array.as_list::<i64>()),
        ListView(_) => return list(array.as_list_view::<i32>()),
        LargeListView(_) => return list(array.as_list_view::<i64>()),
        FixedSizeList(_, _) => return list(array.as_fixed_size_list()),
        Struct(fields) => {
            let mut checks = Vec::new();
            for (field, child) in fields.iter().zip(array.as_struct().columns()) {
                if let Some(check) =
                    validator(child.as_ref(), true).with_context(|| field.name().clone())?
                {
                    checks.push((field.name(), child, check));
                }
            }
            if checks.is_empty() {
                return Ok(None);
            }
            Box::new(move |row| {
                for (name, child, check) in &mut checks {
                    if child.is_valid(row) {
                        check(row).with_context(|| format!("field {name:?}"))?;
                    }
                }
                Ok(())
            })
        }
        Map(_, _) => {
            let map = array.as_map();
            let keys = map.keys();
            let key: Box<dyn Fn(usize) -> &'a str + '_> = match keys.data_type() {
                Utf8 => Box::new(|i| keys.as_string::<i32>().value(i)),
                LargeUtf8 => Box::new(|i| keys.as_string::<i64>().value(i)),
                Utf8View => Box::new(|i| keys.as_string_view().value(i)),
                ty => bail!(
                    "map keys of type {ty} cannot be encoded as JSON object keys. Use table output or select other columns"
                ),
            };
            let mut values = validator(map.values().as_ref(), true)?;
            let mut seen = HashSet::new();
            Box::new(move |row| {
                seen.clear();
                let offsets = map.value_offsets();
                for i in offsets[row] as usize..offsets[row + 1] as usize {
                    ensure!(keys.is_valid(i), "null map key");
                    let k = key(i);
                    ensure!(seen.insert(k), "duplicate map key {k:?}");
                    if let Some(check) = &mut values
                        && map.values().is_valid(i)
                    {
                        check(i).with_context(|| format!("map key {k:?}"))?;
                    }
                }
                Ok(())
            })
        }
        Float16 if json => {
            let values = array.as_primitive::<Float16Type>().values();
            finite(move |i| values[i].is_finite())
        }
        Float32 if json => {
            let values = array.as_primitive::<Float32Type>().values();
            finite(move |i| values[i].is_finite())
        }
        Float64 if json => {
            let values = array.as_primitive::<Float64Type>().values();
            finite(move |i| values[i].is_finite())
        }
        Date32 | Date64 | Time32(_) | Time64(_) | Timestamp(_, _) => {
            // Display can embed a cast error as text. The fallible API propagates it.
            let formatter = ArrayFormatter::try_new(array, &FormatOptions::default())?;
            let mut scratch = String::new();
            Box::new(move |row| {
                scratch.clear();
                formatter.value(row).write(&mut scratch)?;
                Ok(())
            })
        }
        Dictionary(_, _) => {
            let dict = array.as_any_dictionary();
            let Some(mut check) = validator(dict.values().as_ref(), json)? else {
                return Ok(None);
            };
            let keys = dict.normalized_keys();
            Box::new(move |row| check(keys[row]))
        }
        _ => return Ok(None),
    };
    Ok(Some(check))
}
