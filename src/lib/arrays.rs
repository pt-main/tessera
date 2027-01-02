use std::collections::BTreeMap;

use base64::Engine;
use compact_str::CompactString;

use crate::structures::Map;

/// Target container for parsed Tessera arrays.
pub trait Array<'a> {
    /// Element type stored in the array.
    type Item;

    /// Creates an empty array instance.
    fn new() -> Self;

    /// Expected Tessera type byte (`b'i'`, `b'f'`, `b's'`, `b'b'`, `b'l'`).
    fn expected_type() -> u8;

    /// Checks whether `type_byte` matches this array type.
    fn matches_type(type_byte: u8) -> bool {
        type_byte == Self::expected_type()
    }

    /// Parses a single element from its string representation.
    fn parse_item(raw: &'a str) -> Option<Self::Item>;

    /// Appends a parsed element to the array.
    fn add_item(&mut self, item: Self::Item);
}

/// Errors returned when parsing an array from a string or map.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ArrayError {
    /// Input string is shorter than the required header and separator.
    TooShort,
    /// Declared or map element type byte does not match `T`.
    InvalidType { expected: u8, got: u8 },
    /// Separator length byte is not in `b'1'..=b'9'` or separator contains non-printable ASCII bytes.
    InvalidSepLen(u8),
    /// Map key cannot be parsed as a `usize` index.
    InvalidIndex { key: String },
    /// Element at `index` failed to parse.
    InvalidElement { index: usize },
}

/// Parses an array encoded in a single string into `T`:
///
/// ```text
/// "[array type symbol][separator length 1..=9][separator][element 0][separator]..."
/// // Example:
/// "i2//0//1//2" -> IntArray([0, 1, 2])
/// ```
///
/// A header with an empty body (e.g. `"i1,"` or `"s3///"`) produces an empty array.
pub fn parse_array_from_str<'a, T: Array<'a>>(raw: &'a str) -> Result<T, ArrayError> {
    let bytes = raw.as_bytes();
    if bytes.len() < 2 {
        return Err(ArrayError::TooShort);
    }

    let type_byte = bytes[0];
    if !T::matches_type(type_byte) {
        return Err(ArrayError::InvalidType {
            expected: T::expected_type(),
            got: type_byte,
        });
    }

    let len_byte = bytes[1];
    if !(b'1'..=b'9').contains(&len_byte) {
        return Err(ArrayError::InvalidSepLen(len_byte));
    }
    let sep_len = (len_byte - b'0') as usize;

    if bytes.len() < 2 + sep_len {
        return Err(ArrayError::TooShort);
    }

    let sep_bytes = &bytes[2..2 + sep_len];
    if !sep_bytes.iter().all(|b| b.is_ascii_graphic() || *b == b' ') {
        return Err(ArrayError::InvalidSepLen(len_byte));
    }

    let sep = &raw[2..2 + sep_len];
    let body = &raw[2 + sep_len..];

    let mut out = T::new();
    if body.is_empty() {
        return Ok(out);
    }

    for (index, part) in body.split(sep).enumerate() {
        let item = T::parse_item(part).ok_or(ArrayError::InvalidElement { index })?;
        out.add_item(item);
    }

    Ok(out)
}

/// Parses an array from a typed `Config` map keyed by non-negative integer strings:
///
/// ```text
/// <arr
///     0 i 1
///     2 i 2
/// >
/// ```
///
/// Keys are parsed as `usize` and sorted numerically on insertion, so gaps are allowed.
pub fn parse_array_from_map<'a, T, V>(map: &'a Map<CompactString, V>) -> Result<T, ArrayError>
where
    T: Array<'a>,
    V: IntoArrayItem<'a, T::Item> + 'a,
{
    let type_byte = V::TYPE_BYTE;
    if !T::matches_type(type_byte) {
        return Err(ArrayError::InvalidType {
            expected: T::expected_type(),
            got: type_byte,
        });
    }

    let mut sorted: BTreeMap<usize, &'a V> = BTreeMap::new();
    for (key, val) in map {
        let idx = key.as_str().parse::<usize>().map_err(|_| ArrayError::InvalidIndex {
            key: key.to_string(),
        })?;
        sorted.insert(idx, val);
    }

    let mut out = T::new();
    for (_, val) in sorted {
        out.add_item(val.into_array_item());
    }

    Ok(out)
}

/// Converts a value stored in a `Config` field map directly into an array element.
pub trait IntoArrayItem<'a, Item> {
    /// Tessera type byte corresponding to this field map value type.
    const TYPE_BYTE: u8;

    /// Extracts or borrows an array element from `self`.
    fn into_array_item(&'a self) -> Item;
}

impl<'a> IntoArrayItem<'a, i64> for i64 {
    const TYPE_BYTE: u8 = b'i';
    fn into_array_item(&'a self) -> i64 {
        *self
    }
}

impl<'a> IntoArrayItem<'a, f64> for f64 {
    const TYPE_BYTE: u8 = b'f';
    fn into_array_item(&'a self) -> f64 {
        *self
    }
}

impl<'a> IntoArrayItem<'a, &'a str> for CompactString {
    const TYPE_BYTE: u8 = b's';
    fn into_array_item(&'a self) -> &'a str {
        self.as_str()
    }
}

impl<'a> IntoArrayItem<'a, Vec<u8>> for Vec<u8> {
    const TYPE_BYTE: u8 = b'b';
    fn into_array_item(&'a self) -> Vec<u8> {
        self.clone()
    }
}

impl<'a> IntoArrayItem<'a, bool> for bool {
    const TYPE_BYTE: u8 = b'l';
    fn into_array_item(&'a self) -> bool {
        *self
    }
}

/// Array of 64-bit signed integers (`i`).
pub struct IntArray(pub Vec<i64>);

impl<'a> Array<'a> for IntArray {
    type Item = i64;

    fn new() -> Self {
        Self(Vec::new())
    }

    fn expected_type() -> u8 {
        b'i'
    }

    fn parse_item(raw: &'a str) -> Option<Self::Item> {
        raw.parse::<i64>().ok()
    }

    fn add_item(&mut self, item: Self::Item) {
        self.0.push(item);
    }
}

/// Array of 64-bit floating-point numbers (`f`).
pub struct FloatArray(pub Vec<f64>);

impl<'a> Array<'a> for FloatArray {
    type Item = f64;

    fn new() -> Self {
        Self(Vec::new())
    }

    fn expected_type() -> u8 {
        b'f'
    }

    fn parse_item(raw: &'a str) -> Option<Self::Item> {
        raw.parse::<f64>().ok()
    }

    fn add_item(&mut self, item: Self::Item) {
        self.0.push(item);
    }
}

/// Zero-copy array of UTF-8 string slices (`s`).
pub struct StrArray<'a>(pub Vec<&'a str>);

impl<'a> Array<'a> for StrArray<'a> {
    type Item = &'a str;

    fn new() -> Self {
        Self(Vec::new())
    }

    fn expected_type() -> u8 {
        b's'
    }

    fn parse_item(raw: &'a str) -> Option<Self::Item> {
        Some(raw)
    }

    fn add_item(&mut self, item: Self::Item) {
        self.0.push(item);
    }
}

/// Array of decoded byte buffers (`b`, Base64 in string form).
pub struct BytesArray(pub Vec<Vec<u8>>);

impl<'a> Array<'a> for BytesArray {
    type Item = Vec<u8>;

    fn new() -> Self {
        Self(Vec::new())
    }

    fn expected_type() -> u8 {
        b'b'
    }

    fn parse_item(raw: &'a str) -> Option<Self::Item> {
        base64::engine::general_purpose::STANDARD.decode(raw).ok()
    }

    fn add_item(&mut self, item: Self::Item) {
        self.0.push(item);
    }
}

/// Array of boolean values (`l`: `true`, `false`, `1`, `0`).
pub struct BoolArray(pub Vec<bool>);

impl<'a> Array<'a> for BoolArray {
    type Item = bool;

    fn new() -> Self {
        Self(Vec::new())
    }

    fn expected_type() -> u8 {
        b'l'
    }

    fn parse_item(raw: &'a str) -> Option<Self::Item> {
        match raw {
            "true" | "1" => Some(true),
            "false" | "0" => Some(false),
            _ => None,
        }
    }

    fn add_item(&mut self, item: Self::Item) {
        self.0.push(item);
    }
}
