//! Shared names for the decoded schema, with semantic annotations from Parquet.

use arrow::datatypes::{DataType, Field, TimeUnit};
use parquet::{
    basic::{
        ConvertedType, LogicalType, Repetition, TimeUnit as ParquetUnit, Type as PhysicalType,
    },
    schema::types::{Type, TypePtr},
};

pub(crate) fn field_type_name(field: &Field, parquet: Option<&Type>) -> String {
    type_name(field.data_type(), parquet)
}

fn type_name(data: &DataType, parquet: Option<&Type>) -> String {
    use DataType::*;

    // Repeated primitive fields in older schemas decode as lists. Apply their
    // semantic annotation to the element, rather than replacing the list.
    match data {
        List(item) | LargeList(item) | ListView(item) | LargeListView(item) => {
            return format!(
                "list<{}>",
                field_type_name(item, parquet.and_then(list_item))
            );
        }
        FixedSizeList(item, count) => {
            return format!(
                "fixed_list<{}, {count}>",
                field_type_name(item, parquet.and_then(list_item))
            );
        }
        Dictionary(_, value) => return type_name(value, parquet),
        RunEndEncoded(_, value) => return field_type_name(value, parquet),
        _ => {}
    }

    let display_zone = match data {
        Timestamp(_, Some(zone)) if !zone.is_empty() && zone.as_ref() != "UTC" => {
            Some(zone.as_ref())
        }
        _ => None,
    };
    if let Some(name) = parquet.and_then(|node| annotated_type_name(node, display_zone)) {
        return name;
    }

    match data {
        Null => "null",
        Boolean => "bool",
        Int8 => "int8",
        Int16 => "int16",
        Int32 => "int32",
        Int64 => "int64",
        UInt8 => "uint8",
        UInt16 => "uint16",
        UInt32 => "uint32",
        UInt64 => "uint64",
        Float16 => "float16",
        Float32 => "float32",
        Float64 => "float64",
        Utf8 | LargeUtf8 | Utf8View => "string",
        Binary | LargeBinary | BinaryView => "bytes",
        FixedSizeBinary(length) => return format!("bytes({length})"),
        Date32 | Date64 => "date",
        Timestamp(unit, timezone) => {
            let unit = arrow_unit(unit);
            return if display_zone.is_none()
                && parquet.is_some_and(|node| {
                    matches!(
                        node,
                        Type::PrimitiveType {
                            physical_type: PhysicalType::INT96,
                            ..
                        }
                    )
                }) {
                format!("timestamp({unit})")
            } else {
                timestamp(
                    unit,
                    timezone.as_ref().is_some_and(|zone| !zone.is_empty()),
                    display_zone,
                )
            };
        }
        Time32(unit) | Time64(unit) => return format!("time({})", arrow_unit(unit)),
        Duration(unit) => return format!("duration({})", arrow_unit(unit)),
        Interval(_) => "interval",
        Decimal32(precision, scale)
        | Decimal64(precision, scale)
        | Decimal128(precision, scale)
        | Decimal256(precision, scale) => return format!("decimal({precision}, {scale})"),
        Struct(fields) => {
            let nodes = parquet.map_or(&[][..], children);
            let members = fields.iter().enumerate().map(|(index, field)| {
                let node = matching_child(nodes, index, field.name()).map(|(_, node)| node);
                member_name(field, node)
            });
            return format!("struct<{}>", join_members(members));
        }
        Map(entries, _) => {
            let nodes = parquet
                .and_then(|node| children(node).first())
                .map_or(&[][..], |node| children(node));
            if let Struct(fields) = entries.data_type()
                && let [key, value] = fields.as_ref()
            {
                return format!(
                    "map<{}, {}>",
                    field_type_name(key, nodes.first().map(AsRef::as_ref)),
                    field_type_name(value, nodes.get(1).map(AsRef::as_ref)),
                );
            }
            "map"
        }
        Union(fields, _) => {
            return format!(
                "union<{}>",
                join_members(fields.iter().map(|(_, field)| member_name(field, None)))
            );
        }
        List(_)
        | LargeList(_)
        | ListView(_)
        | LargeListView(_)
        | FixedSizeList(_, _)
        | Dictionary(_, _)
        | RunEndEncoded(_, _) => unreachable!("handled before annotations"),
    }
    .into()
}

pub(crate) fn matching_child<'a>(
    nodes: &'a [TypePtr],
    index: usize,
    name: &str,
) -> Option<(usize, &'a Type)> {
    nodes
        .get(index)
        .filter(|node| node.name() == name)
        .map(|node| (index, node))
        .or_else(|| {
            nodes
                .iter()
                .enumerate()
                .find(|(_, node)| node.name() == name)
        })
        .map(|(index, node)| (index, node.as_ref()))
}

fn member_name(field: &Field, parquet: Option<&Type>) -> String {
    let name = field.name();
    let mut chars = name.chars();
    let identifier = chars.next().is_some_and(|c| c == '_' || c.is_alphabetic())
        && chars.all(|c| c == '_' || c.is_alphanumeric());
    let name = if identifier {
        name.clone()
    } else {
        format!("`{}`", name.replace('`', "``"))
    };
    format!("{name}: {}", field_type_name(field, parquet))
}

fn join_members(members: impl Iterator<Item = String>) -> String {
    members.collect::<Vec<_>>().join(", ")
}

fn children(node: &Type) -> &[TypePtr] {
    match node {
        Type::GroupType { fields, .. } => fields,
        Type::PrimitiveType { .. } => &[],
    }
}

fn is_list(node: &Type) -> bool {
    let info = node.get_basic_info();
    info.converted_type() == ConvertedType::LIST
        || matches!(info.logical_type_ref(), Some(LogicalType::List))
}

fn list_item(node: &Type) -> Option<&Type> {
    let info = node.get_basic_info();
    let key_only_map = matches!(info.logical_type_ref(), Some(LogicalType::Map))
        || matches!(
            info.converted_type(),
            ConvertedType::MAP | ConvertedType::MAP_KEY_VALUE
        );
    if !is_list(node) && !key_only_map {
        // Repeated fields without a list wrapper carry the element type themselves.
        return Some(node);
    }
    let repeated = children(node).first()?.as_ref();
    if let [item] = children(repeated) {
        // Legacy one-field tuple wrappers are the element, unless the group
        // itself encodes a list or has a repeated child (a nested list).
        let legacy_tuple = repeated.name() == "array"
            || repeated.name().strip_suffix("_tuple") == Some(node.name());
        if !legacy_tuple
            || is_list(repeated)
            || item.get_basic_info().repetition() == Repetition::REPEATED
        {
            return Some(item);
        }
    }
    Some(repeated)
}

fn annotated_type_name(node: &Type, display_zone: Option<&str>) -> Option<String> {
    use ConvertedType as Legacy;
    use LogicalType as Logical;

    let info = node.get_basic_info();
    let name = match info.logical_type_ref() {
        Some(Logical::String) => "string",
        Some(Logical::Enum) => "enum",
        Some(Logical::Uuid) => "uuid",
        Some(Logical::Unknown) => "null",
        Some(Logical::Float16) => "float16",
        Some(Logical::Json) => "json",
        Some(Logical::Bson) => "bson",
        Some(Logical::Variant(_)) => "variant",
        Some(Logical::Geometry(_)) => "geometry",
        Some(Logical::Geography(_)) => "geography",
        Some(Logical::Date) => "date",
        Some(Logical::Decimal(decimal)) => {
            return Some(format!("decimal({}, {})", decimal.precision, decimal.scale));
        }
        Some(Logical::Time(time)) => {
            let unit = parquet_unit(&time.unit);
            let basis = if time.is_adjusted_to_u_t_c {
                ", utc"
            } else {
                ""
            };
            return Some(format!("time({unit}{basis})"));
        }
        Some(Logical::Timestamp(time)) => {
            return Some(timestamp(
                parquet_unit(&time.unit),
                time.is_adjusted_to_u_t_c,
                display_zone,
            ));
        }
        Some(_) => return None,
        None => match info.converted_type() {
            Legacy::UTF8 => "string",
            Legacy::ENUM => "enum",
            Legacy::JSON => "json",
            Legacy::BSON => "bson",
            Legacy::INTERVAL => "interval",
            Legacy::TIME_MILLIS => "time(ms, utc)",
            Legacy::TIME_MICROS => "time(us, utc)",
            Legacy::TIMESTAMP_MILLIS => return Some(timestamp("ms", true, display_zone)),
            Legacy::TIMESTAMP_MICROS => return Some(timestamp("us", true, display_zone)),
            _ => return None,
        },
    };
    Some(name.into())
}

fn timestamp(unit: &str, utc: bool, display_zone: Option<&str>) -> String {
    match (utc, display_zone) {
        (true, Some(zone)) => format!("timestamp({unit}, tz={zone})"),
        (true, None) => format!("timestamp({unit}, utc)"),
        (false, _) => format!("timestamp({unit}, local)"),
    }
}

fn arrow_unit(unit: &TimeUnit) -> &'static str {
    match unit {
        TimeUnit::Second => "s",
        TimeUnit::Millisecond => "ms",
        TimeUnit::Microsecond => "us",
        TimeUnit::Nanosecond => "ns",
    }
}

fn parquet_unit(unit: &ParquetUnit) -> &'static str {
    match unit {
        ParquetUnit::MILLIS => "ms",
        ParquetUnit::MICROS => "us",
        ParquetUnit::NANOS => "ns",
    }
}

#[cfg(test)]
mod tests {
    use std::sync::Arc;

    use parquet::{
        arrow::{
            ARROW_SCHEMA_META_KEY, ArrowSchemaConverter, encode_arrow_schema,
            parquet_to_arrow_schema,
        },
        file::metadata::KeyValue,
        schema::{parser::parse_message_type, types::SchemaDescriptor},
    };

    use super::*;

    #[test]
    fn combines_real_parquet_annotations_with_arrow_structure() {
        let parquet = parse_message_type(
            "message types {
                REQUIRED BINARY text (STRING);
                OPTIONAL BINARY payload (JSON);
                OPTIONAL BINARY raw;
                OPTIONAL FIXED_LEN_BYTE_ARRAY(16) fixed;
                OPTIONAL FIXED_LEN_BYTE_ARRAY(16) identifier (UUID);
                OPTIONAL FIXED_LEN_BYTE_ARRAY(2) half (FLOAT16);
                OPTIONAL INT32 tiny (UINT_8);
                OPTIONAL INT64 amount (DECIMAL(18,4));
                OPTIONAL INT32 midnight (TIME(MILLIS,false));
                OPTIONAL INT64 instant (TIMESTAMP(MICROS,true));
                OPTIONAL INT64 wall_clock (TIMESTAMP(MICROS,false));
                OPTIONAL INT96 legacy;
                OPTIONAL GROUP samples (LIST) {
                    REPEATED GROUP list {
                        OPTIONAL GROUP element (LIST) {
                            REPEATED GROUP list { REQUIRED DOUBLE element; }
                        }
                    }
                }
                OPTIONAL GROUP attributes (MAP) {
                    REPEATED GROUP key_value {
                        REQUIRED BINARY key (STRING);
                        OPTIONAL GROUP value {
                            OPTIONAL BINARY JsonValue (JSON);
                            OPTIONAL FIXED_LEN_BYTE_ARRAY(16) uuid (UUID);
                        }
                    }
                }
                REPEATED BINARY labels (ENUM);
                OPTIONAL GROUP old_list (LIST) {
                    REPEATED GROUP array { REQUIRED BINARY item (JSON); }
                }
            }",
        )
        .unwrap();
        let descriptor = SchemaDescriptor::new(Arc::new(parquet));
        let arrow = parquet_to_arrow_schema(&descriptor, None).unwrap();
        let names: Vec<_> = arrow
            .fields()
            .iter()
            .zip(descriptor.root_schema().get_fields())
            .map(|(field, node)| field_type_name(field, Some(node)))
            .collect();
        assert_eq!(
            names,
            [
                "string",
                "json",
                "bytes",
                "bytes(16)",
                "uuid",
                "float16",
                "uint8",
                "decimal(18, 4)",
                "time(ms)",
                "timestamp(us, utc)",
                "timestamp(us, local)",
                "timestamp(ns)",
                "list<list<float64>>",
                "map<string, struct<JsonValue: json, uuid: uuid>>",
                "list<enum>",
                "list<struct<item: json>>",
            ]
        );
    }

    #[test]
    fn preserves_fixed_sizes_and_hides_arrow_storage_layouts() {
        let bytes = Arc::new(Field::new("item", DataType::UInt8, true));
        let dictionary =
            DataType::Dictionary(Box::new(DataType::Int32), Box::new(DataType::Utf8View));
        assert_eq!(type_name(&dictionary, None), "string");
        assert_eq!(type_name(&DataType::BinaryView, None), "bytes");
        assert_eq!(
            type_name(&DataType::ListView(bytes.clone()), None),
            "list<uint8>"
        );
        assert_eq!(
            type_name(&DataType::FixedSizeList(bytes, 16), None),
            "fixed_list<uint8, 16>"
        );
    }

    #[test]
    fn names_preserved_timezones_and_falls_back_to_parquet_semantics() {
        use arrow::datatypes::Schema;

        let zone = |name: &str, tz: &str| {
            Field::new(
                name,
                DataType::Timestamp(TimeUnit::Microsecond, Some(tz.into())),
                true,
            )
        };
        let schema = Schema::new(vec![
            zone("shanghai", "Asia/Shanghai"),
            zone("positive", "+06:00"),
            zone("utc", "UTC"),
            Field::new(
                "wall_clock",
                DataType::Timestamp(TimeUnit::Microsecond, None),
                true,
            ),
            Field::new_list("samples", zone("element", "America/New_York"), true),
        ]);
        let parquet = ArrowSchemaConverter::new().convert(&schema).unwrap();
        let metadata = vec![KeyValue::new(
            ARROW_SCHEMA_META_KEY.to_owned(),
            Some(encode_arrow_schema(&schema)),
        )];
        let names = |metadata| {
            let arrow = parquet_to_arrow_schema(&parquet, metadata).unwrap();
            arrow
                .fields()
                .iter()
                .zip(parquet.root_schema().get_fields())
                .map(|(field, node)| field_type_name(field, Some(node)))
                .collect::<Vec<_>>()
        };
        assert_eq!(
            names(Some(&metadata)),
            [
                "timestamp(us, tz=Asia/Shanghai)",
                "timestamp(us, tz=+06:00)",
                "timestamp(us, utc)",
                "timestamp(us, local)",
                "list<timestamp(us, tz=America/New_York)>",
            ]
        );
        assert_eq!(
            names(None),
            [
                "timestamp(us, utc)",
                "timestamp(us, utc)",
                "timestamp(us, utc)",
                "timestamp(us, local)",
                "list<timestamp(us, utc)>",
            ]
        );
    }
}
