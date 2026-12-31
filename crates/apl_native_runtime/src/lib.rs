#![allow(clippy::missing_safety_doc)]

//! Bootstrap implementation of the APL native runtime ABI.
//!
//! All exported `apl_rt_*` functions share one safety contract: the caller must
//! pass a live `NativeContext` and valid immutable APLABI1 records/tables for
//! the complete duration of each call. Generated `APLASM1` code is the intended
//! caller and satisfies that contract.

use apl_crypto::{sha1, sha256, sha3_384, sha512};
use apl_core::{Expression, ProtectionLevel, Statement, Value as AstValue, VariableKind};
use apl_parser;
use apl_raw_memory::{
    AbiSignature, Descriptor, RawMemoryTable, ScopePolicy, State as RawMemoryState,
    DESCRIPTOR_MAGIC,
};
use apl_windows::WindowsHost;
#[cfg(windows)]
use native_tls::{TlsConnector, TlsStream};
#[cfg(target_os = "linux")]
use rustls::{ClientConfig, ClientConnection, RootCertStore, StreamOwned};
#[cfg(target_os = "linux")]
use std::sync::Arc;
use std::{
    collections::{BTreeMap, BTreeSet, HashMap, VecDeque},
    env,
    ffi::OsStr,
    fs,
    io::{self, IsTerminal, Read, Write},
    net::{Shutdown, SocketAddr, TcpListener, TcpStream, ToSocketAddrs, UdpSocket},
    process::{Command, Stdio},
    ptr,
    rc::Rc,
    slice,
    time::{Duration, Instant, SystemTime, UNIX_EPOCH},
};

fn utc_datetime_fields() -> Result<[i64; 7], String> {
    let elapsed = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_err(|_| "system clock is before the Unix epoch".to_owned())?;
    let seconds =
        i64::try_from(elapsed.as_secs()).map_err(|_| "system time is out of range".to_owned())?;
    let days = seconds / 86_400;
    let second_of_day = seconds % 86_400;

    let shifted_days = days
        .checked_add(719_468)
        .ok_or_else(|| "system time is out of range".to_owned())?;
    let era = if shifted_days >= 0 {
        shifted_days / 146_097
    } else {
        (shifted_days - 146_096) / 146_097
    };
    let day_of_era = shifted_days - era * 146_097;
    let year_of_era =
        (day_of_era - day_of_era / 1_460 + day_of_era / 36_524 - day_of_era / 146_096) / 365;
    let mut year = year_of_era + era * 400;
    let day_of_year = day_of_era - (365 * year_of_era + year_of_era / 4 - year_of_era / 100);
    let month_part = (5 * day_of_year + 2) / 153;
    let day = day_of_year - (153 * month_part + 2) / 5 + 1;
    let month = month_part + if month_part < 10 { 3 } else { -9 };
    year += i64::from(month <= 2);

    Ok([
        year,
        month,
        day,
        second_of_day / 3_600,
        second_of_day / 60 % 60,
        second_of_day % 60,
        i64::from(elapsed.subsec_millis()),
    ])
}

pub const INPUT_PROTOCOL: &[u8] = b"\0APLIN1:";

fn invalid_input_frame(message: &'static str) -> io::Error {
    io::Error::new(io::ErrorKind::InvalidData, message)
}

fn take_frame_length(bytes: &[u8], cursor: &mut usize) -> io::Result<usize> {
    let remaining = bytes
        .get(*cursor..)
        .ok_or_else(|| invalid_input_frame("truncated APL input frame"))?;
    let separator = remaining
        .iter()
        .position(|byte| *byte == b':')
        .ok_or_else(|| invalid_input_frame("missing APL input frame separator"))?;
    if separator == 0 {
        return Err(invalid_input_frame("empty APL input frame length"));
    }
    let value = std::str::from_utf8(&remaining[..separator])
        .ok()
        .and_then(|value| value.parse::<usize>().ok())
        .ok_or_else(|| invalid_input_frame("invalid APL input frame length"))?;
    *cursor += separator + 1;
    Ok(value)
}

fn decode_input_frame(bytes: &[u8]) -> io::Result<Option<Vec<String>>> {
    if !bytes.starts_with(INPUT_PROTOCOL) {
        return Ok(None);
    }
    let mut cursor = INPUT_PROTOCOL.len();
    let count = take_frame_length(bytes, &mut cursor)?;
    let minimum_frame_bytes = count
        .checked_mul(2)
        .ok_or_else(|| invalid_input_frame("APL input frame value count is too large"))?;
    if minimum_frame_bytes > bytes.len().saturating_sub(cursor) {
        return Err(invalid_input_frame(
            "APL input frame value count exceeds payload",
        ));
    }
    let mut values = Vec::with_capacity(count);
    for _ in 0..count {
        let length = take_frame_length(bytes, &mut cursor)?;
        let end = cursor
            .checked_add(length)
            .filter(|end| *end <= bytes.len())
            .ok_or_else(|| invalid_input_frame("truncated APL input frame value"))?;
        let value = std::str::from_utf8(&bytes[cursor..end])
            .map_err(|_| invalid_input_frame("APL input frame value is not UTF-8"))?;
        values.push(value.to_owned());
        cursor = end;
    }
    if cursor != bytes.len() {
        return Err(invalid_input_frame("trailing bytes in APL input frame"));
    }
    Ok(Some(values))
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
enum Protection {
    Av,
    Asv,
    Sasv,
}

impl Protection {
    fn from_id(id: i64) -> Result<Self, String> {
        match id {
            0 => Ok(Self::Av),
            1 => Ok(Self::Asv),
            2 => Ok(Self::Sasv),
            _ => Err(format!("invalid protection id `{id}`")),
        }
    }

    fn name(self) -> &'static str {
        match self {
            Self::Av => "AV",
            Self::Asv => "ASV",
            Self::Sasv => "SASV",
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum ValueType {
    Int,
    Float,
    Bool,
    Str,
    Bytes,
    Json,
}

#[derive(Debug, PartialEq)]
struct RuntimeString {
    text: String,
    chars: Vec<char>,
}

impl RuntimeString {
    fn new(text: String) -> Self {
        let chars = text.chars().collect();
        Self { text, chars }
    }

    fn as_str(&self) -> &str {
        &self.text
    }
}

impl ValueType {
    fn name(self) -> &'static str {
        match self {
            Self::Int => "Int",
            Self::Float => "Float",
            Self::Bool => "Bool",
            Self::Str => "Str",
            Self::Bytes => "Bytes",
            Self::Json => "Json",
        }
    }
}

#[derive(Debug, Clone, PartialEq)]
enum Data {
    FromEnd(i64),
    Int(i64),
    Float(f64),
    Bool(bool),
    Str(Rc<RuntimeString>),
    Bytes(Vec<u8>),
    Json(String),
    List(Rc<Vec<Value>>),
    Dict(Rc<Dictionary>),
    None,
}

const RESOURCE_BUNDLE_MAGIC: &[u8] = b"APLRES1\0";
const RESOURCE_URI_PREFIX: &str = "resource://";

#[derive(Debug, Default)]
struct ResourceBundle {
    entries: BTreeMap<String, Vec<u8>>,
}

impl ResourceBundle {
    fn from_bytes(bytes: &[u8]) -> Result<Self, String> {
        if bytes.len() < RESOURCE_BUNDLE_MAGIC.len() + 4
            || &bytes[..RESOURCE_BUNDLE_MAGIC.len()] != RESOURCE_BUNDLE_MAGIC
        {
            return Err("invalid APL resource bundle magic".to_owned());
        }
        let mut cursor = RESOURCE_BUNDLE_MAGIC.len();
        let count = read_bundle_u32(bytes, &mut cursor)? as usize;
        let mut entries = BTreeMap::new();
        for _ in 0..count {
            let name_len = read_bundle_u32(bytes, &mut cursor)? as usize;
            let data_len = usize::try_from(read_bundle_u64(bytes, &mut cursor)?)
                .map_err(|_| "APL resource bundle entry is too large".to_owned())?;
            let name_bytes = read_bundle_slice(bytes, &mut cursor, name_len)?;
            let name = std::str::from_utf8(name_bytes)
                .map_err(|_| "APL resource bundle contains a non-UTF-8 name".to_owned())?;
            let name = normalize_resource_name(name)?;
            let data = read_bundle_slice(bytes, &mut cursor, data_len)?.to_vec();
            if entries.insert(name.clone(), data).is_some() {
                return Err(format!("APL resource bundle contains duplicate `{name}`"));
            }
        }
        if cursor != bytes.len() {
            return Err("APL resource bundle has trailing bytes".to_owned());
        }
        Ok(Self { entries })
    }

    fn read(&self, name: &str) -> Option<&[u8]> {
        self.entries.get(name).map(Vec::as_slice)
    }

    fn exists(&self, name: &str) -> bool {
        self.entries.contains_key(name)
    }

    fn list(&self, prefix: &str) -> Vec<String> {
        let prefix = if prefix.is_empty() {
            String::new()
        } else {
            format!("{prefix}/")
        };
        let mut names = BTreeMap::<String, ()>::new();
        for name in self.entries.keys() {
            if let Some(rest) = name.strip_prefix(&prefix) {
                if rest.is_empty() {
                    continue;
                }
                let first = rest.split('/').next().unwrap_or(rest);
                names.insert(first.to_owned(), ());
            }
        }
        names.into_keys().collect()
    }
}

fn read_bundle_slice<'a>(bytes: &'a [u8], cursor: &mut usize, length: usize) -> Result<&'a [u8], String> {
    let end = cursor
        .checked_add(length)
        .filter(|end| *end <= bytes.len())
        .ok_or_else(|| "truncated APL resource bundle".to_owned())?;
    let value = &bytes[*cursor..end];
    *cursor = end;
    Ok(value)
}

fn read_bundle_u32(bytes: &[u8], cursor: &mut usize) -> Result<u32, String> {
    let value = read_bundle_slice(bytes, cursor, 4)?;
    Ok(u32::from_le_bytes(value.try_into().expect("resource bundle u32")))
}

fn read_bundle_u64(bytes: &[u8], cursor: &mut usize) -> Result<u64, String> {
    let value = read_bundle_slice(bytes, cursor, 8)?;
    Ok(u64::from_le_bytes(value.try_into().expect("resource bundle u64")))
}

fn normalize_resource_name(name: &str) -> Result<String, String> {
    if name.is_empty() || name.contains('\0') {
        return Err("resource name must not be empty or contain NUL".to_owned());
    }
    let name = name.replace('\\', "/");
    if name.starts_with('/') || name.split('/').next().is_some_and(|part| part.ends_with(':')) {
        return Err(format!("resource name `{name}` must be relative"));
    }
    let mut parts = Vec::new();
    for part in name.split('/') {
        match part {
            "" | "." => {}
            ".." => return Err(format!("resource name `{name}` may not contain `..`")),
            value => parts.push(value),
        }
    }
    if parts.is_empty() {
        return Err(format!("resource name `{name}` must not be empty"));
    }
    Ok(parts.join("/"))
}

fn resource_uri_name(path: &str) -> Result<String, String> {
    let name = path
        .strip_prefix(RESOURCE_URI_PREFIX)
        .ok_or_else(|| "not a resource URI".to_owned())?;
    if name.is_empty() {
        return Ok(String::new());
    }
    normalize_resource_name(name)
}

#[derive(Debug, Clone, PartialEq, Eq, Hash)]
enum DictionaryKey { Text(String), Int(i64), Float(u64) }

#[derive(Debug, Clone, PartialEq)]
struct DictionaryEntry { value_type: String, protection: Protection, values: Vec<Value>, depth: usize }

#[derive(Debug, Clone, PartialEq, Default)]
struct Dictionary { entries: HashMap<DictionaryKey, DictionaryEntry>, depth: usize }

fn dictionary_key(value: &Value) -> Result<DictionaryKey, String> {
    match &value.data {
        Data::Str(text) => Ok(DictionaryKey::Text(text.as_str().to_owned())),
        Data::Int(value) => Ok(DictionaryKey::Int(*value)),
        Data::Float(value) if value.is_finite() => Ok(DictionaryKey::Float(if *value == 0.0 { 0.0f64.to_bits() } else { value.to_bits() })),
        _ => Err("dict key must be Str, Int, or finite Float".into()),
    }
}

fn dictionary_value_type(value: &Value) -> &'static str {
    match value.data {
        Data::Int(_) => "Int", Data::Float(_) => "Float", Data::Bool(_) => "Bool",
        Data::Str(_) => "Str", Data::Bytes(_) => "Bytes", Data::Json(_) => "Json",
        Data::List(_) => "List", Data::Dict(_) => "Dict", _ => "None",
    }
}

fn dictionary_store(entry: &DictionaryEntry, value: Value) -> Result<Value, String> {
    if !matches!(value.data, Data::None) && dictionary_value_type(&value) != entry.value_type {
        return Err(format!("dict value requires {}, got {}", entry.value_type, dictionary_value_type(&value)));
    }
    if value.effective_protection() > entry.protection {
        return Err("refusing to downgrade dict entry protection".into());
    }
    Ok(value.with_protection(entry.protection).stored())
}

#[derive(Debug, Clone, PartialEq)]
struct Value {
    data: Data,
    protection: Protection,
    direct_input: bool,
}

impl Value {
    fn effective_protection(&self) -> Protection {
        match &self.data {
            Data::Dict(dictionary) => dictionary.entries.values().map(|e| e.protection).fold(self.protection, Protection::max),
            Data::List(values) => values.iter().map(Value::effective_protection).fold(self.protection, Protection::max),
            _ => self.protection,
        }
    }
    fn new(data: Data, protection: Protection) -> Self {
        Self {
            data,
            protection,
            direct_input: false,
        }
    }

    fn none(protection: Protection) -> Self {
        Self::new(Data::None, protection)
    }

    fn str(value: impl Into<String>) -> Self {
        Self::new(
            Data::Str(Rc::new(RuntimeString::new(value.into()))),
            Protection::Av,
        )
    }

    fn list(values: Vec<Self>) -> Self {
        let protection = values
            .iter()
            .map(Value::effective_protection)
            .max()
            .unwrap_or(Protection::Av);
        Self::new(Data::List(Rc::new(values)), protection)
    }

    fn stored(mut self) -> Self {
        self.direct_input = false;
        self
    }

    fn with_protection(mut self, protection: Protection) -> Self {
        self.protection = if matches!(self.data, Data::List(_)) {
            self.protection.max(protection)
        } else {
            protection
        };
        self
    }

    fn matches_type(&self, value_type: ValueType) -> bool {
        matches!(
            (&self.data, value_type),
            (Data::Int(_), ValueType::Int)
                | (Data::Float(_), ValueType::Float)
                | (Data::Bool(_), ValueType::Bool)
                | (Data::Str(_), ValueType::Str)
                | (Data::Bytes(_), ValueType::Bytes)
                | (Data::Json(_), ValueType::Json)
        )
    }

    fn convert(self, value_type: ValueType) -> Self {
        let protection = self.effective_protection();
        if matches!(self.data, Data::None) {
            return Self::none(protection);
        }
        let rendered = self.render();
        let data = match value_type {
            ValueType::Int => match &self.data {
                Data::Int(value) => Some(Data::Int(*value)),
                Data::Float(value)
                    if value.is_finite()
                        && *value >= i64::MIN as f64
                        && *value < -(i64::MIN as f64) =>
                {
                    Some(Data::Int(*value as i64))
                }
                _ => rendered.parse().ok().map(Data::Int),
            },
            ValueType::Float => rendered.parse().ok().map(Data::Float),
            ValueType::Bool => match rendered.as_str() {
                "true" => Some(Data::Bool(true)),
                "false" => Some(Data::Bool(false)),
                _ => None,
            },
            ValueType::Str => Some(Data::Str(Rc::new(RuntimeString::new(rendered)))),
            // Keep byte buffers as byte buffers.  Rendering first would make
            // `bytes([already bytes])` encode their debug representation.
            ValueType::Bytes => match &self.data {
                Data::Bytes(value) => Some(Data::Bytes(value.clone())),
                Data::List(values) => {
                    let mut bytes = Vec::with_capacity(values.len());
                    for value in values.iter() {
                        let Data::Int(value) = &value.data else {
                            return Self::none(protection);
                        };
                        let Ok(value) = u8::try_from(*value) else {
                            return Self::none(protection);
                        };
                        bytes.push(value);
                    }
                    Some(Data::Bytes(bytes))
                }
                _ => Some(Data::Bytes(rendered.into_bytes())),
            },
            ValueType::Json => match &self.data {
                Data::Json(value) => Some(Data::Json(value.clone())),
                _ => serde_json::from_str::<serde_json::Value>(&rendered)
                    .ok()
                    .map(|_| Data::Json(rendered)),
            },
        };
        data.map(|data| Self::new(data, protection))
            .unwrap_or_else(|| Self::none(protection))
    }

    fn render(&self) -> String {
        match &self.data {
            Data::FromEnd(value) => format!("^{value}"),
            Data::Int(value) => value.to_string(),
            Data::Float(value) => value.to_string(),
            Data::Bool(value) => value.to_string(),
            Data::Str(value) => value.text.clone(),
            Data::Json(value) => value.clone(),
            Data::Bytes(value) => format!("{value:?}"),
            Data::List(values) => format!(
                "[{}]",
                values
                    .iter()
                    .map(Value::render)
                    .collect::<Vec<_>>()
                    .join(", ")
            ),
            Data::None => "NONE".to_owned(),
            Data::Dict(_) => "<Dict>".to_owned(),
        }
    }

    fn refresh_list_protection(&mut self) {
        if let Data::List(values) = &self.data {
            self.protection = values
                .iter()
                .map(Value::effective_protection)
                .max()
                .unwrap_or(Protection::Av);
        }
    }
}

fn native_apd_records(path: &str) -> Result<Vec<Statement>, String> {
    let source = fs::read_to_string(path)
        .map_err(|error| format!("data file `{path}` could not be read: {error}"))?;
    let program = apl_parser::parse_program(&source).map_err(|error| {
        format!("invalid APD file `{path}` at {}:{}: {}", error.line, error.column, error.message)
    })?;
    if program.statements.iter().all(|statement| matches!(
        statement,
        Statement::VariableDecl(_) | Statement::ListDecl(_) | Statement::DictDecl(_)
    )) {
        Ok(program.statements)
    } else {
        Err(format!("APD file `{path}` may contain only typed, list, and dict declarations"))
    }
}

fn native_apd_protection(kind: VariableKind) -> Protection {
    match kind {
        VariableKind::Av => Protection::Av,
        VariableKind::Asv => Protection::Asv,
        VariableKind::Sasv => Protection::Sasv,
    }
}

fn native_apd_value(expression: &Expression) -> Result<Value, String> {
    match expression {
        Expression::Literal(value) => Ok(match value {
            AstValue::Int(value) => Value::new(Data::Int(*value), Protection::Av),
            AstValue::Float(value) => Value::new(Data::Float(*value), Protection::Av),
            AstValue::Bool(value) => Value::new(Data::Bool(*value), Protection::Av),
            AstValue::Str(value) => Value::str(value.clone()),
            AstValue::Bytes(value) => Value::new(Data::Bytes(value.clone()), Protection::Av),
            AstValue::Json(value) => Value::new(Data::Json(value.clone()), Protection::Av),
        }),
        Expression::None => Ok(Value::none(Protection::Av)),
        Expression::ListLiteral(elements) => {
            let values = elements
                .iter()
                .map(|element| {
                    let value = native_apd_value(&element.value)?;
                    Ok(match element.protection {
                        Some(ProtectionLevel::Sasv) => return Err("SASV values require an explicit sealed APD operation".to_owned()),
                        Some(ProtectionLevel::Av) => value.with_protection(Protection::Av),
                        Some(ProtectionLevel::Asv) => value.with_protection(Protection::Asv),
                        None => value,
                    })
                })
                .collect::<Result<Vec<_>, String>>()?;
            Ok(Value::list(values))
        }
        _ => Err("APD values may not execute expressions or reference program state".to_owned()),
    }
}

fn native_apd_statement_value(statement: &Statement) -> Result<Value, String> {
    match statement {
        Statement::VariableDecl(decl) => {
            if decl.kind == VariableKind::Sasv {
                return Err("SASV values require an explicit sealed APD operation".to_owned());
            }
            Ok(native_apd_value(&decl.initial_value)?.with_protection(native_apd_protection(decl.kind)))
        }
        Statement::ListDecl(decl) => {
            let values = decl.elements.iter().map(|element| {
                let value = native_apd_value(&element.value)?;
                match element.protection {
                    Some(ProtectionLevel::Sasv) => Err("SASV values require an explicit sealed APD operation".to_owned()),
                    Some(ProtectionLevel::Av) => Ok(value.with_protection(Protection::Av)),
                    Some(ProtectionLevel::Asv) => Ok(value.with_protection(Protection::Asv)),
                    None => Ok(value),
                }
            }).collect::<Result<Vec<_>, String>>()?;
            Ok(Value::list(values))
        }
        Statement::DictDecl(decl) => {
            let mut entries = HashMap::new();
            let mut protection = Protection::Av;
            for entry in &decl.entries {
                if entry.kind == VariableKind::Sasv {
                    return Err("SASV values require an explicit sealed APD operation".to_owned());
                }
                let entry_protection = native_apd_protection(entry.kind);
                let descriptor = DictionaryEntry {
                    value_type: entry.value_type.to_string(),
                    protection: entry_protection,
                    values: Vec::new(),
                    depth: 0,
                };
                let mut values = Vec::with_capacity(entry.reserves.len() + 1);
                for expression in std::iter::once(&entry.value).chain(entry.reserves.iter()) {
                    values.push(dictionary_store(&descriptor, native_apd_value(expression)?.with_protection(entry_protection))?);
                }
                protection = protection.max(entry_protection);
                if entries.insert(DictionaryKey::Text(entry.key.clone()), DictionaryEntry { values, ..descriptor }).is_some() {
                    return Err(format!("duplicate APD dict key `{}`", entry.key));
                }
            }
            Ok(Value::new(Data::Dict(Rc::new(Dictionary { entries, depth: 0 })), protection))
        }
        _ => Err("invalid APD record".to_owned()),
    }
}

fn native_descriptor(descriptor: Descriptor) -> Value {
    Value::list(vec![
        Value::str(DESCRIPTOR_MAGIC),
        Value::new(Data::Int(descriptor.id), Protection::Av),
        Value::new(Data::Int(descriptor.address), Protection::Av),
        Value::str(descriptor.origin.name()),
    ])
}

fn native_int(value: &Value, label: &str) -> Result<i64, String> {
    match value.data {
        Data::Int(value) => Ok(value),
        _ => Err(format!("{label} must be Int")),
    }
}

fn native_net_public(value: &Value, label: &str) -> Result<(), String> {
    if value.effective_protection() != Protection::Av {
        return Err(format!("refusing secret {label} in native network operation"));
    }
    Ok(())
}

fn native_net_port(value: &Value, label: &str) -> Result<u16, String> {
    let port = native_int(value, label)?;
    u16::try_from(port)
        .ok()
        .ok_or_else(|| format!("{label} must be between 0 and 65535"))
}

fn native_hostname() -> String {
    std::env::var("HOSTNAME")
        .or_else(|_| std::env::var("COMPUTERNAME"))
        .ok()
        .filter(|value| !value.trim().is_empty())
        .or_else(|| {
            #[cfg(unix)]
            {
                std::fs::read_to_string("/etc/hostname")
                    .ok()
                    .map(|value| value.trim().to_owned())
                    .filter(|value| !value.is_empty())
            }
            #[cfg(not(unix))]
            {
                None
            }
        })
        .unwrap_or_default()
}

fn native_str(value: &Value, label: &str) -> Result<String, String> {
    match &value.data {
        Data::Str(value) => Ok(value.as_str().to_owned()),
        _ => Err(format!("{label} must be Str")),
    }
}

fn native_bool(value: &Value, label: &str) -> Result<bool, String> {
    match value.data {
        Data::Bool(value) => Ok(value),
        _ => Err(format!("{label} must be Bool")),
    }
}

fn native_pointer_id(table: &RawMemoryTable, value: &Value) -> Result<i64, String> {
    if let Data::List(values) = &value.data {
        if values.len() == 4
            && matches!(&values[0].data, Data::Str(magic) if magic.as_str() == DESCRIPTOR_MAGIC)
        {
            return native_int(&values[1], "raw-memory descriptor ID");
        }
    }
    table.resolve_number(native_int(value, "raw-memory target")?)
}

fn native_string_list(value: &Value, label: &str) -> Result<Vec<String>, String> {
    let Data::List(values) = &value.data else {
        return Err(format!("{label} must be List"));
    };
    values
        .iter()
        .map(|value| native_str(value, label))
        .collect()
}

fn native_process_output(output: apl_windows::ProcessOutput) -> Value {
    Value::list(vec![
        Value::new(Data::Int(output.exit_code), Protection::Av),
        Value::str(output.stdout),
        Value::str(output.stderr),
    ])
}

fn native_process_snapshot(snapshot: apl_windows::ProcessSnapshot) -> Value {
    Value::list(vec![
        Value::new(Data::Bool(snapshot.running), Protection::Av),
        snapshot
            .exit_code
            .map(|code| Value::new(Data::Int(code), Protection::Av))
            .unwrap_or_else(|| Value::none(Protection::Av)),
        Value::str(snapshot.stdout),
        Value::str(snapshot.stderr),
    ])
}

fn native_accelerator_entries(value: &Value) -> Result<Vec<apl_windows::AcceleratorEntry>, String> {
    let Data::List(entries) = &value.data else {
        return Err("windows::create_accelerators entries must be List".to_owned());
    };
    entries
        .iter()
        .map(|entry| {
            let Data::List(parts) = &entry.data else {
                return Err("each accelerator entry must be [key, command, modifiers]".to_owned());
            };
            if parts.len() != 3 {
                return Err("each accelerator entry must be [key, command, modifiers]".to_owned());
            }
            Ok(apl_windows::AcceleratorEntry {
                key: native_int(&parts[0], "accelerator key")?,
                command: native_int(&parts[1], "accelerator command")?,
                modifiers: native_int(&parts[2], "accelerator modifiers")?,
            })
        })
        .collect()
}

fn native_call_arguments(table: &RawMemoryTable, value: &Value) -> Result<Vec<i64>, String> {
    let Data::List(values) = &value.data else {
        return Err("call arguments must be List".to_owned());
    };
    values
        .iter()
        .map(|value| {
            if matches!(value.data, Data::List(_)) {
                let id = native_pointer_id(table, value)?;
                return table.live_descriptor(id).map(|descriptor| descriptor.address);
            }
            native_int(value, "call argument")
        })
        .collect()
}

fn native_windows_call_arguments(
    table: &RawMemoryTable,
    procedure: i64,
    value: &Value,
) -> Result<Vec<i64>, String> {
    let Data::List(values) = &value.data else {
        return Err("windows::call arguments must be List".to_owned());
    };
    let signature = table.abi_signature(procedure)?;
    if values.len() != signature.argument_types.len() {
        return Err(format!(
            "windows::call expected {} arguments, got {}",
            signature.argument_types.len(),
            values.len()
        ));
    }
    values
        .iter()
        .zip(signature.argument_types.iter())
        .map(|(value, abi_type)| {
            if abi_type == "Ptr" {
                if matches!(value.data, Data::Int(0)) {
                    return Ok(0);
                }
                if matches!(value.data, Data::List(_)) {
                    let id = native_pointer_id(table, value)?;
                    return table.live_descriptor(id).map(|descriptor| descriptor.address);
                }
                return Err(
                    "foreign Ptr argument must be a live pointer/handle descriptor or 0".to_owned(),
                );
            }
            native_int(value, "windows::call argument")
        })
        .collect()
}

fn native_signature(value: &Value) -> Result<Option<AbiSignature>, String> {
    if matches!(value.data, Data::None) {
        return Ok(None);
    }
    let Data::List(parts) = &value.data else {
        return Err(
            "memory::load ABI must be NONE or [convention, argument_types, result_type]".to_owned(),
        );
    };
    if parts.len() != 3 {
        return Err(
            "memory::load ABI must contain convention, argument types, and result type".to_owned(),
        );
    }
    Ok(Some(AbiSignature {
        convention: native_str(&parts[0], "ABI convention")?,
        argument_types: native_string_list(&parts[1], "ABI argument types")?,
        result_type: native_str(&parts[2], "ABI result type")?,
    }))
}

fn native_scope_policy(value: &Value) -> Result<ScopePolicy, String> {
    let names = native_string_list(value, "raw-memory scope policy")?;
    Ok(ScopePolicy {
        marked: names.iter().any(|name| name == "marked"),
        collector: names.iter().any(|name| name == "collector"),
        flee: names.iter().any(|name| name == "flee"),
    })
}

fn collect_native_pointer_roots(value: &Value, roots: &mut BTreeSet<i64>) {
    if let Data::Dict(dictionary) = &value.data {
        for entry in dictionary.entries.values() {
            for value in &entry.values { collect_native_pointer_roots(value, roots); }
        }
        return;
    }
    let Data::List(values) = &value.data else {
        return;
    };
    if values.len() == 4
        && matches!(&values[0].data, Data::Str(magic) if magic.as_str() == DESCRIPTOR_MAGIC)
    {
        if let Data::Int(id) = values[1].data {
            roots.insert(id);
        }
    }
    for value in values.iter() {
        collect_native_pointer_roots(value, roots);
    }
}

#[derive(Debug, Clone)]
struct AbsoluteSlot {
    value_type: ValueType,
    protection: Protection,
    initial: Value,
    current: Value,
}

#[derive(Debug)]
struct LoopState {
    limit: i64,
    iterations: i64,
    call_depth: usize,
}

#[derive(Debug)]
struct PickState {
    items: Vec<Value>,
    index: usize,
    call_depth: usize,
}

#[derive(Debug)]
enum Termination {
    Running,
    Stopped,
    Failed { message: String, code: i32 },
    Error(String),
}

#[derive(Debug)]
struct RuntimeInput {
    stdin: VecDeque<String>,
    arguments: BTreeMap<usize, String>,
    named_arguments: BTreeMap<String, String>,
    next_slot: usize,
}

#[derive(Debug)]
enum NativeNetSocket {
    Stream(TcpStream),
    #[cfg(windows)]
    TlsStream(TlsStream<TcpStream>),
    #[cfg(target_os = "linux")]
    TlsStream(StreamOwned<ClientConnection, TcpStream>),
    Listener(TcpListener),
    Datagram(UdpSocket),
}

#[cfg(target_os = "linux")]
fn linux_tls_stream(host: &str, stream: TcpStream) -> Result<StreamOwned<ClientConnection, TcpStream>, String> {
    let mut stream = stream;
    let handshake_timeout = Duration::from_secs(10);
    stream
        .set_read_timeout(Some(handshake_timeout))
        .map_err(|error| format!("TLS handshake timeout setup failed: {error}"))?;
    stream
        .set_write_timeout(Some(handshake_timeout))
        .map_err(|error| format!("TLS handshake timeout setup failed: {error}"))?;
    let mut roots = RootCertStore::empty();
    roots.extend(webpki_roots::TLS_SERVER_ROOTS.iter().cloned());
    let config = ClientConfig::builder()
        .with_root_certificates(roots)
        .with_no_client_auth();
    let server_name = rustls::pki_types::ServerName::try_from(host.to_owned())
        .map_err(|_| format!("invalid TLS server name `{host}`"))?;
    let mut connection = ClientConnection::new(Arc::new(config), server_name)
        .map_err(|error| format!("TLS connector failed: {error}"))?;
    while connection.is_handshaking() {
        connection
            .complete_io(&mut stream)
            .map_err(|error| format!("TLS handshake failed: {error}"))?;
    }
    let _ = stream.set_read_timeout(None);
    let _ = stream.set_write_timeout(None);
    Ok(StreamOwned::new(connection, stream))
}

#[derive(Debug)]
struct NativeNet {
    next_id: i64,
    sockets: HashMap<i64, NativeNetSocket>,
}

impl Default for NativeNet {
    fn default() -> Self {
        Self {
            next_id: 1,
            sockets: HashMap::new(),
        }
    }
}

impl NativeNet {
    fn insert(&mut self, socket: NativeNetSocket) -> Result<i64, String> {
        let id = self.next_id;
        self.next_id = self
            .next_id
            .checked_add(1)
            .ok_or_else(|| "network socket ID counter overflow".to_owned())?;
        self.sockets.insert(id, socket);
        Ok(id)
    }

    fn write_stream(&mut self, id: i64, payload: &[u8]) -> Result<usize, String> {
        match self.sockets.get_mut(&id) {
            Some(NativeNetSocket::Stream(stream)) => stream.write(payload).map_err(|error| error.to_string()),
            #[cfg(windows)]
            Some(NativeNetSocket::TlsStream(stream)) => stream.write(payload).map_err(|error| error.to_string()),
            #[cfg(target_os = "linux")]
            Some(NativeNetSocket::TlsStream(stream)) => stream.write(payload).map_err(|error| error.to_string()),
            Some(NativeNetSocket::Listener(_)) => Err(format!("network ID `{id}` is a listener, not a stream")),
            Some(NativeNetSocket::Datagram(_)) => Err(format!("network ID `{id}` is a datagram socket; use net::udp_send_to")),
            None => Err(format!("unknown network socket ID `{id}`")),
        }
    }

    fn read_stream(&mut self, id: i64, buffer: &mut [u8]) -> Result<usize, std::io::Error> {
        match self.sockets.get_mut(&id) {
            Some(NativeNetSocket::Stream(stream)) => stream.read(buffer),
            #[cfg(windows)]
            Some(NativeNetSocket::TlsStream(stream)) => stream.read(buffer),
            #[cfg(target_os = "linux")]
            Some(NativeNetSocket::TlsStream(stream)) => stream.read(buffer),
            Some(NativeNetSocket::Listener(_)) => Err(std::io::Error::new(
                std::io::ErrorKind::InvalidInput,
                "network ID is a listener, not a stream",
            )),
            Some(NativeNetSocket::Datagram(_)) => Err(std::io::Error::new(
                std::io::ErrorKind::InvalidInput,
                "network ID is a datagram socket; use net::udp_receive_from",
            )),
            None => Err(std::io::Error::new(
                std::io::ErrorKind::NotFound,
                "unknown network socket ID",
            )),
        }
    }

    fn set_timeout(&mut self, id: i64, timeout: Option<std::time::Duration>) -> Result<(), String> {
        match self.sockets.get_mut(&id) {
            Some(NativeNetSocket::Stream(stream)) => {
                stream.set_read_timeout(timeout).map_err(|error| error.to_string())?;
                stream.set_write_timeout(timeout).map_err(|error| error.to_string())?;
            }
            #[cfg(windows)]
            Some(NativeNetSocket::TlsStream(stream)) => {
                stream.get_mut().set_read_timeout(timeout).map_err(|error| error.to_string())?;
                stream.get_mut().set_write_timeout(timeout).map_err(|error| error.to_string())?;
            }
            #[cfg(target_os = "linux")]
            Some(NativeNetSocket::TlsStream(stream)) => {
                stream.get_mut().set_read_timeout(timeout).map_err(|error| error.to_string())?;
                stream.get_mut().set_write_timeout(timeout).map_err(|error| error.to_string())?;
            }
            Some(NativeNetSocket::Listener(_)) => return Err(format!("network ID `{id}` is a listener, not a stream")),
            Some(NativeNetSocket::Datagram(socket)) => {
                socket.set_nonblocking(timeout.is_none()).map_err(|error| error.to_string())?;
                socket.set_read_timeout(timeout).map_err(|error| error.to_string())?;
                socket.set_write_timeout(timeout).map_err(|error| error.to_string())?;
            }
            None => return Err(format!("unknown network socket ID `{id}`")),
        }
        Ok(())
    }

    fn listener_accept(&mut self, id: i64) -> Result<Option<TcpStream>, String> {
        let listener = match self.sockets.get_mut(&id) {
            Some(NativeNetSocket::Listener(listener)) => listener,
            Some(NativeNetSocket::Stream(_)) => {
                return Err(format!("network ID `{id}` is a stream, not a listener"));
            }
            #[cfg(windows)]
            Some(NativeNetSocket::TlsStream(_)) => {
                return Err(format!("network ID `{id}` is a stream, not a listener"));
            }
            #[cfg(target_os = "linux")]
            Some(NativeNetSocket::TlsStream(_)) => {
                return Err(format!("network ID `{id}` is a stream, not a listener"));
            }
            Some(NativeNetSocket::Datagram(_)) => {
                return Err(format!("network ID `{id}` is a datagram socket, not a listener"));
            }
            None => return Err(format!("unknown network listener ID `{id}`")),
        };
        match listener.accept() {
            Ok((stream, _)) => Ok(Some(stream)),
            Err(error) if error.kind() == io::ErrorKind::WouldBlock => Ok(None),
            Err(_) => Ok(None),
        }
    }

    fn send_datagram(&mut self, id: i64, target: &str, port: u16, payload: &[u8]) -> Result<usize, String> {
        let socket = match self.sockets.get_mut(&id) {
            Some(NativeNetSocket::Datagram(socket)) => socket,
            Some(_) => return Err("net::udp_send_to requires a datagram socket".to_owned()),
            None => return Err(format!("unknown network socket ID `{id}`")),
        };
        let Ok(addresses) = (target, port).to_socket_addrs() else {
            return Err("net::udp_send_to could not resolve target".to_owned());
        };
        let Some(address) = addresses.into_iter().next() else {
            return Err("net::udp_send_to target has no addresses".to_owned());
        };
        socket.send_to(payload, address).map_err(|error| error.to_string())
    }

    fn receive_datagram(&mut self, id: i64, buffer: &mut [u8]) -> Result<(usize, SocketAddr), io::Error> {
        match self.sockets.get_mut(&id) {
            Some(NativeNetSocket::Datagram(socket)) => socket.recv_from(buffer),
            Some(_) => Err(io::Error::new(io::ErrorKind::InvalidInput, "net::udp_receive_from requires a datagram socket")),
            None => Err(io::Error::new(io::ErrorKind::NotFound, "unknown network socket ID")),
        }
    }

    fn remove(&mut self, id: i64) -> Option<NativeNetSocket> {
        self.sockets.remove(&id)
    }
}

#[derive(Default)]
struct InputArguments {
    numbered: BTreeMap<usize, String>,
    named: BTreeMap<String, String>,
}

impl RuntimeInput {
    fn new(stdin: Vec<String>, arguments: InputArguments) -> Self {
        Self {
            stdin: stdin.into(),
            arguments: arguments.numbered,
            named_arguments: arguments.named,
            next_slot: 1,
        }
    }

    fn read_named(&mut self, name: &str) -> Option<String> {
        self.named_arguments.remove(name)
    }

    fn read(&mut self) -> Result<(Option<String>, bool, usize), String> {
        let slot = self.next_slot;
        self.next_slot = self
            .next_slot
            .checked_add(1)
            .ok_or_else(|| "input slot counter overflow".to_owned())?;
        if let Some(value) = self.arguments.remove(&slot) {
            return Ok((Some(value), true, slot));
        }
        Ok((self.stdin.pop_front(), false, slot))
    }
}

/// Compatibility parser for users who launch a native executable directly.
/// CLI-launched programs use `APLARGS2` after APL has validated the raw flags;
/// keeping this fallback preserves existing standalone binaries while the
/// process boundary is migrated away from Rust-owned flag policy.
fn parse_numbered_input_arguments(arguments: &[String]) -> Result<InputArguments, String> {
    let mut values = InputArguments::default();
    let mut cursor = 0;

    while cursor < arguments.len() {
        let flag = &arguments[cursor];
        let Some(name) = flag.strip_prefix('-') else {
            return Err(format!(
                "expected an input flag such as `-1` or `-name`, got `{flag}`"
            ));
        };
        let Some(value) = arguments.get(cursor + 1) else {
            return Err(format!("input flag `{flag}` requires a value"));
        };
        if name.chars().all(|ch| ch.is_ascii_digit()) {
            let index = name.parse::<usize>().ok().filter(|index| *index > 0)
                .ok_or_else(|| format!("invalid numbered input flag `{flag}`"))?;
            if values.numbered.insert(index, value.clone()).is_some() {
                return Err(format!("duplicate input flag `-{index}`"));
            }
        } else if name.chars().next().is_some_and(|ch| ch == '_' || ch.is_ascii_alphabetic())
            && name.chars().all(|ch| ch == '_' || ch.is_ascii_alphanumeric()) {
            if values.named.insert(name.to_owned(), value.clone()).is_some() {
                return Err(format!("duplicate input flag `-{name}`"));
            }
        } else {
            return Err(format!("invalid input flag `{flag}`"));
        }
        cursor += 2;
    }

    Ok(values)
}

#[repr(C)]
#[derive(Debug)]
pub struct NativeContext {
    stack: Vec<Value>,
    absolute: HashMap<String, AbsoluteSlot>,
    absolute_undo: Vec<Vec<(String, Option<AbsoluteSlot>)>>,
    lists: HashMap<String, Value>,
    scopes: Vec<HashMap<String, Value>>,
    input: RuntimeInput,
    stdout: String,
    streamed_stdout_len: usize,
    termination: Termination,
    loops: HashMap<i64, Vec<LoopState>>,
    picks: HashMap<i64, Vec<PickState>>,
    call_frames: Vec<(usize, Protection)>,
    finished: bool,
    interactive_input: bool,
    timer: TimerState,
    net: NativeNet,
    raw_memory: RawMemoryTable,
    windows: WindowsHost,
    resources: ResourceBundle,
}

const INTERACTIVE_STDIN_ENV: &str = "APL_INTERACTIVE_STDIN";
const INPUT_ARGUMENTS_FRAME_ENV: &str = "APL_INPUT_ARGUMENTS_FRAME";
const INPUT_ARGUMENTS_FRAME_PROTOCOL: &str = "APLARGS2:";

fn interactive_stdin_requested(value: Option<&OsStr>) -> bool {
    value.is_some_and(|value| value == "1" || value == "true")
}

fn take_argument_field<'a>(payload: &mut &'a str) -> Option<&'a str> {
    let end = payload.find(':')?;
    let field = &payload[..end];
    *payload = &payload[end + 1..];
    Some(field)
}

fn take_argument_count(payload: &mut &str) -> Option<usize> {
    take_argument_field(payload)?.parse().ok()
}

fn take_argument_chars<'a>(payload: &mut &'a str, count: usize) -> Option<&'a str> {
    if count == 0 {
        return Some("");
    }
    let mut byte_end = 0;
    let mut chars = payload.char_indices();
    for _ in 0..count {
        let (offset, ch) = chars.next()?;
        byte_end = offset + ch.len_utf8();
    }
    let value = &payload[..byte_end];
    *payload = &payload[byte_end..];
    Some(value)
}

/// Decode the already-normalized argument transport emitted by the APL/CLI
/// boundary.  This deliberately does not accept flag spelling: grammar and
/// duplicate checks happened in `bootstrap.parse_input_arguments_report`.
fn decode_input_arguments_frame(frame: &str) -> Result<InputArguments, String> {
    let Some(mut payload) = frame.strip_prefix(INPUT_ARGUMENTS_FRAME_PROTOCOL) else {
        return Err("invalid APL input argument frame protocol".to_owned());
    };
    let pair_count = take_argument_count(&mut payload)
        .ok_or_else(|| "invalid APL input argument frame count".to_owned())?;
    let mut values = InputArguments::default();
    enum ArgumentKey {
        Number(usize),
        Name(String),
    }

    for _ in 0..pair_count {
        let kind = take_argument_field(&mut payload)
            .ok_or_else(|| "truncated APL input argument frame kind".to_owned())?;
        let key = match kind {
            "N" => {
                let slot = take_argument_count(&mut payload)
                    .filter(|slot| *slot > 0)
                    .ok_or_else(|| "invalid normalized input slot".to_owned())?;
                ArgumentKey::Number(slot)
            }
            "S" => {
                let name_count = take_argument_count(&mut payload)
                    .ok_or_else(|| "invalid normalized input name length".to_owned())?;
                let name = take_argument_chars(&mut payload, name_count)
                    .ok_or_else(|| "truncated normalized input name".to_owned())?;
                ArgumentKey::Name(name.to_owned())
            }
            _ => return Err("invalid normalized input argument kind".to_owned()),
        };

        let value_count = take_argument_count(&mut payload)
            .ok_or_else(|| "invalid normalized input value length".to_owned())?;
        let value = take_argument_chars(&mut payload, value_count)
            .ok_or_else(|| "truncated normalized input value".to_owned())?;
        match key {
            ArgumentKey::Number(slot) => {
                if values.numbered.insert(slot, value.to_owned()).is_some() {
                    return Err(format!("duplicate normalized input slot `-{slot}`"));
                }
            }
            ArgumentKey::Name(name) => {
                if values.named.insert(name.clone(), value.to_owned()).is_some() {
                    return Err(format!("duplicate normalized input name `-{name}`"));
                }
            }
        }
    }

    if !payload.is_empty() {
        return Err("trailing bytes in APL input argument frame".to_owned());
    }
    Ok(values)
}

impl NativeContext {
    pub fn new(input: Vec<String>) -> Self {
        Self::new_with_arguments(input, InputArguments::default())
    }

    fn new_with_arguments(input: Vec<String>, arguments: InputArguments) -> Self {
        Self::new_with_arguments_and_resources(input, arguments, ResourceBundle::default())
    }

    fn new_with_arguments_and_resources(
        input: Vec<String>,
        arguments: InputArguments,
        resources: ResourceBundle,
    ) -> Self {
        Self {
            stack: Vec::new(),
            absolute: HashMap::new(),
            absolute_undo: vec![Vec::new()],
            lists: HashMap::new(),
            scopes: vec![HashMap::new()],
            input: RuntimeInput::new(input, arguments),
            stdout: String::new(),
            streamed_stdout_len: 0,
            termination: Termination::Running,
            loops: HashMap::new(),
            picks: HashMap::new(),
            call_frames: Vec::new(),
            finished: false,
            interactive_input: false,
            timer: TimerState::default(),
            net: NativeNet::default(),
            raw_memory: RawMemoryTable::new(),
            windows: WindowsHost::default(),
            resources,
        }
    }

    fn raw_memory_roots(&self) -> BTreeSet<i64> {
        let mut roots = BTreeSet::new();
        for value in &self.stack {
            collect_native_pointer_roots(value, &mut roots);
        }
        for slot in self.absolute.values() {
            collect_native_pointer_roots(&slot.current, &mut roots);
        }
        for frame in &self.absolute_undo {
            for (_, previous) in frame {
                if let Some(slot) = previous {
                    collect_native_pointer_roots(&slot.current, &mut roots);
                }
            }
        }
        for value in self.lists.values() {
            collect_native_pointer_roots(value, &mut roots);
        }
        for scope in &self.scopes {
            for value in scope.values() {
                collect_native_pointer_roots(value, &mut roots);
            }
        }
        roots
    }

    pub fn from_stdin() -> io::Result<Self> {
        Self::from_stdin_with_arguments(Vec::new())
    }

    pub fn from_process() -> io::Result<Self> {
        Self::from_process_with_resources(&[])
    }

    pub fn from_process_with_resources(bundle: &[u8]) -> io::Result<Self> {
        let resources = if bundle.is_empty() {
            ResourceBundle::default()
        } else {
            ResourceBundle::from_bytes(bundle)
                .map_err(|message| io::Error::new(io::ErrorKind::InvalidData, message))?
        };
        if let Some(frame) = env::var_os(INPUT_ARGUMENTS_FRAME_ENV) {
            let frame = frame.into_string().map_err(|_| {
                invalid_input_frame("APL input argument frame must contain valid Unicode")
            })?;
            return Self::from_stdin_with_bound_arguments_and_resources(
                decode_input_arguments_frame(&frame), resources,
            );
        }

        let arguments = env::args_os()
            .skip(1)
            .map(|argument| {
                argument.into_string().map_err(|_| {
                    invalid_input_frame("APL input arguments must contain valid Unicode")
                })
            })
            .collect::<io::Result<Vec<_>>>()?;
        Self::from_stdin_with_arguments_and_resources(arguments, resources)
    }

    fn from_stdin_with_bound_arguments_and_resources(
        arguments: Result<InputArguments, String>,
        resources: ResourceBundle,
    ) -> io::Result<Self> {
        let arguments = arguments
            .map_err(|message| io::Error::new(io::ErrorKind::InvalidInput, message))?;
        Self::from_stdin_with_parsed_arguments_and_resources(arguments, resources)
    }

    fn from_stdin_with_arguments(arguments: Vec<String>) -> io::Result<Self> {
        Self::from_stdin_with_arguments_and_resources(arguments, ResourceBundle::default())
    }

    fn from_stdin_with_arguments_and_resources(
        arguments: Vec<String>,
        resources: ResourceBundle,
    ) -> io::Result<Self> {
        let arguments = parse_numbered_input_arguments(&arguments)
            .map_err(|message| io::Error::new(io::ErrorKind::InvalidInput, message))?;
        Self::from_stdin_with_parsed_arguments_and_resources(arguments, resources)
    }

    fn from_stdin_with_parsed_arguments_and_resources(
        arguments: InputArguments,
        resources: ResourceBundle,
    ) -> io::Result<Self> {
        let forced_interactive = interactive_stdin_requested(env::var_os(INTERACTIVE_STDIN_ENV).as_deref());
        if io::stdin().is_terminal() || forced_interactive {
            let mut context = Self::new_with_arguments_and_resources(Vec::new(), arguments, resources);
            context.interactive_input = true;
            return Ok(context);
        }
        let mut source = Vec::new();
        io::stdin().read_to_end(&mut source)?;
        if let Some(values) = decode_input_frame(&source)? {
            return Ok(Self::new_with_arguments_and_resources(values, arguments, resources));
        }
        let source =
            String::from_utf8(source).map_err(|_| invalid_input_frame("APL stdin is not UTF-8"))?;
        Ok(Self::new_with_arguments_and_resources(
            source.lines().map(str::to_owned).collect(),
            arguments,
            resources,
        ))
    }

    fn fail(&mut self, message: impl Into<String>) -> i32 {
        if matches!(self.termination, Termination::Running) {
            self.termination = Termination::Error(message.into());
        }
        -1
    }

    fn pop(&mut self) -> Result<Value, String> {
        self.stack
            .pop()
            .ok_or_else(|| "native operand stack underflow".to_owned())
    }

    fn pop_values(&mut self, count: usize) -> Result<Vec<Value>, String> {
        if self.stack.len() < count {
            return Err("native operand stack underflow".to_owned());
        }
        Ok(self.stack.split_off(self.stack.len() - count))
    }

    fn lookup(&self, name: &str) -> Result<Value, String> {
        for scope in self.scopes.iter().rev() {
            if let Some(value) = scope.get(name) {
                return Ok(value.clone().stored());
            }
        }
        if let Some(slot) = self.absolute.get(name) {
            return Ok(slot.current.clone().stored());
        }
        if let Some(value) = self.lists.get(name) {
            return Ok(value.clone().stored());
        }
        Err(format!("unknown variable `{name}`"))
    }

    fn lookup_borrowed(&self, name: &str) -> Option<&Value> {
        for scope in self.scopes.iter().rev() {
            if let Some(value) = scope.get(name) {
                return Some(value);
            }
        }
        if let Some(slot) = self.absolute.get(name) {
            return Some(&slot.current);
        }
        self.lists.get(name)
    }

    fn vtime_mut(&mut self, name: &str) -> Option<&mut Value> {
        self.scopes
            .iter_mut()
            .rev()
            .find_map(|scope| scope.get_mut(name))
    }

    fn declare_vtime(&mut self, name: String, value: Value) {
        if self.scopes.is_empty() {
            self.push_scope();
        }
        self.scopes.last_mut().unwrap().insert(name, value.stored());
    }

    fn declare_absolute(&mut self, name: String, slot: AbsoluteSlot) {
        let previous = self.absolute.insert(name.clone(), slot);
        self.absolute_undo.last_mut().unwrap().push((name, previous));
    }

    fn push_scope(&mut self) {
        self.scopes.push(HashMap::new());
        self.absolute_undo.push(Vec::new());
    }

    fn pop_scope(&mut self) -> Result<(), String> {
        if self.scopes.len() <= 1 {
            return Err("native scope stack underflow".to_owned());
        }
        self.scopes.pop();
        for (name, previous) in self.absolute_undo.pop().unwrap().into_iter().rev() {
            if let Some(slot) = previous {
                self.absolute.insert(name, slot);
            } else {
                self.absolute.remove(&name);
            }
        }
        Ok(())
    }

    fn truncate_scopes(&mut self, depth: usize) -> Result<(), String> {
        if depth == 0 || depth > self.scopes.len() {
            return Err("native scope stack underflow".to_owned());
        }
        while self.scopes.len() > depth {
            self.pop_scope()?;
        }
        Ok(())
    }

    fn assign_existing(&mut self, name: &str, value: Value) -> Result<(), String> {
        if let Some(target) = self.vtime_mut(name) {
            *target = value.stored();
            return Ok(());
        }
        let Some(slot) = self.absolute.get_mut(name) else {
            return Err(format!("unknown variable `{name}`"));
        };
        if value.effective_protection() > slot.protection {
            return Err(format!("refusing to downgrade protection of `{name}`"));
        }
        slot.current = if value.matches_type(slot.value_type) || matches!(value.data, Data::None) {
            value.with_protection(slot.protection).stored()
        } else {
            Value::none(slot.protection)
        };
        Ok(())
    }

    fn mutate_list(&mut self, name: &str) -> Result<&mut Value, String> {
        if self
            .scopes
            .iter()
            .rev()
            .any(|scope| scope.contains_key(name))
        {
            return self
                .vtime_mut(name)
                .ok_or_else(|| format!("unknown list `{name}`"));
        }
        self.lists
            .get_mut(name)
            .ok_or_else(|| format!("unknown list `{name}`"))
    }
}

#[derive(Debug, Default)]
struct TimerState {
    accumulated: Duration,
    started_at: Option<Instant>,
}

impl TimerState {
    fn start(&mut self) -> Result<(), String> {
        if self.started_at.is_some() {
            return Err("timer is already running".to_owned());
        }
        self.started_at = Some(Instant::now());
        Ok(())
    }

    fn stop(&mut self) -> Result<(), String> {
        let Some(started_at) = self.started_at.take() else {
            return Err("timer is not running".to_owned());
        };
        self.accumulated = self
            .accumulated
            .checked_add(started_at.elapsed())
            .ok_or_else(|| "timer duration overflow".to_owned())?;
        Ok(())
    }

    fn elapsed(&self) -> Result<Duration, String> {
        match self.started_at {
            Some(started_at) => self
                .accumulated
                .checked_add(started_at.elapsed())
                .ok_or_else(|| "timer duration overflow".to_owned()),
            None => Ok(self.accumulated),
        }
    }
}

#[repr(C)]
pub struct AbiRecord {
    kind: u64,
    length: u64,
}

unsafe fn record_bytes<'a>(record: *const AbiRecord) -> Result<&'a [u8], String> {
    if record.is_null() {
        return Err("null ABI record".to_owned());
    }
    let length = (*record).length as usize;
    let payload = record.cast::<u8>().add(16);
    Ok(slice::from_raw_parts(payload, length))
}

unsafe fn record_name_view<'a>(record: *const AbiRecord) -> Result<&'a str, String> {
    if record.is_null() || (*record).kind != 0 {
        return Err("invalid ABI name record".to_owned());
    }
    std::str::from_utf8(record_bytes(record)?)
        .map_err(|_| "ABI name is not UTF-8".to_owned())
}

unsafe fn record_name(record: *const AbiRecord) -> Result<String, String> {
    record_name_view(record).map(str::to_owned)
}

unsafe fn record_value(record: *const AbiRecord) -> Result<Value, String> {
    if record.is_null() {
        return Err("null ABI constant record".to_owned());
    }
    let bytes = record_bytes(record)?;
    let data = match (*record).kind {
        1 if bytes.len() == 8 => Data::Int(i64::from_le_bytes(bytes.try_into().unwrap())),
        2 if bytes.len() == 8 => Data::Float(f64::from_le_bytes(bytes.try_into().unwrap())),
        3 => {
            let value = String::from_utf8(bytes.to_vec())
                .map_err(|_| "ABI string is not UTF-8".to_owned())?;
            Data::Str(Rc::new(RuntimeString::new(value)))
        }
        4 if bytes.len() == 8 => Data::Bool(u64::from_le_bytes(bytes.try_into().unwrap()) != 0),
        kind => return Err(format!("invalid ABI constant kind `{kind}`")),
    };
    Ok(Value::new(data, Protection::Av))
}

unsafe fn target_name(
    targets: *const *const AbiRecord,
    index: usize,
) -> Result<Option<String>, String> {
    if targets.is_null() {
        return Ok(None);
    }
    let record = ptr::read(targets.add(index));
    if record.is_null() {
        Ok(None)
    } else {
        record_name(record).map(Some)
    }
}

unsafe fn context<'a>(context: *mut NativeContext) -> Result<&'a mut NativeContext, String> {
    context
        .as_mut()
        .ok_or_else(|| "null native runtime context".to_owned())
}

unsafe fn operation(
    context_ptr: *mut NativeContext,
    body: impl FnOnce(&mut NativeContext) -> Result<(), String>,
) -> i32 {
    let context = match context(context_ptr) {
        Ok(context) => context,
        Err(_) => return -1,
    };
    if !matches!(context.termination, Termination::Running) {
        return -1;
    }
    match body(context) {
        Ok(()) => 0,
        Err(error) => context.fail(error),
    }
}

fn eval_unary(operator: i64, value: Value) -> Result<Value, String> {
    let protection = value.effective_protection();
    let data = match (operator, value.data) {
        (2, Data::Int(n)) => Data::FromEnd(n),
        (_, Data::None) => Data::None,
        (0, Data::Int(value)) => Data::Int(
            value
                .checked_neg()
                .ok_or_else(|| "integer overflow in negate".to_owned())?,
        ),
        (0, Data::Float(value)) => Data::Float(-value),
        (1, Data::Bool(value)) => Data::Bool(!value),
        _ => return Err("invalid unary operands".to_owned()),
    };
    Ok(Value::new(data, protection))
}

fn eval_binary(operator: i64, left: Value, right: Value) -> Result<Value, String> {
    let protection = left.effective_protection().max(right.effective_protection());
    let data = match operator {
        0 => Data::Bool(left.data == right.data),
        1 => Data::Bool(left.data != right.data),
        2..=5 => match (left.data, right.data) {
            (Data::Int(left), Data::Int(right)) => Data::Bool(match operator {
                2 => left > right,
                3 => left < right,
                4 => left >= right,
                _ => left <= right,
            }),
            (Data::Float(left), Data::Float(right)) => Data::Bool(match operator {
                2 => left > right,
                3 => left < right,
                4 => left >= right,
                _ => left <= right,
            }),
            _ => return Err("invalid ordering operands".to_owned()),
        },
        6 => match (left.data, right.data) {
            (Data::Bool(left), Data::Bool(right)) => Data::Bool(left && right),
            _ => return Err("invalid and operands".to_owned()),
        },
        7 => match (left.data, right.data) {
            (Data::Bool(left), Data::Bool(right)) => Data::Bool(left || right),
            _ => return Err("invalid or operands".to_owned()),
        },
        8 => {
            match (left.data, right.data) {
                (Data::Int(left), Data::Int(right)) => Data::Int(
                    left.checked_add(right)
                        .ok_or_else(|| "integer overflow in add".to_owned())?,
                ),
                (Data::Float(left), Data::Float(right)) => Data::Float(left + right),
                (Data::Int(left), Data::Float(right)) => Data::Float(left as f64 + right),
                (Data::Float(left), Data::Int(right)) => Data::Float(left + right as f64),
                (Data::Str(left), Data::Str(right)) => Data::Str(Rc::new(RuntimeString::new(
                    format!("{}{}", left.as_str(), right.as_str()),
                ))),
                _ => return Err("invalid add operands".to_owned()),
            }
        }
        9 => arithmetic(left.data, right.data, "sub", i64::checked_sub, |a, b| a - b)?,
        10 => arithmetic(left.data, right.data, "mul", i64::checked_mul, |a, b| a * b)?,
        11 => match (left.data, right.data) {
            (Data::Int(_), Data::Int(0)) => return Err("division by zero".to_owned()),
            (Data::Int(left), Data::Int(right)) => Data::Int(
                left.checked_div(right)
                    .ok_or_else(|| "integer overflow in div".to_owned())?,
            ),
            (Data::Float(left), Data::Float(right)) => Data::Float(left / right),
            (Data::Int(left), Data::Float(right)) => Data::Float(left as f64 / right),
            (Data::Float(left), Data::Int(right)) => Data::Float(left / right as f64),
            _ => return Err("invalid div operands".to_owned()),
        },
        12 => match (left.data, right.data) {
            (Data::Int(base), Data::Int(exponent)) if exponent >= 0 => u32::try_from(exponent)
                .ok()
                .and_then(|exponent| base.checked_pow(exponent))
                .map(Data::Int)
                .unwrap_or(Data::None),
            (Data::Float(base), Data::Int(exponent)) if exponent >= 0 => i32::try_from(exponent)
                .ok()
                .map(|exponent| Data::Float(base.powi(exponent)))
                .unwrap_or(Data::None),
            (Data::Int(base), Data::Float(exponent)) => real_power(base as f64, exponent)
                .map(Data::Float)
                .unwrap_or(Data::None),
            (Data::Float(base), Data::Float(exponent)) => real_power(base, exponent)
                .map(Data::Float)
                .unwrap_or(Data::None),
            _ => Data::None,
        },
        13 => match (left.data, right.data) {
            (Data::Int(_), Data::Int(0)) => return Err("remainder by zero".to_owned()),
            (Data::Int(left), Data::Int(right)) => Data::Int(
                left.checked_rem(right)
                    .ok_or_else(|| "integer overflow in rem".to_owned())?,
            ),
            (Data::Float(left), Data::Float(right)) => Data::Float(left % right),
            (Data::Int(left), Data::Float(right)) => Data::Float(left as f64 % right),
            (Data::Float(left), Data::Int(right)) => Data::Float(left % right as f64),
            _ => return Err("invalid rem operands".to_owned()),
        },
        _ => return Err(format!("invalid binary operator id `{operator}`")),
    };
    Ok(Value::new(data, protection))
}

fn arithmetic(
    left: Data,
    right: Data,
    name: &str,
    integer: fn(i64, i64) -> Option<i64>,
    float: fn(f64, f64) -> f64,
) -> Result<Data, String> {
    match (left, right) {
        (Data::Int(left), Data::Int(right)) => integer(left, right)
            .map(Data::Int)
            .ok_or_else(|| format!("integer overflow in {name}")),
        (Data::Float(left), Data::Float(right)) => Ok(Data::Float(float(left, right))),
        (Data::Int(left), Data::Float(right)) => Ok(Data::Float(float(left as f64, right))),
        (Data::Float(left), Data::Int(right)) => Ok(Data::Float(float(left, right as f64))),
        _ => Err(format!("invalid {name} operands")),
    }
}

/// APL keeps Float powers real. A complex result appears as NaN in `powf` and
/// becomes NONE; infinity remains a Float like it does in other Float ops.
fn real_power(base: f64, exponent: f64) -> Option<f64> {
    let result = base.powf(exponent);
    (!result.is_nan()).then_some(result)
}

fn resolve_index(length: usize, index: i64) -> Option<usize> {
    usize::try_from(index).ok().filter(|index| *index < length)
}

fn resolve_value_index(length: usize, index: &Value) -> Option<usize> {
    match index.data {
        Data::Int(n) => resolve_index(length, n),
        Data::FromEnd(n) => length.checked_sub(usize::try_from(n).ok()?).filter(|i| *i < length),
        _ => None,
    }
}

fn replace_list_value(list: &mut Value, index: Value, value: Value) -> bool {
    let Data::List(values) = &mut list.data else {
        return false;
    };
    let Some(position) = resolve_value_index(values.len(), &index) else {
        return false;
    };
    let protection = value.protection.max(index.protection);
    let replacement = value.with_protection(protection);
    let stays_public = list.protection == Protection::Av
        && replacement.effective_protection() == Protection::Av;
    Rc::make_mut(values)[position] = replacement;
    if !stays_public {
        list.refresh_list_protection();
    }
    true
}

fn eval_index(target: Value, index: Value) -> Value {
    let protection = target.protection.max(index.protection);
    let data = match target.data {
        Data::Dict(dictionary) => {
            let index_protection = index.effective_protection();
            return dictionary_key(&index).ok().and_then(|key| dictionary.entries.get(&key))
                .map(|entry| dictionary.depth.checked_add(entry.depth).and_then(|depth| entry.values.get(depth)).cloned()
                    .unwrap_or_else(|| Value::none(entry.protection))
                    .with_protection(index_protection.max(entry.protection)))
                .unwrap_or_else(|| Value::none(protection));
        }
        Data::List(values) => {
            return resolve_value_index(values.len(), &index)
                .and_then(|index| values.get(index).cloned())
                .map(|value| {
                    // Public lists cannot contain a secret element without
                    // their aggregate label being raised, so avoid the
                    // per-element taint walk on this hot path. Mixed lists
                    // still use the selected value's effective protection.
                    if target.protection == Protection::Av && index.protection == Protection::Av {
                        return value;
                    }
                    let selected_protection = value.effective_protection().max(index.effective_protection());
                    value.with_protection(selected_protection)
                })
                .unwrap_or_else(|| Value::none(protection));
        }
        Data::Str(value) => resolve_value_index(value.chars.len(), &index)
            .and_then(|index| value.chars.get(index).copied())
            .map(|value| Data::Str(Rc::new(RuntimeString::new(value.to_string())))),
        Data::Bytes(value) => resolve_value_index(value.len(), &index)
            .and_then(|index| value.get(index).copied())
            .map(|value| Data::Int(i64::from(value))),
        _ => None,
    };
    data.map(|data| Value::new(data, protection))
        .unwrap_or_else(|| Value::none(protection))
}

fn slice_indices(length: usize, start: Option<i64>, end: Option<i64>, step: i64) -> Vec<usize> {
    let length = length as i64;
    let normalize = |value: i64| if value < 0 { length + value } else { value };
    let mut output = Vec::new();
    if step > 0 {
        let mut index = normalize(start.unwrap_or(0)).clamp(0, length);
        let end = normalize(end.unwrap_or(length)).clamp(0, length);
        while index < end {
            output.push(index as usize);
            let Some(next) = index.checked_add(step) else { break; };
            index = next;
        }
    } else if length > 0 {
        let mut index = start
            .map(normalize)
            .unwrap_or(length - 1)
            .clamp(-1, length - 1);
        let end = end.map(normalize).unwrap_or(-1).clamp(-1, length - 1);
        while index > end {
            output.push(index as usize);
            let Some(next) = index.checked_add(step) else { break; };
            index = next;
        }
    }
    output
}

fn eval_slice(target: Value, start: Value, end: Value, step: Value) -> Value {
    let protection = target
        .protection
        .max(start.protection)
        .max(end.protection)
        .max(step.protection);
    let length = match &target.data {
        Data::List(values) => values.len(),
        Data::Str(value) => value.chars.len(),
        Data::Bytes(value) => value.len(),
        _ => return Value::none(protection),
    };
    let optional = |value: Value| match value.data {
        Data::Int(value) if value >= 0 => Some(Some(value)),
        Data::FromEnd(0) => Some(Some(length as i64)),
        Data::FromEnd(value) if value > 0 => Some(Some(-value)),
        Data::None => Some(None),
        _ => None,
    };
    let step = match step.data {
        Data::None => Some(None),
        Data::Int(value) => Some(Some(value)),
        _ => None,
    };
    let (Some(start), Some(end), Some(step)) = (optional(start), optional(end), step)
    else {
        return Value::none(protection);
    };
    let step = step.unwrap_or(1);
    if step == 0 {
        return Value::none(protection);
    }
    let data = match target.data {
        Data::Str(value) => Data::Str(Rc::new(RuntimeString::new(
            slice_indices(value.chars.len(), start, end, step)
                .into_iter()
                .map(|index| value.chars[index])
                .collect(),
        ))),
        Data::Bytes(value) => Data::Bytes(
            slice_indices(value.len(), start, end, step)
                .into_iter()
                .map(|index| value[index])
                .collect(),
        ),
        Data::List(values) => Data::List(Rc::new(
            slice_indices(values.len(), start, end, step)
                .into_iter()
                .map(|index| values[index].clone())
                .collect(),
        )),
        _ => return Value::none(protection),
    };
    Value::new(data, protection)
}

#[no_mangle]
pub unsafe extern "C" fn apl_rt_push_const(
    context: *mut NativeContext,
    record: *const AbiRecord,
) -> i32 {
    operation(context, |context| {
        context.stack.push(record_value(record)?);
        Ok(())
    })
}

#[no_mangle]
pub unsafe extern "C" fn apl_rt_push_none(context: *mut NativeContext) -> i32 {
    operation(context, |context| {
        context.stack.push(Value::none(Protection::Av));
        Ok(())
    })
}

fn read_input(context: &mut NativeContext, protection: Protection) -> Result<(), String> {
    let (mut input, from_argument, slot) = context.input.read()?;
    if from_argument && protection != Protection::Av {
        return Err(format!(
            "secret input cannot be supplied by process argument `-{slot}`"
        ));
    }
    if input.is_none() && context.interactive_input {
        let mut line = String::new();
        if io::stdin()
            .read_line(&mut line)
            .map_err(|error| format!("failed to read stdin: {error}"))?
            > 0
        {
            input = Some(line.trim_end_matches(['\r', '\n']).to_owned());
        }
    }
    let mut value = input
        .map(Value::str)
        .unwrap_or_else(|| Value::none(protection))
        .with_protection(protection);
    value.direct_input = true;
    context.stack.push(value);
    Ok(())
}

fn flush_interactive_output(context: &mut NativeContext) -> Result<(), String> {
    if !context.interactive_input {
        return Ok(());
    }

    let mut stdout = io::stdout();
    write_pending_stdout(context, &mut stdout)
        .map_err(|error| format!("failed to write stdout: {error}"))?;
    Ok(())
}

fn write_pending_stdout(context: &mut NativeContext, writer: &mut impl Write) -> io::Result<()> {
    writer.write_all(context.stdout[context.streamed_stdout_len..].as_bytes())?;
    writer.flush()?;
    context.streamed_stdout_len = context.stdout.len();
    Ok(())
}

#[no_mangle]
pub unsafe extern "C" fn apl_rt_input(context: *mut NativeContext) -> i32 {
    operation(context, |context| read_input(context, Protection::Av))
}

#[no_mangle]
pub unsafe extern "C" fn apl_rt_named_input(context: *mut NativeContext, name: *const AbiRecord) -> i32 {
    operation(context, |context| {
        let name = record_name(name)?;
        let mut value = context.input.read_named(&name)
            .map(Value::str)
            .unwrap_or_else(|| Value::none(Protection::Av));
        value.direct_input = true;
        context.stack.push(value);
        Ok(())
    })
}

#[no_mangle]
pub unsafe extern "C" fn apl_rt_secret_input(context: *mut NativeContext) -> i32 {
    operation(context, |context| read_input(context, Protection::Asv))
}

#[no_mangle]
pub unsafe extern "C" fn apl_rt_load(context: *mut NativeContext, name: *const AbiRecord) -> i32 {
    operation(context, |context| {
        let name = record_name(name)?;
        context.stack.push(context.lookup(&name)?);
        Ok(())
    })
}

#[no_mangle]
pub unsafe extern "C" fn apl_rt_unary(context: *mut NativeContext, operator: i64) -> i32 {
    operation(context, |context| {
        let value = context.pop()?;
        context.stack.push(eval_unary(operator, value)?);
        Ok(())
    })
}

#[no_mangle]
pub unsafe extern "C" fn apl_rt_binary(context: *mut NativeContext, operator: i64) -> i32 {
    operation(context, |context| {
        let right = context.pop()?;
        let left = context.pop()?;
        context.stack.push(eval_binary(operator, left, right)?);
        Ok(())
    })
}

#[no_mangle]
pub unsafe extern "C" fn apl_rt_binary_const(
    context: *mut NativeContext,
    record: *const AbiRecord,
    operator: i64,
) -> i32 {
    operation(context, |context| {
        let right = record_value(record)?;
        let left = context.pop()?;
        context.stack.push(eval_binary(operator, left, right)?);
        Ok(())
    })
}

#[no_mangle]
pub unsafe extern "C" fn apl_rt_binary_load_const(
    context: *mut NativeContext,
    name: *const AbiRecord,
    record: *const AbiRecord,
    operator: i64,
) -> i32 {
    operation(context, |context| {
        let name = record_name(name)?;
        let left = context.lookup(&name)?;
        let right = record_value(record)?;
        context.stack.push(eval_binary(operator, left, right)?);
        Ok(())
    })
}

#[no_mangle]
pub unsafe extern "C" fn apl_rt_binary_load(
    context: *mut NativeContext,
    left_name: *const AbiRecord,
    right_name: *const AbiRecord,
    operator: i64,
) -> i32 {
    operation(context, |context| {
        let left_name = record_name(left_name)?;
        let right_name = record_name(right_name)?;
        let left = context.lookup(&left_name)?;
        let right = context.lookup(&right_name)?;
        context.stack.push(eval_binary(operator, left, right)?);
        Ok(())
    })
}

unsafe fn builtin(
    context_ptr: *mut NativeContext,
    arity: usize,
    body: impl FnOnce(&mut NativeContext, Vec<Value>) -> Result<Value, String>,
) -> i32 {
    operation(context_ptr, |context| {
        let args = context.pop_values(arity)?;
        let result = body(context, args)?;
        context.stack.push(result);
        Ok(())
    })
}

#[no_mangle]
pub unsafe extern "C" fn apl_rt_builtin_windows_available(
    context: *mut NativeContext,
    _targets: *const *const AbiRecord,
) -> i32 {
    builtin(context, 0, |context, _| {
        Ok(Value::new(
            Data::Bool(context.windows.available()),
            Protection::Av,
        ))
    })
}

#[no_mangle]
pub unsafe extern "C" fn apl_rt_builtin_sys_cwd(
    context: *mut NativeContext,
    _targets: *const *const AbiRecord,
) -> i32 {
    builtin(context, 0, |_, _| {
        let path = env::current_dir()
            .map_err(|error| format!("sys::cwd failed: {error}"))?
            .to_string_lossy()
            .into_owned();
        Ok(Value::str(path))
    })
}

#[no_mangle]
pub unsafe extern "C" fn apl_rt_builtin_sys_env(
    context: *mut NativeContext,
    _targets: *const *const AbiRecord,
) -> i32 {
    builtin(context, 1, |_, args| {
        if args[0].protection != Protection::Av {
            return Err("refusing secret environment variable name".to_owned());
        }
        let name = native_str(&args[0], "sys::env name")?;
        Ok(env::var(name)
            .map(Value::str)
            .unwrap_or_else(|_| Value::none(Protection::Av)))
    })
}

#[no_mangle]
pub unsafe extern "C" fn apl_rt_builtin_sys_os(
    context: *mut NativeContext,
    _targets: *const *const AbiRecord,
) -> i32 {
    builtin(context, 0, |_, _| Ok(Value::str(env::consts::OS.to_owned())))
}

#[no_mangle]
pub unsafe extern "C" fn apl_rt_builtin_sys_arch(
    context: *mut NativeContext,
    _targets: *const *const AbiRecord,
) -> i32 {
    builtin(context, 0, |_, _| Ok(Value::str(env::consts::ARCH.to_owned())))
}

#[no_mangle]
pub unsafe extern "C" fn apl_rt_builtin_sys_cpu_count(
    context: *mut NativeContext,
    _targets: *const *const AbiRecord,
) -> i32 {
    builtin(context, 0, |_, _| {
        let count = std::thread::available_parallelism()
            .map(|value| value.get() as i64)
            .unwrap_or(1);
        Ok(Value::new(Data::Int(count), Protection::Av))
    })
}

#[no_mangle]
pub unsafe extern "C" fn apl_rt_builtin_sys_pid(
    context: *mut NativeContext,
    _targets: *const *const AbiRecord,
) -> i32 {
    builtin(context, 0, |_, _| {
        Ok(Value::new(Data::Int(std::process::id() as i64), Protection::Av))
    })
}

#[no_mangle]
pub unsafe extern "C" fn apl_rt_builtin_sys_hostname(
    context: *mut NativeContext,
    _targets: *const *const AbiRecord,
) -> i32 {
    builtin(context, 0, |_, _| Ok(Value::str(native_hostname())))
}

#[no_mangle]
pub unsafe extern "C" fn apl_rt_builtin_sys_executable(
    context: *mut NativeContext,
    _targets: *const *const AbiRecord,
) -> i32 {
    builtin(context, 0, |_, _| {
        let path = std::env::current_exe()
            .map_err(|error| format!("sys::executable failed: {error}"))?
            .to_string_lossy()
            .into_owned();
        Ok(Value::str(path))
    })
}

#[no_mangle]
pub unsafe extern "C" fn apl_rt_builtin_sys_temp_dir(
    context: *mut NativeContext,
    _targets: *const *const AbiRecord,
) -> i32 {
    builtin(context, 0, |_, _| {
        Ok(Value::str(std::env::temp_dir().to_string_lossy().into_owned()))
    })
}

#[no_mangle]
pub unsafe extern "C" fn apl_rt_builtin_sys_path_separator(
    context: *mut NativeContext,
    _targets: *const *const AbiRecord,
) -> i32 {
    builtin(context, 0, |_, _| {
        Ok(Value::str(std::path::MAIN_SEPARATOR.to_string()))
    })
}

#[no_mangle]
pub unsafe extern "C" fn apl_rt_builtin_windows_load_library(
    context: *mut NativeContext,
    _targets: *const *const AbiRecord,
) -> i32 {
    builtin(context, 1, |context, args| {
        let name = native_str(&args[0], "windows::load_library name")?;
        Ok(Value::new(
            Data::Int(context.windows.load_library(&name)?),
            Protection::Av,
        ))
    })
}

#[no_mangle]
pub unsafe extern "C" fn apl_rt_builtin_windows_get_procedure(
    context: *mut NativeContext,
    _targets: *const *const AbiRecord,
) -> i32 {
    builtin(context, 4, |context, args| {
        let library = native_int(&args[0], "windows::get_procedure library")?;
        let name = native_str(&args[1], "windows::get_procedure name")?;
        let argument_types = native_string_list(&args[2], "windows::get_procedure argument types")?;
        let result_type = native_str(&args[3], "windows::get_procedure result type")?;
        let address = context.windows.procedure_address(library, &name)?;
        let descriptor = context.raw_memory.load(
            address,
            1,
            "rx",
            Some(AbiSignature {
                convention: if cfg!(windows) {
                    "win64".to_owned()
                } else {
                    "sysv64".to_owned()
                },
                argument_types,
                result_type,
            }),
        )?;
        context.windows.attach_procedure(library, descriptor.id)?;
        Ok(native_descriptor(descriptor))
    })
}

#[no_mangle]
pub unsafe extern "C" fn apl_rt_builtin_windows_create_callback(
    context: *mut NativeContext,
    _targets: *const *const AbiRecord,
) -> i32 {
    builtin(context, 2, |context, args| {
        let kind = native_str(&args[0], "windows::create_callback kind")?;
        let result = native_int(&args[1], "windows::create_callback result")?;
        let registration = context.windows.create_callback(&kind, result)?;
        let descriptor = match context.raw_memory.register_runtime(
            registration.address,
            1,
            "rx",
            Some(AbiSignature {
                convention: "win64".to_owned(),
                argument_types: registration.argument_types,
                result_type: registration.result_type,
            }),
        ) {
            Ok(descriptor) => descriptor,
            Err(error) => {
                context.windows.discard_callback(registration.identity);
                return Err(error);
            }
        };
        if let Err(error) = context
            .windows
            .attach_callback(registration.identity, descriptor.id)
        {
            let _ = context.raw_memory.release_runtime(descriptor.id);
            context.windows.discard_callback(registration.identity);
            return Err(error);
        }
        Ok(native_descriptor(descriptor))
    })
}

#[no_mangle]
pub unsafe extern "C" fn apl_rt_builtin_windows_next_callback(
    context: *mut NativeContext,
    _targets: *const *const AbiRecord,
) -> i32 {
    builtin(context, 1, |context, args| {
        let id = native_pointer_id(&context.raw_memory, &args[0])?;
        if context.raw_memory.state(id)? != RawMemoryState::Live {
            return Err(format!("Windows callback pointer `{id}` is not live"));
        }
        Ok(match context.windows.next_callback(id)? {
            Some(arguments) => Value::list(
                arguments
                    .into_iter()
                    .map(|value| Value::new(Data::Int(value), Protection::Av))
                    .collect(),
            ),
            None => Value::none(Protection::Av),
        })
    })
}

#[no_mangle]
pub unsafe extern "C" fn apl_rt_builtin_windows_destroy_callback(
    context: *mut NativeContext,
    _targets: *const *const AbiRecord,
) -> i32 {
    builtin(context, 1, |context, args| {
        let id = native_pointer_id(&context.raw_memory, &args[0])?;
        context.windows.callback_identity(id)?;
        context.raw_memory.release_runtime(id)?;
        Ok(Value::new(
            Data::Bool(context.windows.destroy_callback(id)?),
            Protection::Av,
        ))
    })
}

#[no_mangle]
pub unsafe extern "C" fn apl_rt_builtin_windows_call(
    context: *mut NativeContext,
    _targets: *const *const AbiRecord,
) -> i32 {
    builtin(context, 2, |context, args| {
        if args[0].protection != Protection::Av || args[1].protection != Protection::Av {
            return Err("refusing secret foreign-function call".to_owned());
        }
        let id = native_pointer_id(&context.raw_memory, &args[0])?;
        let result_type = context.raw_memory.abi_signature(id)?.result_type.clone();
        let call_args = native_windows_call_arguments(&context.raw_memory, id, &args[1])?;
        let value = context.raw_memory.call(id, &call_args)?;
        if result_type == "Ptr" && value != 0 {
            return Ok(native_descriptor(
                context.raw_memory.register_runtime_handle(value)?,
            ));
        }
        Ok(Value::new(Data::Int(value), Protection::Av))
    })
}

#[no_mangle]
pub unsafe extern "C" fn apl_rt_builtin_windows_retire_handle(
    context: *mut NativeContext,
    _targets: *const *const AbiRecord,
) -> i32 {
    builtin(context, 1, |context, args| {
        let id = native_pointer_id(&context.raw_memory, &args[0])?;
        context.raw_memory.release_runtime_handle(id)?;
        Ok(Value::new(Data::Bool(true), Protection::Av))
    })
}

#[no_mangle]
pub unsafe extern "C" fn apl_rt_builtin_windows_adopt_handle(
    context: *mut NativeContext,
    _targets: *const *const AbiRecord,
) -> i32 {
    builtin(context, 1, |context, args| {
        if args[0].protection != Protection::Av {
            return Err("refusing secret Windows handle adoption".to_owned());
        }
        let raw = native_int(&args[0], "windows::adopt_handle value")?;
        Ok(native_descriptor(
            context.raw_memory.register_runtime_handle(raw)?,
        ))
    })
}

#[no_mangle]
pub unsafe extern "C" fn apl_rt_builtin_windows_close_library(
    context: *mut NativeContext,
    _targets: *const *const AbiRecord,
) -> i32 {
    builtin(context, 1, |context, args| {
        let library = native_int(&args[0], "windows::close_library library")?;
        for pointer in context.windows.close_library(library)? {
            if context.raw_memory.state(pointer)? == RawMemoryState::Live {
                context.raw_memory.mark(pointer)?;
            }
        }
        Ok(Value::new(Data::Bool(true), Protection::Av))
    })
}

#[no_mangle]
pub unsafe extern "C" fn apl_rt_builtin_windows_last_error(
    context: *mut NativeContext,
    _targets: *const *const AbiRecord,
) -> i32 {
    builtin(context, 0, |_context, _| {
        Ok(Value::new(
            Data::Int(apl_windows::last_error()),
            Protection::Av,
        ))
    })
}

#[no_mangle]
pub unsafe extern "C" fn apl_rt_builtin_windows_utf16(
    context: *mut NativeContext,
    _targets: *const *const AbiRecord,
) -> i32 {
    builtin(context, 1, |_context, args| {
        let value = native_str(&args[0], "windows::utf16 value")?;
        Ok(Value::new(
            Data::Bytes(apl_windows::utf16_bytes(&value)),
            args[0].protection,
        ))
    })
}

#[no_mangle]
pub unsafe extern "C" fn apl_rt_builtin_windows_message_box(
    context: *mut NativeContext,
    _targets: *const *const AbiRecord,
) -> i32 {
    builtin(context, 3, |_context, args| {
        let text = native_str(&args[0], "windows::message_box text")?;
        let caption = native_str(&args[1], "windows::message_box caption")?;
        let kind = native_int(&args[2], "windows::message_box kind")?;
        Ok(Value::new(
            Data::Int(apl_windows::message_box(&text, &caption, kind)?),
            Protection::Av,
        ))
    })
}

#[no_mangle]
pub unsafe extern "C" fn apl_rt_builtin_windows_create_window(
    context: *mut NativeContext,
    _targets: *const *const AbiRecord,
) -> i32 {
    builtin(context, 3, |context, args| {
        let title = native_str(&args[0], "windows::create_window title")?;
        let width = native_int(&args[1], "windows::create_window width")?;
        let height = native_int(&args[2], "windows::create_window height")?;
        Ok(Value::new(
            Data::Int(context.windows.create_window(&title, width, height)?),
            Protection::Av,
        ))
    })
}

#[no_mangle]
pub unsafe extern "C" fn apl_rt_builtin_windows_create_window_configured(
    context: *mut NativeContext,
    _targets: *const *const AbiRecord,
) -> i32 {
    builtin(context, 7, |context, args| {
        let title = native_str(&args[0], "windows::create_window_configured title")?;
        Ok(Value::new(
            Data::Int(context.windows.create_window_configured(
                &title,
                native_int(&args[1], "windows::create_window_configured width")?,
                native_int(&args[2], "windows::create_window_configured height")?,
                native_int(&args[3], "windows::create_window_configured x")?,
                native_int(&args[4], "windows::create_window_configured y")?,
                native_int(&args[5], "windows::create_window_configured style")?,
                native_int(&args[6], "windows::create_window_configured extended_style")?,
            )?),
            Protection::Av,
        ))
    })
}

#[no_mangle]
pub unsafe extern "C" fn apl_rt_builtin_windows_load_icon(
    context: *mut NativeContext,
    _targets: *const *const AbiRecord,
) -> i32 {
    builtin(context, 3, |context, args| {
        Ok(Value::new(
            Data::Int(context.windows.load_icon(
                &native_str(&args[0], "windows::load_icon path")?,
                native_int(&args[1], "windows::load_icon width")?,
                native_int(&args[2], "windows::load_icon height")?,
            )?),
            Protection::Av,
        ))
    })
}

#[no_mangle]
pub unsafe extern "C" fn apl_rt_builtin_windows_load_resource_icon(
    context: *mut NativeContext,
    _targets: *const *const AbiRecord,
) -> i32 {
    builtin(context, 3, |context, args| {
        Ok(Value::new(
            Data::Int(context.windows.load_resource_icon(
                native_int(&args[0], "windows::load_resource_icon resource")?,
                native_int(&args[1], "windows::load_resource_icon width")?,
                native_int(&args[2], "windows::load_resource_icon height")?,
            )?),
            Protection::Av,
        ))
    })
}

#[no_mangle]
pub unsafe extern "C" fn apl_rt_builtin_windows_create_accelerators(
    context: *mut NativeContext,
    _targets: *const *const AbiRecord,
) -> i32 {
    builtin(context, 1, |context, args| {
        let entries = native_accelerator_entries(&args[0])?;
        Ok(Value::new(
            Data::Int(context.windows.create_accelerators(&entries)?),
            Protection::Av,
        ))
    })
}

#[no_mangle]
pub unsafe extern "C" fn apl_rt_builtin_windows_set_accelerators(
    context: *mut NativeContext,
    _targets: *const *const AbiRecord,
) -> i32 {
    builtin(context, 2, |context, args| {
        Ok(Value::new(
            Data::Bool(context.windows.set_accelerators(
                native_int(&args[0], "windows::set_accelerators window")?,
                native_int(&args[1], "windows::set_accelerators table")?,
            )?),
            Protection::Av,
        ))
    })
}

#[no_mangle]
pub unsafe extern "C" fn apl_rt_builtin_windows_destroy_accelerators(
    context: *mut NativeContext,
    _targets: *const *const AbiRecord,
) -> i32 {
    builtin(context, 1, |context, args| {
        Ok(Value::new(
            Data::Bool(context.windows.destroy_accelerators(native_int(
                &args[0],
                "windows::destroy_accelerators table",
            )?)?),
            Protection::Av,
        ))
    })
}

#[no_mangle]
pub unsafe extern "C" fn apl_rt_builtin_windows_set_window_icon(
    context: *mut NativeContext,
    _targets: *const *const AbiRecord,
) -> i32 {
    builtin(context, 2, |context, args| {
        Ok(Value::new(
            Data::Bool(context.windows.set_window_icon(
                native_int(&args[0], "windows::set_window_icon window")?,
                native_int(&args[1], "windows::set_window_icon icon")?,
            )?),
            Protection::Av,
        ))
    })
}

#[no_mangle]
pub unsafe extern "C" fn apl_rt_builtin_windows_set_deferred_close(
    context: *mut NativeContext,
    _targets: *const *const AbiRecord,
) -> i32 {
    builtin(context, 2, |context, args| {
        Ok(Value::new(
            Data::Bool(context.windows.set_deferred_close(
                native_int(&args[0], "windows::set_deferred_close window")?,
                native_bool(&args[1], "windows::set_deferred_close enabled")?,
            )?),
            Protection::Av,
        ))
    })
}

#[no_mangle]
pub unsafe extern "C" fn apl_rt_builtin_windows_set_timer(
    context: *mut NativeContext,
    _targets: *const *const AbiRecord,
) -> i32 {
    builtin(context, 3, |context, args| {
        Ok(Value::new(
            Data::Bool(context.windows.set_timer(
                native_int(&args[0], "windows::set_timer window")?,
                native_int(&args[1], "windows::set_timer timer_id")?,
                native_int(&args[2], "windows::set_timer interval_ms")?,
            )?),
            Protection::Av,
        ))
    })
}

#[no_mangle]
pub unsafe extern "C" fn apl_rt_builtin_windows_kill_timer(
    context: *mut NativeContext,
    _targets: *const *const AbiRecord,
) -> i32 {
    builtin(context, 2, |context, args| {
        Ok(Value::new(
            Data::Bool(context.windows.kill_timer(
                native_int(&args[0], "windows::kill_timer window")?,
                native_int(&args[1], "windows::kill_timer timer_id")?,
            )?),
            Protection::Av,
        ))
    })
}

#[no_mangle]
pub unsafe extern "C" fn apl_rt_builtin_windows_enable_window(
    context: *mut NativeContext,
    _targets: *const *const AbiRecord,
) -> i32 {
    builtin(context, 2, |context, args| {
        Ok(Value::new(
            Data::Bool(context.windows.enable_window(
                native_int(&args[0], "windows::enable_window window")?,
                native_bool(&args[1], "windows::enable_window enabled")?,
            )?),
            Protection::Av,
        ))
    })
}

#[no_mangle]
pub unsafe extern "C" fn apl_rt_builtin_windows_invalidate_window(
    context: *mut NativeContext,
    _targets: *const *const AbiRecord,
) -> i32 {
    builtin(context, 2, |context, args| {
        Ok(Value::new(
            Data::Bool(context.windows.invalidate_window(
                native_int(&args[0], "windows::invalidate_window window")?,
                native_bool(&args[1], "windows::invalidate_window erase")?,
            )?),
            Protection::Av,
        ))
    })
}

#[no_mangle]
pub unsafe extern "C" fn apl_rt_builtin_windows_client_size(
    context: *mut NativeContext,
    _targets: *const *const AbiRecord,
) -> i32 {
    builtin(context, 1, |context, args| {
        let (width, height) = context
            .windows
            .client_size(native_int(&args[0], "windows::client_size window")?)?;
        Ok(Value::list(vec![
            Value::new(Data::Int(width), Protection::Av),
            Value::new(Data::Int(height), Protection::Av),
        ]))
    })
}

#[no_mangle]
pub unsafe extern "C" fn apl_rt_builtin_windows_set_minimum_size(
    context: *mut NativeContext,
    _targets: *const *const AbiRecord,
) -> i32 {
    builtin(context, 3, |context, args| {
        Ok(Value::new(
            Data::Bool(context.windows.set_minimum_size(
                native_int(&args[0], "windows::set_minimum_size window")?,
                native_int(&args[1], "windows::set_minimum_size width")?,
                native_int(&args[2], "windows::set_minimum_size height")?,
            )?),
            Protection::Av,
        ))
    })
}

#[no_mangle]
pub unsafe extern "C" fn apl_rt_builtin_windows_destroy_icon(
    context: *mut NativeContext,
    _targets: *const *const AbiRecord,
) -> i32 {
    builtin(context, 1, |context, args| {
        Ok(Value::new(
            Data::Bool(
                context
                    .windows
                    .destroy_icon(native_int(&args[0], "windows::destroy_icon icon")?)?,
            ),
            Protection::Av,
        ))
    })
}

#[no_mangle]
pub unsafe extern "C" fn apl_rt_builtin_windows_create_menu(
    context: *mut NativeContext,
    _targets: *const *const AbiRecord,
) -> i32 {
    builtin(context, 1, |context, args| {
        Ok(Value::new(
            Data::Int(
                context
                    .windows
                    .create_menu(native_bool(&args[0], "windows::create_menu popup")?)?,
            ),
            Protection::Av,
        ))
    })
}

#[no_mangle]
pub unsafe extern "C" fn apl_rt_builtin_windows_append_menu_item(
    context: *mut NativeContext,
    _targets: *const *const AbiRecord,
) -> i32 {
    builtin(context, 3, |context, args| {
        Ok(Value::new(
            Data::Bool(context.windows.append_menu_item(
                native_int(&args[0], "windows::append_menu_item menu")?,
                native_int(&args[1], "windows::append_menu_item command id")?,
                &native_str(&args[2], "windows::append_menu_item text")?,
            )?),
            Protection::Av,
        ))
    })
}

#[no_mangle]
pub unsafe extern "C" fn apl_rt_builtin_windows_append_submenu(
    context: *mut NativeContext,
    _targets: *const *const AbiRecord,
) -> i32 {
    builtin(context, 3, |context, args| {
        Ok(Value::new(
            Data::Bool(context.windows.append_submenu(
                native_int(&args[0], "windows::append_submenu menu")?,
                native_int(&args[1], "windows::append_submenu submenu")?,
                &native_str(&args[2], "windows::append_submenu text")?,
            )?),
            Protection::Av,
        ))
    })
}

#[no_mangle]
pub unsafe extern "C" fn apl_rt_builtin_windows_append_menu_separator(
    context: *mut NativeContext,
    _targets: *const *const AbiRecord,
) -> i32 {
    builtin(context, 1, |context, args| {
        Ok(Value::new(
            Data::Bool(context.windows.append_menu_separator(native_int(
                &args[0],
                "windows::append_menu_separator menu",
            )?)?),
            Protection::Av,
        ))
    })
}

#[no_mangle]
pub unsafe extern "C" fn apl_rt_builtin_windows_set_menu(
    context: *mut NativeContext,
    _targets: *const *const AbiRecord,
) -> i32 {
    builtin(context, 2, |context, args| {
        Ok(Value::new(
            Data::Bool(context.windows.set_menu(
                native_int(&args[0], "windows::set_menu window")?,
                native_int(&args[1], "windows::set_menu menu")?,
            )?),
            Protection::Av,
        ))
    })
}

#[no_mangle]
pub unsafe extern "C" fn apl_rt_builtin_windows_set_menu_item_enabled(
    context: *mut NativeContext,
    _targets: *const *const AbiRecord,
) -> i32 {
    builtin(context, 3, |context, args| {
        Ok(Value::new(
            Data::Bool(context.windows.set_menu_item_enabled(
                native_int(&args[0], "windows::set_menu_item_enabled menu")?,
                native_int(&args[1], "windows::set_menu_item_enabled command id")?,
                native_bool(&args[2], "windows::set_menu_item_enabled enabled")?,
            )?),
            Protection::Av,
        ))
    })
}

#[no_mangle]
pub unsafe extern "C" fn apl_rt_builtin_windows_set_menu_item_checked(
    context: *mut NativeContext,
    _targets: *const *const AbiRecord,
) -> i32 {
    builtin(context, 3, |context, args| {
        Ok(Value::new(
            Data::Bool(context.windows.set_menu_item_checked(
                native_int(&args[0], "windows::set_menu_item_checked menu")?,
                native_int(&args[1], "windows::set_menu_item_checked command id")?,
                native_bool(&args[2], "windows::set_menu_item_checked checked")?,
            )?),
            Protection::Av,
        ))
    })
}

#[no_mangle]
pub unsafe extern "C" fn apl_rt_builtin_windows_destroy_menu(
    context: *mut NativeContext,
    _targets: *const *const AbiRecord,
) -> i32 {
    builtin(context, 1, |context, args| {
        Ok(Value::new(
            Data::Bool(
                context
                    .windows
                    .destroy_menu(native_int(&args[0], "windows::destroy_menu menu")?)?,
            ),
            Protection::Av,
        ))
    })
}

#[no_mangle]
pub unsafe extern "C" fn apl_rt_builtin_windows_show_window(
    context: *mut NativeContext,
    _targets: *const *const AbiRecord,
) -> i32 {
    builtin(context, 1, |context, args| {
        let window = native_int(&args[0], "windows::show_window window")?;
        Ok(Value::new(
            Data::Bool(context.windows.show_window(window)?),
            Protection::Av,
        ))
    })
}

#[no_mangle]
pub unsafe extern "C" fn apl_rt_builtin_windows_destroy_window(
    context: *mut NativeContext,
    _targets: *const *const AbiRecord,
) -> i32 {
    builtin(context, 1, |context, args| {
        let window = native_int(&args[0], "windows::destroy_window window")?;
        Ok(Value::new(
            Data::Bool(context.windows.destroy_window(window)?),
            Protection::Av,
        ))
    })
}

#[no_mangle]
pub unsafe extern "C" fn apl_rt_builtin_windows_run_message_loop(
    context: *mut NativeContext,
    _targets: *const *const AbiRecord,
) -> i32 {
    builtin(context, 0, |context, _| {
        Ok(Value::new(
            Data::Int(context.windows.run_message_loop()?),
            Protection::Av,
        ))
    })
}

#[no_mangle]
pub unsafe extern "C" fn apl_rt_builtin_windows_pump_messages(
    context: *mut NativeContext,
    _targets: *const *const AbiRecord,
) -> i32 {
    builtin(context, 0, |context, _| {
        Ok(Value::new(
            Data::Bool(context.windows.pump_messages()?),
            Protection::Av,
        ))
    })
}

#[no_mangle]
pub unsafe extern "C" fn apl_rt_builtin_windows_next_event(
    context: *mut NativeContext,
    _targets: *const *const AbiRecord,
) -> i32 {
    builtin(context, 0, |context, _| {
        Ok(match context.windows.next_event() {
            Some(event) => Value::list(vec![
                Value::new(Data::Int(event.window), Protection::Av),
                Value::new(Data::Int(event.message), Protection::Av),
                Value::new(Data::Int(event.wparam), Protection::Av),
                Value::new(Data::Int(event.lparam), Protection::Av),
                Value::new(Data::Int(event.source), Protection::Av),
                Value::new(Data::Int(event.code), Protection::Av),
                Value::new(Data::Int(event.control_id), Protection::Av),
            ]),
            None => Value::none(Protection::Av),
        })
    })
}

#[no_mangle]
pub unsafe extern "C" fn apl_rt_builtin_windows_wait_event(
    context: *mut NativeContext,
    _targets: *const *const AbiRecord,
) -> i32 {
    builtin(context, 0, |context, _| {
        Ok(match context.windows.wait_event()? {
            Some(event) => Value::list(vec![
                Value::new(Data::Int(event.window), Protection::Av),
                Value::new(Data::Int(event.message), Protection::Av),
                Value::new(Data::Int(event.wparam), Protection::Av),
                Value::new(Data::Int(event.lparam), Protection::Av),
                Value::new(Data::Int(event.source), Protection::Av),
                Value::new(Data::Int(event.code), Protection::Av),
                Value::new(Data::Int(event.control_id), Protection::Av),
            ]),
            None => Value::none(Protection::Av),
        })
    })
}

#[no_mangle]
pub unsafe extern "C" fn apl_rt_builtin_windows_create_control(
    context: *mut NativeContext,
    _targets: *const *const AbiRecord,
) -> i32 {
    builtin(context, 10, |context, args| {
        Ok(Value::new(
            Data::Int(context.windows.create_control(
                native_int(&args[0], "windows::create_control parent")?,
                &native_str(&args[1], "windows::create_control class_name")?,
                &native_str(&args[2], "windows::create_control text")?,
                native_int(&args[3], "windows::create_control id")?,
                native_int(&args[4], "windows::create_control x")?,
                native_int(&args[5], "windows::create_control y")?,
                native_int(&args[6], "windows::create_control width")?,
                native_int(&args[7], "windows::create_control height")?,
                native_int(&args[8], "windows::create_control style")?,
                native_int(&args[9], "windows::create_control extended_style")?,
            )?),
            Protection::Av,
        ))
    })
}

#[no_mangle]
pub unsafe extern "C" fn apl_rt_builtin_windows_set_window_text(
    context: *mut NativeContext,
    _targets: *const *const AbiRecord,
) -> i32 {
    builtin(context, 2, |context, args| {
        Ok(Value::new(
            Data::Bool(context.windows.set_window_text(
                native_int(&args[0], "windows::set_window_text window")?,
                &native_str(&args[1], "windows::set_window_text text")?,
            )?),
            Protection::Av,
        ))
    })
}

#[no_mangle]
pub unsafe extern "C" fn apl_rt_builtin_windows_window_text(
    context: *mut NativeContext,
    _targets: *const *const AbiRecord,
) -> i32 {
    builtin(context, 1, |context, args| {
        Ok(Value::str(context.windows.window_text(native_int(
            &args[0],
            "windows::window_text window",
        )?)?))
    })
}

#[no_mangle]
pub unsafe extern "C" fn apl_rt_builtin_windows_move_window(
    context: *mut NativeContext,
    _targets: *const *const AbiRecord,
) -> i32 {
    builtin(context, 6, |context, args| {
        Ok(Value::new(
            Data::Bool(context.windows.move_window(
                native_int(&args[0], "windows::move_window window")?,
                native_int(&args[1], "windows::move_window x")?,
                native_int(&args[2], "windows::move_window y")?,
                native_int(&args[3], "windows::move_window width")?,
                native_int(&args[4], "windows::move_window height")?,
                native_bool(&args[5], "windows::move_window repaint")?,
            )?),
            Protection::Av,
        ))
    })
}

#[no_mangle]
pub unsafe extern "C" fn apl_rt_builtin_windows_selection(
    context: *mut NativeContext,
    _targets: *const *const AbiRecord,
) -> i32 {
    builtin(context, 1, |context, args| {
        let (start, end) = context
            .windows
            .selection(native_int(&args[0], "windows::selection control")?)?;
        Ok(Value::list(vec![
            Value::new(Data::Int(start), Protection::Av),
            Value::new(Data::Int(end), Protection::Av),
        ]))
    })
}

#[no_mangle]
pub unsafe extern "C" fn apl_rt_builtin_windows_set_selection(
    context: *mut NativeContext,
    _targets: *const *const AbiRecord,
) -> i32 {
    builtin(context, 3, |context, args| {
        Ok(Value::new(
            Data::Bool(context.windows.set_selection(
                native_int(&args[0], "windows::set_selection control")?,
                native_int(&args[1], "windows::set_selection start")?,
                native_int(&args[2], "windows::set_selection end")?,
            )?),
            Protection::Av,
        ))
    })
}

#[no_mangle]
pub unsafe extern "C" fn apl_rt_builtin_windows_replace_selection(
    context: *mut NativeContext,
    _targets: *const *const AbiRecord,
) -> i32 {
    builtin(context, 3, |context, args| {
        Ok(Value::new(
            Data::Bool(context.windows.replace_selection(
                native_int(&args[0], "windows::replace_selection control")?,
                &native_str(&args[1], "windows::replace_selection text")?,
                native_bool(&args[2], "windows::replace_selection can_undo")?,
            )?),
            Protection::Av,
        ))
    })
}

#[no_mangle]
pub unsafe extern "C" fn apl_rt_builtin_windows_line_count(
    context: *mut NativeContext,
    _targets: *const *const AbiRecord,
) -> i32 {
    builtin(context, 1, |context, args| {
        Ok(Value::new(
            Data::Int(
                context
                    .windows
                    .line_count(native_int(&args[0], "windows::line_count control")?)?,
            ),
            Protection::Av,
        ))
    })
}

#[no_mangle]
pub unsafe extern "C" fn apl_rt_builtin_windows_set_text_color(
    context: *mut NativeContext,
    _targets: *const *const AbiRecord,
) -> i32 {
    builtin(context, 4, |context, args| {
        Ok(Value::new(
            Data::Bool(context.windows.set_text_color(
                native_int(&args[0], "windows::set_text_color control")?,
                native_int(&args[1], "windows::set_text_color start")?,
                native_int(&args[2], "windows::set_text_color end")?,
                native_int(&args[3], "windows::set_text_color color")?,
            )?),
            Protection::Av,
        ))
    })
}

#[no_mangle]
pub unsafe extern "C" fn apl_rt_builtin_windows_set_background_color(
    context: *mut NativeContext,
    _targets: *const *const AbiRecord,
) -> i32 {
    builtin(context, 4, |context, args| {
        Ok(Value::new(
            Data::Bool(context.windows.set_background_color(
                native_int(&args[0], "windows::set_background_color control")?,
                native_int(&args[1], "windows::set_background_color start")?,
                native_int(&args[2], "windows::set_background_color end")?,
                native_int(&args[3], "windows::set_background_color color")?,
            )?),
            Protection::Av,
        ))
    })
}

#[no_mangle]
pub unsafe extern "C" fn apl_rt_builtin_windows_set_text_bold(
    context: *mut NativeContext,
    _targets: *const *const AbiRecord,
) -> i32 {
    builtin(context, 4, |context, args| {
        Ok(Value::new(
            Data::Bool(context.windows.set_text_bold(
                native_int(&args[0], "windows::set_text_bold control")?,
                native_int(&args[1], "windows::set_text_bold start")?,
                native_int(&args[2], "windows::set_text_bold end")?,
                native_bool(&args[3], "windows::set_text_bold enabled")?,
            )?),
            Protection::Av,
        ))
    })
}

#[no_mangle]
pub unsafe extern "C" fn apl_rt_builtin_windows_set_text_font(
    context: *mut NativeContext,
    _targets: *const *const AbiRecord,
) -> i32 {
    builtin(context, 5, |context, args| {
        Ok(Value::new(
            Data::Bool(context.windows.set_text_font(
                native_int(&args[0], "windows::set_text_font control")?,
                native_int(&args[1], "windows::set_text_font start")?,
                native_int(&args[2], "windows::set_text_font end")?,
                &native_str(&args[3], "windows::set_text_font face")?,
                native_int(&args[4], "windows::set_text_font points")?,
            )?),
            Protection::Av,
        ))
    })
}

#[no_mangle]
pub unsafe extern "C" fn apl_rt_builtin_windows_run_process(
    context: *mut NativeContext,
    _targets: *const *const AbiRecord,
) -> i32 {
    builtin(context, 4, |_context, args| {
        let output = apl_windows::run_process(
            &native_str(&args[0], "windows::run_process program")?,
            &native_string_list(&args[1], "windows::run_process arguments")?,
            &native_str(&args[2], "windows::run_process input")?,
            &native_str(&args[3], "windows::run_process working_directory")?,
        )?;
        Ok(native_process_output(output))
    })
}

#[no_mangle]
pub unsafe extern "C" fn apl_rt_builtin_windows_start_process(
    context: *mut NativeContext,
    _targets: *const *const AbiRecord,
) -> i32 {
    builtin(context, 4, |context, args| {
        let process = context.windows.start_process(
            &native_str(&args[0], "windows::start_process program")?,
            &native_string_list(&args[1], "windows::start_process arguments")?,
            &native_str(&args[2], "windows::start_process input")?,
            &native_str(&args[3], "windows::start_process working_directory")?,
        )?;
        Ok(Value::new(Data::Int(process), Protection::Av))
    })
}

#[no_mangle]
pub unsafe extern "C" fn apl_rt_builtin_windows_start_interactive_process(
    context: *mut NativeContext,
    _targets: *const *const AbiRecord,
) -> i32 {
    builtin(context, 3, |context, args| {
        let process = context.windows.start_interactive_process(
            &native_str(&args[0], "windows::start_interactive_process program")?,
            &native_string_list(&args[1], "windows::start_interactive_process arguments")?,
            &native_str(
                &args[2],
                "windows::start_interactive_process working_directory",
            )?,
        )?;
        Ok(Value::new(Data::Int(process), Protection::Av))
    })
}

#[no_mangle]
pub unsafe extern "C" fn apl_rt_builtin_windows_write_process_stdin(
    context: *mut NativeContext,
    _targets: *const *const AbiRecord,
) -> i32 {
    builtin(context, 2, |context, args| {
        let written = context.windows.write_process_stdin(
            native_int(&args[0], "windows::write_process_stdin process")?,
            &native_str(&args[1], "windows::write_process_stdin text")?,
        )?;
        Ok(Value::new(Data::Bool(written), Protection::Av))
    })
}

#[no_mangle]
pub unsafe extern "C" fn apl_rt_builtin_windows_close_process_stdin(
    context: *mut NativeContext,
    _targets: *const *const AbiRecord,
) -> i32 {
    builtin(context, 1, |context, args| {
        let closed = context
            .windows
            .close_process_stdin(native_int(
                &args[0],
                "windows::close_process_stdin process",
            )?)?;
        Ok(Value::new(Data::Bool(closed), Protection::Av))
    })
}

#[no_mangle]
pub unsafe extern "C" fn apl_rt_builtin_windows_poll_process(
    context: *mut NativeContext,
    _targets: *const *const AbiRecord,
) -> i32 {
    builtin(context, 1, |context, args| {
        let snapshot = context
            .windows
            .poll_process(native_int(&args[0], "windows::poll_process process")?)?;
        Ok(native_process_snapshot(snapshot))
    })
}

#[no_mangle]
pub unsafe extern "C" fn apl_rt_builtin_windows_wait_process(
    context: *mut NativeContext,
    _targets: *const *const AbiRecord,
) -> i32 {
    builtin(context, 1, |context, args| {
        let output = context
            .windows
            .wait_process(native_int(&args[0], "windows::wait_process process")?)?;
        Ok(native_process_output(output))
    })
}

#[no_mangle]
pub unsafe extern "C" fn apl_rt_builtin_windows_terminate_process(
    context: *mut NativeContext,
    _targets: *const *const AbiRecord,
) -> i32 {
    builtin(context, 1, |context, args| {
        let output = context
            .windows
            .terminate_process(native_int(&args[0], "windows::terminate_process process")?)?;
        Ok(native_process_output(output))
    })
}

unsafe fn builtin_windows_file_dialog(context: *mut NativeContext, save: bool) -> i32 {
    builtin(context, 7, |context, args| {
        let owner = native_int(&args[0], "Windows file dialog owner")?;
        let title = native_str(&args[1], "Windows file dialog title")?;
        let initial_directory = native_str(&args[2], "Windows file dialog initial directory")?;
        let file_name = native_str(&args[3], "Windows file dialog file name")?;
        let filter_name = native_str(&args[4], "Windows file dialog filter name")?;
        let filter_pattern = native_str(&args[5], "Windows file dialog filter pattern")?;
        let default_extension = native_str(&args[6], "Windows file dialog default extension")?;
        let selected = if save {
            context.windows.save_file_dialog(
                owner,
                &title,
                &initial_directory,
                &file_name,
                &filter_name,
                &filter_pattern,
                &default_extension,
            )?
        } else {
            context.windows.open_file_dialog(
                owner,
                &title,
                &initial_directory,
                &file_name,
                &filter_name,
                &filter_pattern,
                &default_extension,
            )?
        };
        Ok(match selected {
            Some(path) => Value::str(path),
            None => Value::none(Protection::Av),
        })
    })
}

#[no_mangle]
pub unsafe extern "C" fn apl_rt_builtin_windows_open_file_dialog(
    context: *mut NativeContext,
    _targets: *const *const AbiRecord,
) -> i32 {
    unsafe { builtin_windows_file_dialog(context, false) }
}

#[no_mangle]
pub unsafe extern "C" fn apl_rt_builtin_windows_save_file_dialog(
    context: *mut NativeContext,
    _targets: *const *const AbiRecord,
) -> i32 {
    unsafe { builtin_windows_file_dialog(context, true) }
}

#[no_mangle]
pub unsafe extern "C" fn apl_rt_builtin_windows_can_undo(
    context: *mut NativeContext,
    _targets: *const *const AbiRecord,
) -> i32 {
    builtin(context, 1, |context, args| {
        Ok(Value::new(
            Data::Bool(
                context
                    .windows
                    .can_undo(native_int(&args[0], "windows::can_undo control")?)?,
            ),
            Protection::Av,
        ))
    })
}

#[no_mangle]
pub unsafe extern "C" fn apl_rt_builtin_windows_undo(
    context: *mut NativeContext,
    _targets: *const *const AbiRecord,
) -> i32 {
    builtin(context, 1, |context, args| {
        Ok(Value::new(
            Data::Bool(
                context
                    .windows
                    .undo(native_int(&args[0], "windows::undo control")?)?,
            ),
            Protection::Av,
        ))
    })
}

#[no_mangle]
pub unsafe extern "C" fn apl_rt_builtin_windows_can_redo(
    context: *mut NativeContext,
    _targets: *const *const AbiRecord,
) -> i32 {
    builtin(context, 1, |context, args| {
        Ok(Value::new(
            Data::Bool(
                context
                    .windows
                    .can_redo(native_int(&args[0], "windows::can_redo control")?)?,
            ),
            Protection::Av,
        ))
    })
}

#[no_mangle]
pub unsafe extern "C" fn apl_rt_builtin_windows_redo(
    context: *mut NativeContext,
    _targets: *const *const AbiRecord,
) -> i32 {
    builtin(context, 1, |context, args| {
        Ok(Value::new(
            Data::Bool(
                context
                    .windows
                    .redo(native_int(&args[0], "windows::redo control")?)?,
            ),
            Protection::Av,
        ))
    })
}

#[no_mangle]
pub unsafe extern "C" fn apl_rt_builtin_windows_clear_history(
    context: *mut NativeContext,
    _targets: *const *const AbiRecord,
) -> i32 {
    builtin(context, 1, |context, args| {
        Ok(Value::new(
            Data::Bool(
                context
                    .windows
                    .clear_history(native_int(&args[0], "windows::clear_history control")?)?,
            ),
            Protection::Av,
        ))
    })
}

#[no_mangle]
pub unsafe extern "C" fn apl_rt_builtin_windows_event_mask(
    context: *mut NativeContext,
    _targets: *const *const AbiRecord,
) -> i32 {
    builtin(context, 1, |context, args| {
        Ok(Value::new(
            Data::Int(
                context
                    .windows
                    .event_mask(native_int(&args[0], "windows::event_mask control")?)?,
            ),
            Protection::Av,
        ))
    })
}

#[no_mangle]
pub unsafe extern "C" fn apl_rt_builtin_windows_set_event_mask(
    context: *mut NativeContext,
    _targets: *const *const AbiRecord,
) -> i32 {
    builtin(context, 2, |context, args| {
        Ok(Value::new(
            Data::Int(context.windows.set_event_mask(
                native_int(&args[0], "windows::set_event_mask control")?,
                native_int(&args[1], "windows::set_event_mask mask")?,
            )?),
            Protection::Av,
        ))
    })
}

#[no_mangle]
pub unsafe extern "C" fn apl_rt_builtin_windows_first_visible_line(
    context: *mut NativeContext,
    _targets: *const *const AbiRecord,
) -> i32 {
    builtin(context, 1, |context, args| {
        Ok(Value::new(
            Data::Int(context.windows.first_visible_line(native_int(
                &args[0],
                "windows::first_visible_line control",
            )?)?),
            Protection::Av,
        ))
    })
}

#[no_mangle]
pub unsafe extern "C" fn apl_rt_builtin_windows_scroll_lines(
    context: *mut NativeContext,
    _targets: *const *const AbiRecord,
) -> i32 {
    builtin(context, 2, |context, args| {
        Ok(Value::new(
            Data::Bool(context.windows.scroll_lines(
                native_int(&args[0], "windows::scroll_lines control")?,
                native_int(&args[1], "windows::scroll_lines lines")?,
            )?),
            Protection::Av,
        ))
    })
}

#[no_mangle]
pub unsafe extern "C" fn apl_rt_builtin_windows_focus(
    context: *mut NativeContext,
    _targets: *const *const AbiRecord,
) -> i32 {
    builtin(context, 1, |context, args| {
        Ok(Value::new(
            Data::Bool(
                context
                    .windows
                    .focus(native_int(&args[0], "windows::focus window")?)?,
            ),
            Protection::Av,
        ))
    })
}

#[no_mangle]
pub unsafe extern "C" fn apl_rt_builtin_windows_find_text(
    context: *mut NativeContext,
    _targets: *const *const AbiRecord,
) -> i32 {
    builtin(context, 6, |context, args| {
        Ok(
            match context.windows.find_text(
                native_int(&args[0], "windows::find_text control")?,
                &native_str(&args[1], "windows::find_text text")?,
                native_int(&args[2], "windows::find_text start")?,
                native_int(&args[3], "windows::find_text end")?,
                native_bool(&args[4], "windows::find_text match_case")?,
                native_bool(&args[5], "windows::find_text whole_word")?,
            )? {
                Some((start, end)) => Value::list(vec![
                    Value::new(Data::Int(start), Protection::Av),
                    Value::new(Data::Int(end), Protection::Av),
                ]),
                None => Value::none(Protection::Av),
            },
        )
    })
}

#[no_mangle]
pub unsafe extern "C" fn apl_rt_builtin_net_connect(
    context: *mut NativeContext,
    _targets: *const *const AbiRecord,
) -> i32 {
    builtin(context, 2, |context, args| {
        native_net_public(&args[0], "network host")?;
        native_net_public(&args[1], "network port")?;
        let host = native_str(&args[0], "net::connect host")?;
        let port = native_net_port(&args[1], "net::connect port")?;
        if port == 0 {
            return Err("net::connect port must be greater than zero".to_owned());
        }
        let Ok(addresses) = (host.as_str(), port).to_socket_addrs() else {
            return Ok(Value::none(Protection::Av));
        };
        let Some(stream) = addresses
            .filter_map(|address| TcpStream::connect_timeout(&address, Duration::from_secs(10)).ok())
            .next()
        else {
            return Ok(Value::none(Protection::Av));
        };
        let _ = stream.set_nodelay(true);
        let id = context.net.insert(NativeNetSocket::Stream(stream))?;
        Ok(Value::new(Data::Int(id), Protection::Av))
    })
}

#[no_mangle]
pub unsafe extern "C" fn apl_rt_builtin_net_tls_connect(
    context: *mut NativeContext,
    _targets: *const *const AbiRecord,
) -> i32 {
    #[cfg(all(not(windows), not(target_os = "linux")))]
    {
        let _ = context;
        return builtin(context, 2, |_context, _args| {
            Err("net::tls_connect is not available on this platform".to_owned())
        });
    }

    #[cfg(target_os = "linux")]
    return builtin(context, 2, |context, args| {
        native_net_public(&args[0], "network TLS host")?;
        native_net_public(&args[1], "network TLS port")?;
        let host = native_str(&args[0], "net::tls_connect host")?;
        let port = native_net_port(&args[1], "net::tls_connect port")?;
        if port == 0 {
            return Err("net::tls_connect port must be greater than zero".to_owned());
        }
        let Ok(addresses) = (host.as_str(), port).to_socket_addrs() else {
            return Ok(Value::none(Protection::Av));
        };
        let Some(stream) = addresses
            .filter_map(|address| TcpStream::connect_timeout(&address, Duration::from_secs(10)).ok())
            .next()
        else {
            return Ok(Value::none(Protection::Av));
        };
        let _ = stream.set_nodelay(true);
        let tls = linux_tls_stream(&host, stream)?;
        let id = context.net.insert(NativeNetSocket::TlsStream(tls))?;
        Ok(Value::new(Data::Int(id), Protection::Av))
    });

    #[cfg(windows)]
    return builtin(context, 2, |context, args| {
        native_net_public(&args[0], "network TLS host")?;
        native_net_public(&args[1], "network TLS port")?;
        let host = native_str(&args[0], "net::tls_connect host")?;
        let port = native_net_port(&args[1], "net::tls_connect port")?;
        if port == 0 {
            return Err("net::tls_connect port must be greater than zero".to_owned());
        }
        let Ok(addresses) = (host.as_str(), port).to_socket_addrs() else {
            return Ok(Value::none(Protection::Av));
        };
        let Some(stream) = addresses
            .filter_map(|address| TcpStream::connect_timeout(&address, Duration::from_secs(10)).ok())
            .next()
        else {
            return Ok(Value::none(Protection::Av));
        };
        let _ = stream.set_nodelay(true);
        let connector = TlsConnector::new().map_err(|error| format!("TLS connector failed: {error}"))?;
        let tls = connector
            .connect(host.as_str(), stream)
            .map_err(|error| format!("TLS handshake failed: {error}"))?;
        let id = context.net.insert(NativeNetSocket::TlsStream(tls))?;
        Ok(Value::new(Data::Int(id), Protection::Av))
    })
}

#[no_mangle]
pub unsafe extern "C" fn apl_rt_builtin_net_listen(
    context: *mut NativeContext,
    _targets: *const *const AbiRecord,
) -> i32 {
    builtin(context, 2, |context, args| {
        native_net_public(&args[0], "network host")?;
        native_net_public(&args[1], "network port")?;
        let host = native_str(&args[0], "net::listen host")?;
        let port = native_net_port(&args[1], "net::listen port")?;
        let Ok(listener) = TcpListener::bind((host.as_str(), port)) else {
            return Ok(Value::none(Protection::Av));
        };
        let _ = listener.set_nonblocking(true);
        let id = context.net.insert(NativeNetSocket::Listener(listener))?;
        Ok(Value::new(Data::Int(id), Protection::Av))
    })
}

#[no_mangle]
pub unsafe extern "C" fn apl_rt_builtin_net_udp_bind(
    context: *mut NativeContext,
    _targets: *const *const AbiRecord,
) -> i32 {
    builtin(context, 2, |context, args| {
        native_net_public(&args[0], "network UDP host")?;
        native_net_public(&args[1], "network UDP port")?;
        let host = native_str(&args[0], "net::udp_bind host")?;
        let port = native_net_port(&args[1], "net::udp_bind port")?;
        let Ok(socket) = UdpSocket::bind((host.as_str(), port)) else {
            return Ok(Value::none(Protection::Av));
        };
        let _ = socket.set_nonblocking(true);
        let id = context.net.insert(NativeNetSocket::Datagram(socket))?;
        Ok(Value::new(Data::Int(id), Protection::Av))
    })
}

#[no_mangle]
pub unsafe extern "C" fn apl_rt_builtin_net_accept(
    context: *mut NativeContext,
    _targets: *const *const AbiRecord,
) -> i32 {
    builtin(context, 1, |context, args| {
        native_net_public(&args[0], "network listener ID")?;
        let listener = native_int(&args[0], "net::accept listener")?;
        let Some(stream) = context.net.listener_accept(listener)? else {
            return Ok(Value::none(Protection::Av));
        };
        let _ = stream.set_nodelay(true);
        let id = context.net.insert(NativeNetSocket::Stream(stream))?;
        Ok(Value::new(Data::Int(id), Protection::Av))
    })
}

#[no_mangle]
pub unsafe extern "C" fn apl_rt_builtin_net_send(
    context: *mut NativeContext,
    _targets: *const *const AbiRecord,
) -> i32 {
    builtin(context, 2, |context, args| {
        native_net_public(&args[0], "network socket ID")?;
        native_net_public(&args[1], "network payload")?;
        let socket = native_int(&args[0], "net::send socket")?;
        let Data::Bytes(payload) = &args[1].data else {
            return Err("net::send payload must be Bytes".to_owned());
        };
        let sent = context.net.write_stream(socket, payload)
            .map_err(|error| format!("net::send failed: {error}"))?;
        Ok(Value::new(Data::Int(sent as i64), Protection::Av))
    })
}

#[no_mangle]
pub unsafe extern "C" fn apl_rt_builtin_net_receive(
    context: *mut NativeContext,
    _targets: *const *const AbiRecord,
) -> i32 {
    builtin(context, 2, |context, args| {
        native_net_public(&args[0], "network socket ID")?;
        native_net_public(&args[1], "network receive limit")?;
        let socket = native_int(&args[0], "net::receive socket")?;
        let limit = native_int(&args[1], "net::receive limit")?;
        if !(0..=16 * 1024 * 1024).contains(&limit) {
            return Err("net::receive limit must be between 0 and 16777216".to_owned());
        }
        let mut buffer = vec![0u8; limit as usize];
        let received = match context.net.read_stream(socket, &mut buffer) {
            Ok(0) => return Ok(Value::none(Protection::Av)),
            Ok(count) => count,
            Err(error)
                if matches!(
                    error.kind(),
                    io::ErrorKind::WouldBlock | io::ErrorKind::TimedOut
                ) => return Ok(Value::none(Protection::Av)),
            Err(error) => return Err(format!("net::receive failed: {error}")),
        };
        buffer.truncate(received);
        Ok(Value::new(Data::Bytes(buffer), Protection::Av))
    })
}

#[no_mangle]
pub unsafe extern "C" fn apl_rt_builtin_net_udp_send_to(
    context: *mut NativeContext,
    _targets: *const *const AbiRecord,
) -> i32 {
    builtin(context, 4, |context, args| {
        native_net_public(&args[0], "network UDP socket ID")?;
        native_net_public(&args[1], "network UDP host")?;
        native_net_public(&args[2], "network UDP port")?;
        native_net_public(&args[3], "network UDP payload")?;
        let socket = native_int(&args[0], "net::udp_send_to socket")?;
        let host = native_str(&args[1], "net::udp_send_to host")?;
        let port = native_net_port(&args[2], "net::udp_send_to port")?;
        let Data::Bytes(payload) = &args[3].data else {
            return Err("net::udp_send_to payload must be Bytes".to_owned());
        };
        let sent = context
            .net
            .send_datagram(socket, &host, port, payload)
            .map_err(|error| format!("net::udp_send_to failed: {error}"))?;
        Ok(Value::new(Data::Int(sent as i64), Protection::Av))
    })
}

#[no_mangle]
pub unsafe extern "C" fn apl_rt_builtin_net_udp_receive_from(
    context: *mut NativeContext,
    _targets: *const *const AbiRecord,
) -> i32 {
    builtin(context, 2, |context, args| {
        native_net_public(&args[0], "network UDP socket ID")?;
        native_net_public(&args[1], "network UDP receive limit")?;
        let socket = native_int(&args[0], "net::udp_receive_from socket")?;
        let limit = native_int(&args[1], "net::udp_receive_from limit")?;
        if !(0..=16 * 1024 * 1024).contains(&limit) {
            return Err("net::udp_receive_from limit must be between 0 and 16777216".to_owned());
        }
        let mut buffer = vec![0u8; limit as usize];
        let (received, address) = match context.net.receive_datagram(socket, &mut buffer) {
            Ok(value) => value,
            Err(error)
                if matches!(error.kind(), io::ErrorKind::WouldBlock | io::ErrorKind::TimedOut) =>
                    return Ok(Value::none(Protection::Av)),
            Err(error) => return Err(format!("net::udp_receive_from failed: {error}")),
        };
        buffer.truncate(received);
        Ok(Value::list(vec![
            Value::new(Data::Bytes(buffer), Protection::Av),
            Value::str(address.ip().to_string()),
            Value::new(Data::Int(i64::from(address.port())), Protection::Av),
        ]))
    })
}

#[no_mangle]
pub unsafe extern "C" fn apl_rt_builtin_net_close(
    context: *mut NativeContext,
    _targets: *const *const AbiRecord,
) -> i32 {
    builtin(context, 1, |context, args| {
        native_net_public(&args[0], "network socket ID")?;
        let socket = native_int(&args[0], "net::close socket")?;
        let Some(handle) = context.net.remove(socket) else {
            return Ok(Value::new(Data::Bool(false), Protection::Av));
        };
        match handle {
            NativeNetSocket::Stream(stream) => { let _ = stream.shutdown(Shutdown::Both); }
            #[cfg(windows)]
            NativeNetSocket::TlsStream(mut stream) => { let _ = stream.shutdown(); }
            #[cfg(target_os = "linux")]
            NativeNetSocket::TlsStream(mut stream) => { let _ = stream.get_mut().shutdown(Shutdown::Both); }
            NativeNetSocket::Listener(_) => {}
            NativeNetSocket::Datagram(_) => {}
        }
        Ok(Value::new(Data::Bool(true), Protection::Av))
    })
}

#[no_mangle]
pub unsafe extern "C" fn apl_rt_builtin_net_set_timeout(
    context: *mut NativeContext,
    _targets: *const *const AbiRecord,
) -> i32 {
    builtin(context, 2, |context, args| {
        native_net_public(&args[0], "network socket ID")?;
        native_net_public(&args[1], "network timeout")?;
        let socket = native_int(&args[0], "net::set_timeout socket")?;
        let milliseconds = native_int(&args[1], "net::set_timeout milliseconds")?;
        if milliseconds < 0 {
            return Err("net::set_timeout milliseconds must not be negative".to_owned());
        }
        let timeout = (milliseconds > 0).then(|| Duration::from_millis(milliseconds as u64));
        context.net.set_timeout(socket, timeout)
            .map_err(|error| format!("net::set_timeout failed: {error}"))?;
        Ok(Value::new(Data::Bool(true), Protection::Av))
    })
}

#[no_mangle]
pub unsafe extern "C" fn apl_rt_builtin_fs_read(
    context: *mut NativeContext,
    _targets: *const *const AbiRecord,
) -> i32 {
    builtin(context, 1, |context, args| {
        if args[0].protection != Protection::Av {
            return Err("refusing secret filesystem path".to_owned());
        }
        let path = native_str(&args[0], "fs::read path")?;
        let result = if path.starts_with(RESOURCE_URI_PREFIX) {
            resource_uri_name(&path)
                .ok()
                .and_then(|name| context.resources.read(&name))
                .map(|value| String::from_utf8(value.to_vec()).ok())
                .flatten()
        } else {
            fs::read_to_string(path).ok()
        };
        Ok(match result {
            Some(value) => Value::str(value),
            None => Value::none(Protection::Av),
        })
    })
}

#[no_mangle]
pub unsafe extern "C" fn apl_rt_builtin_fs_read_bytes(
    context: *mut NativeContext,
    _targets: *const *const AbiRecord,
) -> i32 {
    builtin(context, 1, |context, args| {
        if args[0].protection != Protection::Av {
            return Err("refusing secret filesystem path".to_owned());
        }
        let path = native_str(&args[0], "fs::read_bytes path")?;
        let value = if path.starts_with(RESOURCE_URI_PREFIX) {
            resource_uri_name(&path)
                .ok()
                .and_then(|name| context.resources.read(&name))
                .map(ToOwned::to_owned)
        } else {
            fs::read(path).ok()
        };
        Ok(value
            .map(|value| Value::new(Data::Bytes(value), Protection::Av))
            .unwrap_or_else(|| Value::none(Protection::Av)))
    })
}

#[no_mangle]
pub unsafe extern "C" fn apl_rt_builtin_data_getline(
    context: *mut NativeContext,
    _targets: *const *const AbiRecord,
) -> i32 {
    builtin(context, 2, |_, args| {
        if args[1].effective_protection() != Protection::Av {
            return Err("refusing secret APD path".to_owned());
        }
        let index = native_int(&args[0], "data::getline index")?;
        if index < 0 {
            return Ok(Value::none(Protection::Av));
        }
        let path = native_str(&args[1], "data::getline path")?;
        let records = native_apd_records(&path)?;
        let Some(statement) = records.get(usize::try_from(index).map_err(|_| "data::getline index is too large".to_owned())?) else {
            return Ok(Value::none(Protection::Av));
        };
        native_apd_statement_value(statement)
    })
}

#[no_mangle]
pub unsafe extern "C" fn apl_rt_builtin_data_count(
    context: *mut NativeContext,
    _targets: *const *const AbiRecord,
) -> i32 {
    builtin(context, 1, |_, args| {
        if args[0].effective_protection() != Protection::Av {
            return Err("refusing secret APD path".to_owned());
        }
        let path = native_str(&args[0], "data::count path")?;
        let count = native_apd_records(&path)?.len();
        let count = i64::try_from(count).map_err(|_| "APD record count is too large".to_owned())?;
        Ok(Value::new(Data::Int(count), Protection::Av))
    })
}

unsafe fn fs_write_builtin(context: *mut NativeContext, append: bool) -> i32 {
    builtin(context, 2, |_, args| {
        if args[0].protection != Protection::Av || args[1].protection != Protection::Av {
            return Err("refusing secret filesystem write".to_owned());
        }
        let path = native_str(&args[0], "fs write path")?;
        let text = native_str(&args[1], "fs write text")?;
        let result = if append {
            use std::io::Write;
            fs::OpenOptions::new().create(true).append(true).open(path)
                .and_then(|mut file| file.write_all(text.as_bytes()))
        } else {
            fs::write(path, text)
        };
        Ok(Value::new(Data::Bool(result.is_ok()), Protection::Av))
    })
}

#[no_mangle]
pub unsafe extern "C" fn apl_rt_builtin_fs_write(context: *mut NativeContext, _targets: *const *const AbiRecord) -> i32 {
    fs_write_builtin(context, false)
}

#[no_mangle]
pub unsafe extern "C" fn apl_rt_builtin_fs_append(context: *mut NativeContext, _targets: *const *const AbiRecord) -> i32 {
    fs_write_builtin(context, true)
}

#[no_mangle]
pub unsafe extern "C" fn apl_rt_builtin_fs_write_bytes(
    context: *mut NativeContext,
    _targets: *const *const AbiRecord,
) -> i32 {
    builtin(context, 2, |_, args| {
        if args[0].protection != Protection::Av || args[1].protection != Protection::Av {
            return Err("refusing secret filesystem write".to_owned());
        }
        let path = native_str(&args[0], "fs::write_bytes path")?;
        let Data::Bytes(value) = &args[1].data else {
            return Err("fs::write_bytes(path, value) requires Bytes".to_owned());
        };
        Ok(Value::new(Data::Bool(fs::write(path, value).is_ok()), Protection::Av))
    })
}

#[no_mangle]
pub unsafe extern "C" fn apl_rt_builtin_fs_exists(context: *mut NativeContext, _targets: *const *const AbiRecord) -> i32 {
    builtin(context, 1, |context, args| {
        if args[0].protection != Protection::Av {
            return Err("refusing secret filesystem path".to_owned());
        }
        let path = native_str(&args[0], "fs::exists path")?;
        let exists = if path.starts_with(RESOURCE_URI_PREFIX) {
            resource_uri_name(&path).ok().is_some_and(|name| context.resources.exists(&name))
        } else {
            fs::metadata(path).is_ok()
        };
        Ok(Value::new(Data::Bool(exists), Protection::Av))
    })
}

#[no_mangle]
pub unsafe extern "C" fn apl_rt_builtin_fs_canonicalize(
    context: *mut NativeContext,
    _targets: *const *const AbiRecord,
) -> i32 {
    builtin(context, 1, |_, args| {
        if args[0].protection != Protection::Av {
            return Err("refusing secret filesystem path".to_owned());
        }
        let path = native_str(&args[0], "fs::canonicalize path")?;
        Ok(match fs::canonicalize(path) {
            Ok(value) => Value::str(value.to_string_lossy().into_owned()),
            Err(_) => Value::none(Protection::Av),
        })
    })
}

#[no_mangle]
pub unsafe extern "C" fn apl_rt_builtin_fs_mkdir(context: *mut NativeContext, _targets: *const *const AbiRecord) -> i32 {
    builtin(context, 1, |_, args| {
        if args[0].protection != Protection::Av {
            return Err("refusing secret filesystem path".to_owned());
        }
        let path = native_str(&args[0], "fs::mkdir path")?;
        Ok(Value::new(Data::Bool(fs::create_dir_all(path).is_ok()), Protection::Av))
    })
}

#[no_mangle]
pub unsafe extern "C" fn apl_rt_builtin_fs_copy(context: *mut NativeContext, _targets: *const *const AbiRecord) -> i32 {
    builtin(context, 2, |_, args| {
        if args[0].protection != Protection::Av || args[1].protection != Protection::Av {
            return Err("refusing secret filesystem path".to_owned());
        }
        let source = native_str(&args[0], "fs::copy source")?;
        let target = native_str(&args[1], "fs::copy target")?;
        Ok(Value::new(Data::Bool(fs::copy(source, target).is_ok()), Protection::Av))
    })
}

#[no_mangle]
pub unsafe extern "C" fn apl_rt_builtin_fs_list(context: *mut NativeContext, _targets: *const *const AbiRecord) -> i32 {
    builtin(context, 1, |context, args| {
        if args[0].protection != Protection::Av {
            return Err("refusing secret filesystem path".to_owned());
        }
        let path = native_str(&args[0], "fs::list path")?;
        if path.starts_with(RESOURCE_URI_PREFIX) {
            let Ok(name) = resource_uri_name(&path) else {
                return Ok(Value::none(Protection::Av));
            };
            return Ok(Value::list(
                context.resources.list(&name).into_iter().map(Value::str).collect(),
            ));
        }
        let mut names = match fs::read_dir(path) {
            Ok(entries) => entries
                .filter_map(|entry| entry.ok())
                .filter_map(|entry| entry.file_name().into_string().ok())
                .collect::<Vec<_>>(),
            Err(_) => return Ok(Value::none(Protection::Av)),
        };
        names.sort();
        Ok(Value::list(names.into_iter().map(Value::str).collect()))
    })
}

#[no_mangle]
pub unsafe extern "C" fn apl_rt_builtin_fs_is_dir(context: *mut NativeContext, _targets: *const *const AbiRecord) -> i32 {
    builtin(context, 1, |context, args| {
        if args[0].protection != Protection::Av {
            return Err("refusing secret filesystem path".to_owned());
        }
        let path = native_str(&args[0], "fs::is_dir path")?;
        let is_dir = if path.starts_with(RESOURCE_URI_PREFIX) {
            resource_uri_name(&path).ok().is_some_and(|name| !context.resources.list(&name).is_empty())
        } else {
            fs::metadata(path).map(|metadata| metadata.is_dir()).unwrap_or(false)
        };
        Ok(Value::new(Data::Bool(is_dir), Protection::Av))
    })
}

#[no_mangle]
pub unsafe extern "C" fn apl_rt_builtin_fs_size(context: *mut NativeContext, _targets: *const *const AbiRecord) -> i32 {
    builtin(context, 1, |context, args| {
        if args[0].protection != Protection::Av {
            return Err("refusing secret filesystem path".to_owned());
        }
        let path = native_str(&args[0], "fs::size path")?;
        let size = if path.starts_with(RESOURCE_URI_PREFIX) {
            resource_uri_name(&path)
                .ok()
                .and_then(|name| context.resources.read(&name))
                .and_then(|value| i64::try_from(value.len()).ok())
        } else {
            fs::metadata(path).ok().and_then(|metadata| i64::try_from(metadata.len()).ok())
        };
        Ok(match size {
            Some(size) => Value::new(Data::Int(size), Protection::Av),
            None => Value::none(Protection::Av),
        })
    })
}

#[no_mangle]
pub unsafe extern "C" fn apl_rt_builtin_fs_rename(context: *mut NativeContext, _targets: *const *const AbiRecord) -> i32 {
    builtin(context, 2, |_, args| {
        if args[0].protection != Protection::Av || args[1].protection != Protection::Av {
            return Err("refusing secret filesystem path".to_owned());
        }
        let source = native_str(&args[0], "fs::rename source")?;
        let target = native_str(&args[1], "fs::rename target")?;
        Ok(Value::new(Data::Bool(fs::rename(source, target).is_ok()), Protection::Av))
    })
}

#[no_mangle]
pub unsafe extern "C" fn apl_rt_builtin_fs_remove_all(context: *mut NativeContext, _targets: *const *const AbiRecord) -> i32 {
    builtin(context, 1, |_, args| {
        if args[0].protection != Protection::Av {
            return Err("refusing secret filesystem path".to_owned());
        }
        let path = native_str(&args[0], "fs::remove_all path")?;
        let result = match fs::metadata(&path) {
            Ok(metadata) if metadata.is_dir() => fs::remove_dir_all(path),
            Ok(_) => fs::remove_file(path),
            Err(error) => Err(error),
        };
        Ok(Value::new(Data::Bool(result.is_ok()), Protection::Av))
    })
}

#[no_mangle]
pub unsafe extern "C" fn apl_rt_builtin_fs_remove(context: *mut NativeContext, _targets: *const *const AbiRecord) -> i32 {
    builtin(context, 1, |_, args| {
        if args[0].protection != Protection::Av {
            return Err("refusing secret filesystem path".to_owned());
        }
        let path = native_str(&args[0], "fs::remove path")?;
        Ok(Value::new(Data::Bool(fs::remove_file(path).is_ok()), Protection::Av))
    })
}

#[no_mangle]
pub unsafe extern "C" fn apl_rt_builtin_process_run(
    context: *mut NativeContext,
    _targets: *const *const AbiRecord,
) -> i32 {
    builtin(context, 4, |_, args| {
        for (index, arg) in args.iter().enumerate() {
            if arg.protection != Protection::Av {
                return Err(format!("refusing secret process argument {}", index + 1));
            }
        }
        let program = native_str(&args[0], "process::run program")?;
        let arguments = native_string_list(&args[1], "process::run arguments")?;
        let input = native_str(&args[2], "process::run input")?;
        let working_directory = native_str(&args[3], "process::run working_directory")?;
        let mut command = Command::new(program);
        command.args(arguments);
        if !working_directory.is_empty() {
            command.current_dir(working_directory);
        }
        if input.is_empty() {
            command.stdin(Stdio::null());
        } else {
            command.stdin(Stdio::piped());
        }
        command.stdout(Stdio::piped()).stderr(Stdio::piped());
        let mut child = command
            .spawn()
            .map_err(|error| format!("process::run failed to start process: {error}"))?;
        if !input.is_empty() {
            if let Some(mut stdin) = child.stdin.take() {
                stdin
                    .write_all(input.as_bytes())
                    .map_err(|error| format!("process::run failed to write stdin: {error}"))?;
            }
        }
        let output = child
            .wait_with_output()
            .map_err(|error| format!("process::run failed to wait for process: {error}"))?;
        let code = output.status.code().unwrap_or(-1) as i64;
        Ok(Value::list(vec![
            Value::new(Data::Int(code), Protection::Av),
            Value::str(String::from_utf8_lossy(&output.stdout).into_owned()),
            Value::str(String::from_utf8_lossy(&output.stderr).into_owned()),
        ]))
    })
}

#[no_mangle]
pub unsafe extern "C" fn apl_rt_builtin_timer_start(
    context_ptr: *mut NativeContext,
    _targets: *const *const AbiRecord,
) -> i32 {
    operation(context_ptr, |context| {
        context.timer.start()?;
        context
            .stack
            .push(Value::new(Data::Bool(true), Protection::Av));
        Ok(())
    })
}

#[no_mangle]
pub unsafe extern "C" fn apl_rt_builtin_timer_stop(
    context_ptr: *mut NativeContext,
    _targets: *const *const AbiRecord,
) -> i32 {
    operation(context_ptr, |context| {
        context.timer.stop()?;
        context
            .stack
            .push(Value::new(Data::Bool(true), Protection::Av));
        Ok(())
    })
}

#[no_mangle]
pub unsafe extern "C" fn apl_rt_builtin_timer_elapsed(
    context_ptr: *mut NativeContext,
    _targets: *const *const AbiRecord,
) -> i32 {
    operation(context_ptr, |context| {
        let elapsed = context.timer.elapsed()?.as_secs_f64();
        context
            .stack
            .push(Value::new(Data::Float(elapsed), Protection::Av));
        Ok(())
    })
}

#[no_mangle]
pub unsafe extern "C" fn apl_rt_builtin_now_utc(
    context_ptr: *mut NativeContext,
    _targets: *const *const AbiRecord,
) -> i32 {
    operation(context_ptr, |context| {
        let fields = utc_datetime_fields()?
            .into_iter()
            .map(|field| Value::new(Data::Int(field), Protection::Av))
            .collect();
        context.stack.push(Value::list(fields));
        Ok(())
    })
}

#[no_mangle]
pub unsafe extern "C" fn apl_rt_builtin_raw_malloc(
    context: *mut NativeContext,
    _targets: *const *const AbiRecord,
) -> i32 {
    builtin(context, 1, |context, args| {
        let size = native_int(&args[0], "memory::malloc size")?;
        Ok(native_descriptor(context.raw_memory.malloc(size)?))
    })
}

#[no_mangle]
pub unsafe extern "C" fn apl_rt_builtin_raw_realloc(
    context: *mut NativeContext,
    _targets: *const *const AbiRecord,
) -> i32 {
    builtin(context, 2, |context, args| {
        let id = native_pointer_id(&context.raw_memory, &args[0])?;
        let size = native_int(&args[1], "memory::realloc size")?;
        Ok(native_descriptor(context.raw_memory.realloc(id, size)?))
    })
}

#[no_mangle]
pub unsafe extern "C" fn apl_rt_builtin_raw_load(
    context: *mut NativeContext,
    _targets: *const *const AbiRecord,
) -> i32 {
    builtin(context, 4, |context, args| {
        let address = native_int(&args[0], "memory::load address")?;
        let size = native_int(&args[1], "memory::load size")?;
        let permissions = native_str(&args[2], "memory::load permissions")?;
        let signature = native_signature(&args[3])?;
        Ok(native_descriptor(context.raw_memory.load(
            address,
            size,
            &permissions,
            signature,
        )?))
    })
}

#[no_mangle]
pub unsafe extern "C" fn apl_rt_builtin_raw_mark(
    context: *mut NativeContext,
    _targets: *const *const AbiRecord,
) -> i32 {
    builtin(context, 1, |context, args| {
        let id = native_pointer_id(&context.raw_memory, &args[0])?;
        context.raw_memory.mark(id)?;
        Ok(Value::new(Data::Bool(true), Protection::Av))
    })
}

#[no_mangle]
pub unsafe extern "C" fn apl_rt_builtin_raw_free(
    context: *mut NativeContext,
    _targets: *const *const AbiRecord,
) -> i32 {
    builtin(context, 0, |context, _| {
        Ok(Value::new(
            Data::Int(context.raw_memory.free_pending() as i64),
            Protection::Av,
        ))
    })
}

#[no_mangle]
pub unsafe extern "C" fn apl_rt_builtin_raw_where(
    context_ptr: *mut NativeContext,
    targets: *const *const AbiRecord,
) -> i32 {
    let source_name = match target_name(targets, 0) {
        Ok(name) => name,
        Err(error) => return context(context_ptr).map_or(-1, |ctx| ctx.fail(error)),
    };
    builtin(context_ptr, 2, |context, args| {
        let selector = native_int(&args[1], "memory::where selector")?;
        match selector {
            0 => {
                let id = native_pointer_id(&context.raw_memory, &args[0])?;
                Ok(Value::new(
                    Data::Int(context.raw_memory.descriptor(id)?.address),
                    Protection::Av,
                ))
            }
            1 => Ok(Value::new(
                Data::Int(native_pointer_id(&context.raw_memory, &args[0])?),
                Protection::Av,
            )),
            2 => Ok(source_name
                .map(Value::str)
                .unwrap_or_else(|| Value::none(Protection::Av))),
            3 => Ok(args[0].clone()),
            _ => Err("memory::where selector must be 0, 1, 2, or 3".to_owned()),
        }
    })
}

#[no_mangle]
pub unsafe extern "C" fn apl_rt_builtin_raw_read(
    context: *mut NativeContext,
    _targets: *const *const AbiRecord,
) -> i32 {
    builtin(context, 3, |context, args| {
        let id = native_pointer_id(&context.raw_memory, &args[0])?;
        let offset = native_int(&args[1], "memory::read offset")?;
        let count = native_int(&args[2], "memory::read count")?;
        Ok(Value::new(
            Data::Bytes(context.raw_memory.read(id, offset, count)?),
            Protection::Av,
        ))
    })
}

#[no_mangle]
pub unsafe extern "C" fn apl_rt_builtin_raw_write(
    context: *mut NativeContext,
    _targets: *const *const AbiRecord,
) -> i32 {
    builtin(context, 3, |context, args| {
        let id = native_pointer_id(&context.raw_memory, &args[0])?;
        let offset = native_int(&args[1], "memory::write offset")?;
        let Data::Bytes(bytes) = &args[2].data else {
            return Err("memory::write value must be Bytes".to_owned());
        };
        context.raw_memory.write(id, offset, bytes)?;
        Ok(Value::new(Data::Bool(true), Protection::Av))
    })
}

#[no_mangle]
pub unsafe extern "C" fn apl_rt_builtin_raw_write_le(
    context: *mut NativeContext,
    _targets: *const *const AbiRecord,
) -> i32 {
    builtin(context, 4, |context, args| {
        let id = native_pointer_id(&context.raw_memory, &args[0])?;
        let offset = native_int(&args[1], "memory::write_le offset")?;
        let value = native_int(&args[2], "memory::write_le value")?;
        let width = match native_int(&args[3], "memory::write_le width")? {
            1 | 2 | 4 | 8 => native_int(&args[3], "memory::write_le width")? as usize,
            _ => return Err("memory::write_le width must be 1, 2, 4, or 8".to_owned()),
        };
        let encoded = value.to_le_bytes();
        context.raw_memory.write(id, offset, &encoded[..width])?;
        Ok(Value::new(Data::Bool(true), Protection::Av))
    })
}

#[no_mangle]
pub unsafe extern "C" fn apl_rt_builtin_raw_call(
    context: *mut NativeContext,
    _targets: *const *const AbiRecord,
) -> i32 {
    builtin(context, 2, |context, args| {
        let id = native_pointer_id(&context.raw_memory, &args[0])?;
        let call_args = native_call_arguments(&context.raw_memory, &args[1])?;
        Ok(Value::new(
            Data::Int(context.raw_memory.call(id, &call_args)?),
            Protection::Av,
        ))
    })
}

#[no_mangle]
pub unsafe extern "C" fn apl_rt_builtin_raw_scope_enter(
    context: *mut NativeContext,
    _targets: *const *const AbiRecord,
) -> i32 {
    builtin(context, 1, |context, args| {
        context
            .raw_memory
            .enter_scope(native_scope_policy(&args[0])?);
        Ok(Value::new(Data::Bool(true), Protection::Av))
    })
}

#[no_mangle]
pub unsafe extern "C" fn apl_rt_builtin_raw_scope_exit(
    context: *mut NativeContext,
    _targets: *const *const AbiRecord,
) -> i32 {
    builtin(context, 0, |context, _| {
        let roots = context.raw_memory_roots();
        Ok(Value::new(
            Data::Int(context.raw_memory.exit_scope(&roots)? as i64),
            Protection::Av,
        ))
    })
}

#[no_mangle]
pub unsafe extern "C" fn apl_rt_builtin_raw_scope_leave(
    context: *mut NativeContext,
    _targets: *const *const AbiRecord,
) -> i32 {
    builtin(context, 1, |context, args| {
        let value = args[0].clone();
        let mut roots = context.raw_memory_roots();
        collect_native_pointer_roots(&value, &mut roots);
        context.raw_memory.exit_scope(&roots)?;
        Ok(value)
    })
}

#[no_mangle]
pub unsafe extern "C" fn apl_rt_builtin_get(
    context: *mut NativeContext,
    _targets: *const *const AbiRecord,
) -> i32 {
    builtin(context, 2, |_, args| {
        Ok(eval_index(args[0].clone(), args[1].clone()))
    })
}

#[no_mangle]
pub unsafe extern "C" fn apl_rt_builtin_get_named(
    context: *mut NativeContext,
    target_name: *const AbiRecord,
    index_name: *const AbiRecord,
) -> i32 {
    operation(context, |context| {
        let target_name = record_name(target_name)?;
        let index_name = record_name(index_name)?;
        let target = context.lookup(&target_name)?;
        let index = context.lookup(&index_name)?;
        context.stack.push(eval_index(target, index));
        Ok(())
    })
}

/// Fast path for get(list, index + literal). A zero result leaves the VM stack
/// untouched so the original instruction sequence can handle other value types.
#[no_mangle]
pub unsafe extern "C" fn apl_rt_public_list_get_offset(
    context_ptr: *mut NativeContext,
    list_record: *const AbiRecord,
    index_record: *const AbiRecord,
    offset_record: *const AbiRecord,
) -> i32 {
    let Ok(context) = context(context_ptr) else {
        return 0;
    };
    if !matches!(context.termination, Termination::Running) {
        return 0;
    }
    let (Ok(list_name), Ok(index_name), Ok(offset_value)) = (
        record_name_view(list_record),
        record_name_view(index_record),
        record_value(offset_record),
    ) else {
        return 0;
    };
    let Data::Int(offset) = offset_value.data else {
        return 0;
    };
    let Some(list) = context.lookup_borrowed(list_name) else {
        return 0;
    };
    let Data::List(values) = &list.data else {
        return 0;
    };
    if list.protection != Protection::Av {
        return 0;
    }
    let Some(index) = context.lookup_borrowed(index_name) else {
        return 0;
    };
    let Data::Int(index_value) = index.data else {
        return 0;
    };
    if index.protection != Protection::Av {
        return 0;
    }
    let Some(index_value) = index_value.checked_add(offset) else {
        return 0;
    };
    let selected = resolve_index(values.len(), index_value)
        .and_then(|position| values.get(position));
    if selected.is_some_and(|value| value.effective_protection() != Protection::Av) {
        return 0;
    }
    let result = selected.cloned().unwrap_or_else(|| Value::none(Protection::Av));
    context.stack.push(result);
    1
}

#[no_mangle]
pub unsafe extern "C" fn apl_rt_builtin_get_default(context: *mut NativeContext, _targets: *const *const AbiRecord) -> i32 {
    builtin(context, 3, |_, args| {
        let protection = args[0].protection.max(args[1].effective_protection()).max(args[2].effective_protection());
        let present = match &args[0].data {
            Data::List(values) => resolve_value_index(values.len(), &args[1]).is_some(),
            Data::Dict(dictionary) => dictionary_key(&args[1]).ok().and_then(|key| dictionary.entries.get(&key)).and_then(|entry| dictionary.depth.checked_add(entry.depth).and_then(|depth| entry.values.get(depth))).is_some(),
            _ => false,
        };
        let value = if present { eval_index(args[0].clone(), args[1].clone()) } else { args[2].clone() };
        if present {
            Ok(value)
        } else {
            Ok(value.with_protection(protection))
        }
    })
}

#[no_mangle]
pub unsafe extern "C" fn apl_rt_builtin_del(context_ptr: *mut NativeContext, targets: *const *const AbiRecord) -> i32 {
    let name = match target_name(targets, 0) {
        Ok(Some(name)) => name,
        _ => return context(context_ptr).map_or(-1, |ctx| ctx.fail("del expects list name")),
    };
    builtin(context_ptr, 2, |context, args| {
        let list = context.mutate_list(&name)?;
        let protection = list.protection.max(args[1].protection);
        let Data::List(values) = &mut list.data else { return Err("del requires List".to_owned()); };
        let index = resolve_value_index(values.len(), &args[1]).ok_or_else(|| "del index out of bounds or invalid".to_owned())?;
        let value = Rc::make_mut(values).remove(index).with_protection(protection);
        list.refresh_list_protection();
        list.protection = list.protection.max(protection);
        Ok(value)
    })
}

#[no_mangle]
pub unsafe extern "C" fn apl_rt_builtin_split(
    context: *mut NativeContext,
    _targets: *const *const AbiRecord,
) -> i32 {
    builtin(context, 2, |_, args| {
        let protection = args[0].protection.max(args[1].protection);
        let (Data::Str(value), Data::Str(separator)) = (&args[0].data, &args[1].data) else {
            return Ok(Value::none(protection));
        };
        if separator.as_str().is_empty() {
            return Ok(Value::none(protection));
        }
        Ok(Value::list(
            value
                .as_str()
                .split(separator.as_str())
                .map(|part| Value::str(part).with_protection(protection))
                .collect(),
        ))
    })
}

#[no_mangle]
pub unsafe extern "C" fn apl_rt_builtin_join(
    context: *mut NativeContext,
    _targets: *const *const AbiRecord,
) -> i32 {
    builtin(context, 2, |_, args| {
        let protection = args[0].protection.max(args[1].protection);
        let (Data::List(values), Data::Str(separator)) = (&args[0].data, &args[1].data) else {
            return Ok(Value::none(protection));
        };
        let mut parts = Vec::with_capacity(values.len());
        for value in values.iter() {
            let Data::Str(value) = &value.data else {
                return Ok(Value::none(protection));
            };
            parts.push(value.as_str());
        }
        Ok(Value::str(parts.join(separator.as_str())).with_protection(protection))
    })
}

#[no_mangle]
pub unsafe extern "C" fn apl_rt_builtin_contains(
    context: *mut NativeContext,
    _targets: *const *const AbiRecord,
) -> i32 {
    builtin(context, 2, |_, args| {
        let protection = args[0].protection.max(args[1].protection);
        let (Data::Str(value), Data::Str(needle)) = (&args[0].data, &args[1].data) else {
            return Ok(Value::none(protection));
        };
        Ok(Value::new(
            Data::Bool(value.as_str().contains(needle.as_str())),
            protection,
        ))
    })
}

#[no_mangle]
pub unsafe extern "C" fn apl_rt_builtin_pow(
    context: *mut NativeContext,
    _targets: *const *const AbiRecord,
) -> i32 {
    builtin(context, 2, |_, args| {
        let protection = args[0].protection.max(args[1].protection);
        let data = match (args[0].data.clone(), args[1].data.clone()) {
            (Data::Int(base), Data::Int(exponent)) if exponent >= 0 => u32::try_from(exponent)
                .ok()
                .and_then(|exponent| base.checked_pow(exponent))
                .map(Data::Int),
            (Data::Float(base), Data::Int(exponent)) if exponent >= 0 => i32::try_from(exponent)
                .ok()
                .map(|exponent| Data::Float(base.powi(exponent))),
            (Data::Int(base), Data::Float(exponent)) => real_power(base as f64, exponent).map(Data::Float),
            (Data::Float(base), Data::Float(exponent)) => real_power(base, exponent).map(Data::Float),
            _ => None,
        };
        Ok(data
            .map(|data| Value::new(data, protection))
            .unwrap_or_else(|| Value::none(protection)))
    })
}

#[no_mangle]
pub unsafe extern "C" fn apl_rt_builtin_add(
    context_ptr: *mut NativeContext,
    targets: *const *const AbiRecord,
) -> i32 {
    let name = match target_name(targets, 0) {
        Ok(Some(name)) => name,
        Ok(None) => {
            return context(context_ptr).map_or(-1, |ctx| ctx.fail("add expects list name"))
        }
        Err(error) => return context(context_ptr).map_or(-1, |ctx| ctx.fail(error)),
    };
    builtin(context_ptr, 2, |context, mut args| {
        let value = args.pop().unwrap().stored();
        drop(args);
        let list = context.mutate_list(&name)?;
        let Data::List(values) = &mut list.data else {
            return Err(format!("`{name}` is not a list"));
        };
        list.protection = list.protection.max(value.effective_protection());
        Rc::make_mut(values).push(value);
        Ok(Value::none(Protection::Av))
    })
}

#[no_mangle]
pub unsafe extern "C" fn apl_rt_builtin_dict_new(context: *mut NativeContext, _targets: *const *const AbiRecord) -> i32 {
    builtin(context, 1, |_, args| {
        let Data::List(entries) = &args[0].data else { return Err("dict_new requires entry descriptors".into()); };
        let mut dictionary = Dictionary::default();
        let mut protection = Protection::Av;
        for descriptor in entries.iter() {
            let Data::List(parts) = &descriptor.data else { return Err("invalid dict entry descriptor".into()); };
            if parts.len() != 4 { return Err("invalid dict entry descriptor".into()); }
            let key = dictionary_key(&parts[0])?;
            protection = protection.max(parts[0].effective_protection());
            let value_type = native_str(&parts[1], "dict entry type")?.to_owned();
            if !["Int", "Float", "Bool", "Str", "Bytes", "Json", "List", "Dict"].contains(&value_type.as_str()) {
                return Err("invalid dict entry type".into());
            }
            let entry_protection = match native_str(&parts[2], "dict entry protection")?.as_str() {
                "AV" => Protection::Av, "ASV" => Protection::Asv, "SASV" => Protection::Sasv,
                _ => return Err("invalid dict entry protection".into()),
            };
            let Data::List(values) = &parts[3].data else { return Err("dict entry requires values".into()); };
            if values.is_empty() { return Err("dict entry requires a base value".into()); }
            let mut entry = DictionaryEntry { value_type, protection: entry_protection, values: Vec::new(), depth: 0 };
            for value in values.iter() { entry.values.push(dictionary_store(&entry, value.clone())?); }
            if dictionary.entries.insert(key, entry).is_some() { return Err("duplicate dict key".into()); }
        }
        Ok(Value::new(Data::Dict(Rc::new(dictionary)), protection))
    })
}

#[no_mangle]
pub unsafe extern "C" fn apl_rt_builtin_dict_index_named(context: *mut NativeContext, _targets: *const *const AbiRecord) -> i32 {
    builtin(context, 2, |context, args| {
        let index = if matches!(args[0].data, Data::Dict(_)) { args[1].clone() }
            else { context.lookup(&native_str(&args[1], "index name")?)? };
        Ok(eval_index(args[0].clone(), index))
    })
}

unsafe fn dictionary_mutation(context: *mut NativeContext, targets: *const *const AbiRecord, operation: &str) -> i32 {
    let name = match target_name(targets, 0) {
        Ok(Some(name)) => name,
        _ => return self::context(context).map_or(-1, |ctx| ctx.fail("dict mutation requires a named Dict")),
    };
    let expected = match operation {
        "lock" | "unlock" => 1,
        "lockIt" | "unlockIt" => 2,
        _ => 3,
    };
    builtin(context, expected, |context, args| {
        let target = context.mutate_list(&name)?;
        let Data::Dict(dictionary) = &mut target.data else { return Err("dict mutation requires Dict".into()); };
        let dictionary = Rc::make_mut(dictionary);
        if operation == "lock" {
            dictionary.depth = dictionary.depth.checked_add(1).ok_or("dict lock depth overflow")?;
        } else if operation == "unlock" {
            dictionary.depth = dictionary.depth.checked_sub(1).ok_or("dict is not locked")?;
        } else if operation == "lockIt" || operation == "unlockIt" {
            let key_value = &args[1];
            let key_protection = key_value.effective_protection();
            let key = dictionary_key(key_value)?;
            let entry = dictionary.entries.get_mut(&key).ok_or_else(|| format!("unknown dict key {key:?}"))?;
            if operation == "lockIt" {
                entry.depth = entry.depth.checked_add(1).ok_or("dict key lock depth overflow")?;
            } else {
                entry.depth = entry.depth.checked_sub(1).ok_or_else(|| format!("dict key {key:?} is not locked"))?;
            }
            target.protection = target.protection.max(key_protection);
        } else {
            let key = &args[1];
            let value = args[2].clone().stored();
            let key_protection = key.effective_protection();
            let key = dictionary_key(key)?;
            let global_depth = dictionary.depth;
            if let Some(entry) = dictionary.entries.get_mut(&key) {
                let value = dictionary_store(entry, value)?;
                if operation == "reserve" { entry.values.push(value); }
                else {
                    let active_depth = global_depth.checked_add(entry.depth).ok_or("dict lock depth overflow")?;
                    *entry.values.get_mut(active_depth).ok_or("dict reserve is missing; append it with reserve")? = value;
                }
            } else {
                if operation == "reserve" { return Err("unknown dict key".into()); }
                if global_depth != 0 { return Err("cannot add a dict key while locked".into()); }
                let value_type = dictionary_value_type(&value).to_owned();
                if value_type == "None" { return Err("new dict key needs a typed value".into()); }
                dictionary.entries.insert(key, DictionaryEntry { value_type, protection: value.effective_protection(), values: vec![value], depth: 0 });
            }
            target.protection = target.protection.max(key_protection);
        }
        Ok(Value::none(Protection::Av))
    })
}

#[no_mangle]
pub unsafe extern "C" fn apl_rt_builtin_keypl(context: *mut NativeContext, targets: *const *const AbiRecord) -> i32 { dictionary_mutation(context, targets, "keypl") }
#[no_mangle]
pub unsafe extern "C" fn apl_rt_builtin_reserve(context: *mut NativeContext, targets: *const *const AbiRecord) -> i32 { dictionary_mutation(context, targets, "reserve") }
#[no_mangle]
pub unsafe extern "C" fn apl_rt_builtin_lock(context: *mut NativeContext, targets: *const *const AbiRecord) -> i32 { dictionary_mutation(context, targets, "lock") }
#[no_mangle]
pub unsafe extern "C" fn apl_rt_builtin_unlock(context: *mut NativeContext, targets: *const *const AbiRecord) -> i32 { dictionary_mutation(context, targets, "unlock") }
#[no_mangle]
#[allow(non_snake_case)]
pub unsafe extern "C" fn apl_rt_builtin_lockIt(context: *mut NativeContext, targets: *const *const AbiRecord) -> i32 { dictionary_mutation(context, targets, "lockIt") }
#[no_mangle]
#[allow(non_snake_case)]
pub unsafe extern "C" fn apl_rt_builtin_unlockIt(context: *mut NativeContext, targets: *const *const AbiRecord) -> i32 { dictionary_mutation(context, targets, "unlockIt") }

#[no_mangle]
pub unsafe extern "C" fn apl_rt_builtin_set(
    context_ptr: *mut NativeContext,
    targets: *const *const AbiRecord,
) -> i32 {
    let name = match target_name(targets, 0) {
        Ok(Some(name)) => name,
        Ok(None) => {
            return context(context_ptr).map_or(-1, |ctx| ctx.fail("set expects list name"))
        }
        Err(error) => return context(context_ptr).map_or(-1, |ctx| ctx.fail(error)),
    };
    builtin(context_ptr, 3, |context, mut args| {
        let value = args.pop().unwrap().stored();
        let index = args.pop().unwrap();
        drop(args);
        let list = context.mutate_list(&name)?;
        if !matches!(&list.data, Data::List(_)) {
            return Err(format!("`{name}` is not a list"));
        }
        if !replace_list_value(list, index, value) {
            return Err("set index out of bounds or invalid".to_owned());
        }
        Ok(Value::none(Protection::Av))
    })
}

#[no_mangle]
pub unsafe extern "C" fn apl_rt_builtin_len(
    context: *mut NativeContext,
    _targets: *const *const AbiRecord,
) -> i32 {
    builtin(context, 1, |_, args| {
        let protection = args[0].protection;
        let length = match &args[0].data {
            Data::Str(value) => value.chars.len(),
            Data::Bytes(value) => value.len(),
            Data::List(values) => values.len(),
            _ => return Ok(Value::none(protection)),
        };
        Ok(Value::new(Data::Int(length as i64), protection))
    })
}

#[no_mangle]
pub unsafe extern "C" fn apl_rt_builtin_typeof(
    context: *mut NativeContext,
    _targets: *const *const AbiRecord,
) -> i32 {
    builtin(context, 1, |_, args| {
        let target = &args[0];
        let type_name = match &target.data {
            Data::FromEnd(_) => "Index",
            Data::Int(_) => "Int",
            Data::Float(_) => "Float",
            Data::Bool(_) => "Bool",
            Data::Str(_) => "Str",
            Data::Bytes(_) => "Bytes",
            Data::Json(_) => "Json",
            Data::List(_) => "List",
            Data::Dict(_) => "Dict",
            Data::None => "NONE",
        };
        Ok(Value::str(type_name).with_protection(target.effective_protection()))
    })
}

#[no_mangle]
pub unsafe extern "C" fn apl_rt_builtin_ord(
    context: *mut NativeContext,
    _targets: *const *const AbiRecord,
) -> i32 {
    builtin(context, 1, |_, args| {
        let protection = args[0].protection;
        let Data::Str(value) = &args[0].data else {
            return Ok(Value::none(protection));
        };
        Ok(value
            .chars
            .first()
            .copied()
            .map(|value| Value::new(Data::Int(i64::from(u32::from(value))), protection))
            .unwrap_or_else(|| Value::none(protection)))
    })
}

#[no_mangle]
pub unsafe extern "C" fn apl_rt_builtin_char(
    context: *mut NativeContext,
    _targets: *const *const AbiRecord,
) -> i32 {
    builtin(context, 1, |_, args| {
        let protection = args[0].protection;
        let Data::Int(value) = args[0].data else {
            return Ok(Value::none(protection));
        };
        Ok(u32::try_from(value)
            .ok()
            .and_then(char::from_u32)
            .map(|value| Value::str(value.to_string()).with_protection(protection))
            .unwrap_or_else(|| Value::none(protection)))
    })
}

#[no_mangle]
pub unsafe extern "C" fn apl_rt_builtin_pop(
    context_ptr: *mut NativeContext,
    targets: *const *const AbiRecord,
) -> i32 {
    let name = match target_name(targets, 0) {
        Ok(Some(name)) => name,
        Ok(None) => {
            return context(context_ptr).map_or(-1, |ctx| ctx.fail("pop expects list name"))
        }
        Err(error) => return context(context_ptr).map_or(-1, |ctx| ctx.fail(error)),
    };
    builtin(context_ptr, 1, |context, args| {
        drop(args);
        let list = context.mutate_list(&name)?;
        let protection = list.protection;
        let Data::List(values) = &mut list.data else {
            return Ok(Value::none(protection));
        };
        let value = Rc::make_mut(values)
            .pop()
            .unwrap_or_else(|| Value::none(protection));
        list.refresh_list_protection();
        Ok(value)
    })
}

unsafe fn conversion_builtin(context: *mut NativeContext, value_type: ValueType) -> i32 {
    builtin(context, 1, |_, mut args| {
        Ok(args.remove(0).convert(value_type))
    })
}

macro_rules! conversion_export {
    ($name:ident, $type:ident) => {
        #[no_mangle]
        pub unsafe extern "C" fn $name(
            context: *mut NativeContext,
            _targets: *const *const AbiRecord,
        ) -> i32 {
            conversion_builtin(context, ValueType::$type)
        }
    };
}

conversion_export!(apl_rt_builtin_int, Int);
conversion_export!(apl_rt_builtin_float, Float);
conversion_export!(apl_rt_builtin_bool, Bool);
conversion_export!(apl_rt_builtin_str, Str);
conversion_export!(apl_rt_builtin_bytes, Bytes);
conversion_export!(apl_rt_builtin_json, Json);

#[no_mangle]
pub unsafe extern "C" fn apl_rt_builtin_encode(
    context: *mut NativeContext,
    _targets: *const *const AbiRecord,
) -> i32 {
    builtin(context, 2, |_, mut args| {
        let value = args.pop().expect("encode value argument");
        let target = native_str(&args[0], "encode target")?;
        if args[0].effective_protection() != Protection::Av {
            return Err("encode target must be public".to_owned());
        }
        encode_native_value(&target, value)
    })
}

fn encode_native_value(target: &str, value: Value) -> Result<Value, String> {
    let protection = value.effective_protection();
    match target.to_ascii_lowercase().as_str() {
        "str" | "utf8" => match value.data {
            Data::Bytes(bytes) => match String::from_utf8(bytes) {
                Ok(text) => Ok(Value::str(text).with_protection(protection)),
                Err(_) => Ok(Value::none(protection)),
            },
            _ => Ok(value.convert(ValueType::Str)),
        },
        "int" => Ok(value.convert(ValueType::Int)),
        "float" => Ok(value.convert(ValueType::Float)),
        "bool" => Ok(value.convert(ValueType::Bool)),
        "bytes" => Ok(value.convert(ValueType::Bytes)),
        "json" => Ok(value.convert(ValueType::Json)),
        _ => Err(format!("encode target must be Int, Float, Bool, Str, Bytes, Json, or utf8; got `{target}`")),
    }
}

macro_rules! hash_export {
    ($name:ident, $hash:ident) => {
        #[no_mangle]
        pub unsafe extern "C" fn $name(
            context: *mut NativeContext,
            _targets: *const *const AbiRecord,
        ) -> i32 {
            builtin(context, 1, |_, mut args| {
                let value = args.remove(0);
                let Data::Bytes(bytes) = value.data else {
                    return Err("hash input must be Bytes".to_owned());
                };
                let digest = $hash(&bytes);
                Ok(Value::new(Data::Bytes(digest), value.protection))
            })
        }
    };
}

hash_export!(apl_rt_builtin_sha1, sha1);
hash_export!(apl_rt_builtin_sha256, sha256);
hash_export!(apl_rt_builtin_sha512, sha512);
hash_export!(apl_rt_builtin_sha3_384, sha3_384);

#[no_mangle]
pub unsafe extern "C" fn apl_rt_list(context: *mut NativeContext, count: i64) -> i32 {
    operation(context, |context| {
        let count = usize::try_from(count).map_err(|_| "invalid list size".to_owned())?;
        let values = context.pop_values(count)?;
        context.stack.push(Value::list(values));
        Ok(())
    })
}

#[no_mangle]
pub unsafe extern "C" fn apl_rt_index(context: *mut NativeContext) -> i32 {
    operation(context, |context| {
        let index = context.pop()?;
        let target = context.pop()?;
        context.stack.push(eval_index(target, index));
        Ok(())
    })
}

#[no_mangle]
pub unsafe extern "C" fn apl_rt_slice(context: *mut NativeContext) -> i32 {
    operation(context, |context| {
        let step = context.pop()?;
        let end = context.pop()?;
        let start = context.pop()?;
        let target = context.pop()?;
        if matches!(step.data, Data::Int(0)) {
            return Err("zero slice step".to_owned());
        }
        context.stack.push(eval_slice(target, start, end, step));
        Ok(())
    })
}

#[no_mangle]
pub unsafe extern "C" fn apl_rt_self(context: *mut NativeContext, name: *const AbiRecord) -> i32 {
    operation(context, |context| {
        let name = record_name(name)?;
        let slot = context
            .absolute
            .get(&name)
            .ok_or_else(|| format!("unknown absolute variable `{name}`"))?;
        context.stack.push(Value::new(
            Data::Bool(slot.current.data == slot.initial.data),
            slot.protection,
        ));
        Ok(())
    })
}

#[no_mangle]
pub unsafe extern "C" fn apl_rt_tag(context: *mut NativeContext, protection: i64) -> i32 {
    operation(context, |context| {
        let protection = Protection::from_id(protection)?;
        let value = context.pop()?;
        if value.effective_protection() > protection {
            return Err("refusing to downgrade list element protection".to_owned());
        }
        context.stack.push(value.with_protection(protection));
        Ok(())
    })
}

fn declaration_type(id: i64) -> Result<(ValueType, Protection), String> {
    if !(0..18).contains(&id) {
        return Err(format!("invalid declaration type id `{id}`"));
    }
    let protection = Protection::from_id(id / 6)?;
    let value_type = match id % 6 {
        0 => ValueType::Int,
        1 => ValueType::Float,
        2 => ValueType::Bool,
        3 => ValueType::Str,
        4 => ValueType::Bytes,
        _ => ValueType::Json,
    };
    Ok((value_type, protection))
}

#[no_mangle]
pub unsafe extern "C" fn apl_rt_declare(
    context: *mut NativeContext,
    type_id: i64,
    name: *const AbiRecord,
) -> i32 {
    operation(context, |context| {
        let name = record_name(name)?;
        let (value_type, protection) = declaration_type(type_id)?;
        let mut value = context.pop()?;
        if value.effective_protection() > protection {
            return Err("refusing to downgrade declaration protection".to_owned());
        }
        if value.direct_input {
            value = value.convert(value_type);
        } else if !value.matches_type(value_type) && !matches!(value.data, Data::None) {
            value = Value::none(protection);
        }
        value = value.with_protection(protection).stored();
        context.declare_absolute(
            name,
            AbsoluteSlot {
                value_type,
                protection,
                initial: value.clone(),
                current: value,
            },
        );
        Ok(())
    })
}

#[no_mangle]
pub unsafe extern "C" fn apl_rt_declare_list(
    context: *mut NativeContext,
    name: *const AbiRecord,
) -> i32 {
    operation(context, |context| {
        let name = record_name(name)?;
        let value = context.pop()?.stored();
        if !matches!(value.data, Data::List(_)) {
            return Err("list declaration received non-list value".to_owned());
        }
        // Lists follow lexical scopes just like VTime values.  Keeping them
        // in a process-wide map made every recursive frame named `items`
        // overwrite the same list and caused exponential growth while calls
        // returned.
        context.declare_vtime(name, value);
        Ok(())
    })
}

#[no_mangle]
pub unsafe extern "C" fn apl_rt_declare_vtime(
    context: *mut NativeContext,
    name: *const AbiRecord,
) -> i32 {
    operation(context, |context| {
        let name = record_name(name)?;
        let value = context.pop()?;
        context.declare_vtime(name, value);
        Ok(())
    })
}

#[no_mangle]
pub unsafe extern "C" fn apl_rt_assign(
    context: *mut NativeContext,
    name: *const AbiRecord,
    operator: i64,
) -> i32 {
    operation(context, |context| {
        let name = record_name(name)?;
        let right = context.pop()?;
        let value = if operator == 0 {
            right
        } else if (1..=5).contains(&operator) {
            let current = context.lookup(&name)?;
            let binary_operator = if operator == 5 { 13 } else { operator + 7 };
            eval_binary(binary_operator, current, right)?
        } else {
            return Err(format!("invalid assignment operator id `{operator}`"));
        };
        context.assign_existing(&name, value)
    })
}

/// Returns a short-lived pointer for a public AVInt literal update. Generated
/// code must finish the arithmetic and store before making another runtime call.
/// A null pointer sends the generated code through the ordinary assignment path.
#[no_mangle]
pub unsafe extern "C" fn apl_rt_public_int_literal_slot(
    context_ptr: *mut NativeContext,
    name_record: *const AbiRecord,
    literal_record: *const AbiRecord,
) -> *mut i64 {
    let Ok(context) = context(context_ptr) else {
        return ptr::null_mut();
    };
    if !matches!(context.termination, Termination::Running)
        || literal_record.is_null()
        || (*literal_record).kind != 1
        || (*literal_record).length != 8
    {
        return ptr::null_mut();
    }
    let Ok(name) = record_name_view(name_record) else {
        return ptr::null_mut();
    };
    if context.scopes.iter().rev().any(|scope| scope.contains_key(name)) {
        return ptr::null_mut();
    }
    let Some(slot) = context.absolute.get_mut(name) else {
        return ptr::null_mut();
    };
    if slot.value_type != ValueType::Int || slot.protection != Protection::Av {
        return ptr::null_mut();
    }
    if slot.current.protection != Protection::Av {
        return ptr::null_mut();
    }
    let Data::Int(value) = &mut slot.current.data else {
        return ptr::null_mut();
    };
    value as *mut i64
}

/// Returns the branch status for a comparison of two public AVInt values:
/// zero for true, one for false, and -2 when generated code must use the
/// ordinary stack-based comparison and its error checks.
#[no_mangle]
pub unsafe extern "C" fn apl_rt_public_int_compare_names(
    context_ptr: *mut NativeContext,
    left_record: *const AbiRecord,
    right_record: *const AbiRecord,
    operator: i64,
) -> i32 {
    let Ok(context) = context(context_ptr) else {
        return -2;
    };
    if !matches!(context.termination, Termination::Running) {
        return -2;
    }
    let (Ok(left_name), Ok(right_name)) =
        (record_name_view(left_record), record_name_view(right_record))
    else {
        return -2;
    };
    if context
        .scopes
        .iter()
        .rev()
        .any(|scope| scope.contains_key(left_name) || scope.contains_key(right_name))
    {
        return -2;
    }
    let (Some(left_slot), Some(right_slot)) =
        (context.absolute.get(left_name), context.absolute.get(right_name))
    else {
        return -2;
    };
    if left_slot.value_type != ValueType::Int
        || right_slot.value_type != ValueType::Int
        || left_slot.protection != Protection::Av
        || right_slot.protection != Protection::Av
        || left_slot.current.protection != Protection::Av
        || right_slot.current.protection != Protection::Av
    {
        return -2;
    }
    let (Data::Int(left), Data::Int(right)) =
        (&left_slot.current.data, &right_slot.current.data)
    else {
        return -2;
    };
    let result = match operator {
        0 => left == right,
        1 => left != right,
        2 => left > right,
        3 => left < right,
        4 => left >= right,
        5 => left <= right,
        _ => return -2,
    };
    i32::from(!result)
}

/// Executes a loop whose only body operation is a public integer literal
/// update. A zero result leaves the context untouched so generated code can
/// execute the original loop. One means the entire loop completed; -1 means
/// the same checked arithmetic error that the ordinary assignment would raise.
#[no_mangle]
pub unsafe extern "C" fn apl_rt_public_int_simple_loop(
    context_ptr: *mut NativeContext,
    records: *const *const AbiRecord,
    comparison: i64,
    assignment: i64,
) -> i32 {
    let Ok(context) = context(context_ptr) else {
        return 0;
    };
    if !matches!(context.termination, Termination::Running)
        || records.is_null()
        || !(0..=5).contains(&comparison)
        || !(1..=2).contains(&assignment)
    {
        return 0;
    }
    let counter_record = ptr::read(records);
    let bound_record = ptr::read(records.add(1));
    let step_record = ptr::read(records.add(2));
    let limit_record = ptr::read(records.add(3));
    let (Ok(counter_name), Ok(bound_name)) =
        (record_name_view(counter_record), record_name_view(bound_record))
    else {
        return 0;
    };
    if counter_name == bound_name
        || context.scopes.iter().rev().any(|scope| {
            scope.contains_key(counter_name) || scope.contains_key(bound_name)
        })
    {
        return 0;
    }
    let (Ok(step_value), Ok(limit_value)) =
        (record_value(step_record), record_value(limit_record))
    else {
        return 0;
    };
    let (Data::Int(step), Data::Int(iteration_limit)) = (step_value.data, limit_value.data)
    else {
        return 0;
    };
    if iteration_limit < -1 {
        return 0;
    }
    let Some(bound_slot) = context.absolute.get(bound_name) else {
        return 0;
    };
    if bound_slot.value_type != ValueType::Int
        || bound_slot.protection != Protection::Av
        || bound_slot.current.protection != Protection::Av
    {
        return 0;
    }
    let Data::Int(bound) = bound_slot.current.data else {
        return 0;
    };
    let Some(counter_slot) = context.absolute.get_mut(counter_name) else {
        return 0;
    };
    if counter_slot.value_type != ValueType::Int
        || counter_slot.protection != Protection::Av
        || counter_slot.current.protection != Protection::Av
    {
        return 0;
    }
    let Data::Int(mut counter) = counter_slot.current.data else {
        return 0;
    };
    let mut iterations = 0_i64;
    let mut overflow = false;
    loop {
        let condition = match comparison {
            0 => counter == bound,
            1 => counter != bound,
            2 => counter > bound,
            3 => counter < bound,
            4 => counter >= bound,
            _ => counter <= bound,
        };
        if !condition {
            break;
        }
        if iteration_limit != -1 {
            if iterations >= iteration_limit {
                break;
            }
            iterations += 1;
        }
        let next = if assignment == 1 {
            counter.checked_add(step)
        } else {
            counter.checked_sub(step)
        };
        let Some(next) = next else {
            overflow = true;
            break;
        };
        counter = next;
    }
    counter_slot.current.data = Data::Int(counter);
    if overflow {
        context.fail(if assignment == 1 {
            "integer overflow in add"
        } else {
            "integer overflow in sub"
        })
    } else {
        1
    }
}

#[no_mangle]
pub unsafe extern "C" fn apl_rt_info_assign(
    context: *mut NativeContext,
    type_target: *const AbiRecord,
    protection_target: *const AbiRecord,
    source: *const AbiRecord,
) -> i32 {
    operation(context, |context| {
        let type_target = record_name(type_target)?;
        let protection_target = record_name(protection_target)?;
        let source = record_name(source)?;
        let slot = context
            .absolute
            .get(&source)
            .ok_or_else(|| format!("unknown absolute variable `{source}`"))?;
        let type_name = slot.value_type.name();
        let protection_name = slot.protection.name();
        context.assign_existing(&type_target, Value::str(type_name))?;
        context.assign_existing(&protection_target, Value::str(protection_name))
    })
}

#[no_mangle]
pub unsafe extern "C" fn apl_rt_drop(context: *mut NativeContext) -> i32 {
    operation(context, |context| {
        context.pop()?;
        Ok(())
    })
}

#[no_mangle]
pub unsafe extern "C" fn apl_rt_secretup(
    context: *mut NativeContext,
    name: *const AbiRecord,
) -> i32 {
    operation(context, |context| {
        let name = record_name(name)?;
        let slot = context
            .absolute
            .get_mut(&name)
            .ok_or_else(|| format!("unknown absolute variable `{name}`"))?;
        slot.protection = match slot.protection {
            Protection::Av => Protection::Asv,
            Protection::Asv => Protection::Sasv,
            Protection::Sasv => return Err(format!("`{name}` is already SASV")),
        };
        slot.initial.protection = slot.protection;
        slot.current.protection = slot.protection;
        Ok(())
    })
}

#[no_mangle]
pub unsafe extern "C" fn apl_rt_out(context: *mut NativeContext) -> i32 {
    operation(context, |context| {
        let value = context.pop()?;
        if value.effective_protection() != Protection::Av {
            return Err("refusing to output secret value".to_owned());
        }
        context.stdout.push_str(&value.render());
        flush_interactive_output(context)
    })
}

#[no_mangle]
pub unsafe extern "C" fn apl_rt_stop(context_ptr: *mut NativeContext) -> i32 {
    let status = operation(context_ptr, |context| {
        let value = context.pop()?;
        if value.effective_protection() != Protection::Av {
            return Err("refusing to stop with secret reason".to_owned());
        }
        if !matches!(value.data, Data::None) {
            context.stdout.push_str(&value.render());
            context.stdout.push('\n');
        }
        context.termination = Termination::Stopped;
        Ok(())
    });
    if status == 0 {
        1
    } else {
        status
    }
}

#[no_mangle]
pub unsafe extern "C" fn apl_rt_fail(context_ptr: *mut NativeContext) -> i32 {
    let status = operation(context_ptr, |context| {
        let value = context.pop()?;
        if value.effective_protection() != Protection::Av {
            return Err("refusing to fail with secret reason".to_owned());
        }
        context.termination = Termination::Failed {
            message: value.render(),
            code: 1,
        };
        Ok(())
    });
    if status == 0 {
        1
    } else {
        status
    }
}

#[no_mangle]
pub unsafe extern "C" fn apl_rt_error_return(context_ptr: *mut NativeContext) -> i32 {
    let status = operation(context_ptr, |context| {
        let code = context.pop()?;
        let message = context.pop()?;
        if code.protection != Protection::Av || message.protection != Protection::Av {
            return Err("refusing to return secret ERR value".to_owned());
        }
        let Data::Int(code) = code.data else {
            return Err("ERR code must evaluate to Int".to_owned());
        };
        let code =
            i32::try_from(code).map_err(|_| "ERR code must fit signed 32-bit range".to_owned())?;
        let Data::Str(message) = message.data else {
            return Err("ERR message must evaluate to Str".to_owned());
        };
        context.termination = Termination::Failed {
            message: message.text.clone(),
            code,
        };
        Ok(())
    });
    if status == 0 {
        1
    } else {
        status
    }
}

#[no_mangle]
pub unsafe extern "C" fn apl_rt_return(context: *mut NativeContext, _scope_count: i64) -> i32 {
    operation(context, |context| {
        let call_depth = context.call_frames.len();
        let (depth, argument_protection) = context
            .call_frames
            .pop()
            .ok_or_else(|| "return outside function".to_owned())?;
        context.truncate_scopes(depth)?;
        if let Some(result) = context.stack.last_mut() {
            *result = result.clone().with_protection(argument_protection);
        }
        context.loops.retain(|_, states| {
            states.retain(|state| state.call_depth < call_depth);
            !states.is_empty()
        });
        context.picks.retain(|_, states| {
            states.retain(|state| state.call_depth < call_depth);
            !states.is_empty()
        });
        Ok(())
    })
}

#[no_mangle]
pub unsafe extern "C" fn apl_rt_branch_false(context_ptr: *mut NativeContext) -> i32 {
    let context = match context(context_ptr) {
        Ok(context) => context,
        Err(_) => return -1,
    };
    match context.pop() {
        Ok(value) if value.effective_protection() != Protection::Av => {
            context.fail("secret-dependent control flow denied")
        }
        Ok(Value { data: Data::Bool(true), .. }) => 0,
        Ok(Value { data: Data::Bool(false) | Data::None, .. }) => 1,
        Ok(_) => context.fail("condition is not Bool"),
        Err(error) => context.fail(error),
    }
}

#[no_mangle]
pub unsafe extern "C" fn apl_rt_scope_enter(context: *mut NativeContext) -> i32 {
    operation(context, |context| {
        context.push_scope();
        Ok(())
    })
}

#[no_mangle]
pub unsafe extern "C" fn apl_rt_scope_exit(context: *mut NativeContext) -> i32 {
    operation(context, |context| {
        context.pop_scope()
    })
}

#[no_mangle]
pub unsafe extern "C" fn apl_rt_unwind(context: *mut NativeContext, count: i64) -> i32 {
    operation(context, |context| {
        let count = usize::try_from(count).map_err(|_| "invalid unwind count".to_owned())?;
        if count >= context.scopes.len() {
            return Err("native scope stack underflow".to_owned());
        }
        context.truncate_scopes(context.scopes.len() - count)
    })
}

#[no_mangle]
pub unsafe extern "C" fn apl_rt_loop_enter(
    context: *mut NativeContext,
    id: i64,
    limit: i64,
) -> i32 {
    operation(context, |context| {
        context.loops.entry(id).or_default().push(LoopState {
            limit,
            iterations: 0,
            call_depth: context.call_frames.len(),
        });
        Ok(())
    })
}

#[no_mangle]
pub unsafe extern "C" fn apl_rt_loop_enter_dynamic(context: *mut NativeContext, id: i64) -> i32 {
    operation(context, |context| {
        let value = context.pop()?;
        if value.effective_protection() != Protection::Av {
            return Err("secret-dependent control flow denied".to_owned());
        }
        let Data::Int(limit) = value.data else {
            return Err("while limit must evaluate to Int".to_owned());
        };
        if limit < -1 {
            return Err(format!("invalid loop limit `{limit}`"));
        }
        context.loops.entry(id).or_default().push(LoopState {
            limit,
            iterations: 0,
            call_depth: context.call_frames.len(),
        });
        Ok(())
    })
}

#[no_mangle]
pub unsafe extern "C" fn apl_rt_loop_check(context_ptr: *mut NativeContext, id: i64) -> i32 {
    let context = match context(context_ptr) {
        Ok(context) => context,
        Err(_) => return -1,
    };
    let Some(state) = context
        .loops
        .get_mut(&id)
        .and_then(|states| states.last_mut())
    else {
        return context.fail(format!("unknown loop `{id}`"));
    };
    if state.limit != -1 && state.iterations >= state.limit {
        1
    } else {
        state.iterations += 1;
        0
    }
}

#[no_mangle]
pub unsafe extern "C" fn apl_rt_loop_exit(context: *mut NativeContext, id: i64) -> i32 {
    operation(context, |context| {
        let states = context
            .loops
            .get_mut(&id)
            .ok_or_else(|| format!("unknown loop `{id}`"))?;
        states.pop();
        if states.is_empty() {
            context.loops.remove(&id);
        }
        Ok(())
    })
}

#[no_mangle]
pub unsafe extern "C" fn apl_rt_pick_enter(context: *mut NativeContext, id: i64) -> i32 {
    operation(context, |context| {
        let value = context.pop()?;
        let protection = value.effective_protection();
        if protection != Protection::Av {
            return Err("secret-dependent control flow denied".to_owned());
        }
        let items = match value.data {
            Data::List(values) => values.as_ref().clone(),
            Data::Str(value) => value
                .chars
                .iter()
                .map(|value| Value::str(value.to_string()).with_protection(protection))
                .collect(),
            Data::Bytes(value) => value
                .into_iter()
                .map(|value| Value::new(Data::Int(i64::from(value)), protection))
                .collect(),
            _ => return Err("value is not pickable".to_owned()),
        };
        context.picks.entry(id).or_default().push(PickState {
            items,
            index: 0,
            call_depth: context.call_frames.len(),
        });
        Ok(())
    })
}

#[no_mangle]
pub unsafe extern "C" fn apl_rt_pick_next(
    context_ptr: *mut NativeContext,
    id: i64,
    item_name: *const AbiRecord,
) -> i32 {
    let context = match context(context_ptr) {
        Ok(context) => context,
        Err(_) => return -1,
    };
    let name = match record_name(item_name) {
        Ok(name) => name,
        Err(error) => return context.fail(error),
    };
    let Some(state) = context
        .picks
        .get_mut(&id)
        .and_then(|states| states.last_mut())
    else {
        return context.fail(format!("unknown pick `{id}`"));
    };
    let Some(value) = state.items.get(state.index).cloned() else {
        return 1;
    };
    state.index += 1;
    context.push_scope();
    context.declare_vtime(name, value);
    0
}

#[no_mangle]
pub unsafe extern "C" fn apl_rt_pick_exit(context: *mut NativeContext, id: i64) -> i32 {
    operation(context, |context| {
        let states = context
            .picks
            .get_mut(&id)
            .ok_or_else(|| format!("unknown pick `{id}`"))?;
        states.pop();
        if states.is_empty() {
            context.picks.remove(&id);
        }
        Ok(())
    })
}

#[no_mangle]
pub unsafe extern "C" fn apl_rt_function_enter(
    context: *mut NativeContext,
    params: *const *const AbiRecord,
    count: i64,
) -> i32 {
    operation(context, |context| {
        let count = usize::try_from(count).map_err(|_| "invalid parameter count".to_owned())?;
        let values = context.pop_values(count)?;
        let depth = context.scopes.len();
        let argument_protection = values
            .iter()
            .map(Value::effective_protection)
            .max()
            .unwrap_or(Protection::Av);
        context.call_frames.push((depth, argument_protection));
        context.push_scope();
        for (index, value) in values.into_iter().enumerate() {
            let name =
                target_name(params, index)?.ok_or_else(|| "null function parameter".to_owned())?;
            context.declare_vtime(name, value);
        }
        Ok(())
    })
}

#[no_mangle]
pub unsafe extern "C" fn apl_rt_finish(context_ptr: *mut NativeContext) -> i32 {
    let context = match context(context_ptr) {
        Ok(context) => context,
        Err(_) => return 1,
    };
    if !context.finished {
        print!("{}", &context.stdout[context.streamed_stdout_len..]);
        match &context.termination {
            Termination::Failed { message, .. } => eprintln!("{message}"),
            Termination::Error(message) => eprintln!("Runtime error: {message}"),
            Termination::Running | Termination::Stopped => {}
        }
        context.finished = true;
    }
    match context.termination {
        Termination::Running | Termination::Stopped => 0,
        Termination::Failed { code, .. } => code,
        Termination::Error(_) => 1,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn interactive_stdin_mode_accepts_only_explicit_truthy_values() {
        assert!(interactive_stdin_requested(Some(OsStr::new("1"))));
        assert!(interactive_stdin_requested(Some(OsStr::new("true"))));
        assert!(!interactive_stdin_requested(Some(OsStr::new("0"))));
        assert!(!interactive_stdin_requested(Some(OsStr::new("TRUE"))));
        assert!(!interactive_stdin_requested(None));
    }

    #[test]
    fn interactive_output_flushes_only_new_text() {
        let mut context = NativeContext::new(Vec::new());
        context.interactive_input = true;
        context.stdout.push_str("First:\n");
        let mut output = Vec::new();

        write_pending_stdout(&mut context, &mut output).unwrap();
        context.stdout.push_str("Second:\n");
        write_pending_stdout(&mut context, &mut output).unwrap();

        assert_eq!(output, b"First:\nSecond:\n");
        assert_eq!(context.streamed_stdout_len, context.stdout.len());
    }

    #[test]
    fn timer_accumulates_pauses_and_rejects_invalid_transitions() {
        let mut timer = TimerState::default();
        assert_eq!(timer.elapsed(), Ok(Duration::ZERO));
        assert_eq!(timer.stop(), Err("timer is not running".to_owned()));
        assert_eq!(timer.start(), Ok(()));
        assert_eq!(timer.start(), Err("timer is already running".to_owned()));

        timer.started_at = Some(Instant::now() - Duration::from_secs(2));
        timer.stop().unwrap();
        let first = timer.elapsed().unwrap();
        assert!(first >= Duration::from_secs(2));
        assert!(first < Duration::from_secs(3));
        assert_eq!(timer.elapsed(), Ok(first));

        timer.start().unwrap();
        timer.started_at = Some(Instant::now() - Duration::from_secs(3));
        timer.stop().unwrap();
        let resumed = timer.elapsed().unwrap();
        assert!(resumed >= Duration::from_secs(5));
        assert!(resumed < Duration::from_secs(6));
    }

    #[test]
    fn negative_slices_follow_apl_semantics() {
        assert_eq!(slice_indices(4, None, None, -1), vec![3, 2, 1, 0]);
        assert_eq!(slice_indices(5, Some(1), Some(4), 2), vec![1, 3]);
    }

    #[test]
    fn values_do_not_lose_list_protection() {
        let value = Value::list(vec![Value::new(Data::Int(1), Protection::Sasv)]);
        assert_eq!(value.protection, Protection::Sasv);
        assert_eq!(
            value.with_protection(Protection::Av).protection,
            Protection::Sasv
        );
    }

    #[test]
    fn power_operator_uses_stable_id_and_preserves_protection() {
        let result = eval_binary(
            12,
            Value::new(Data::Int(2), Protection::Asv),
            Value::new(Data::Int(8), Protection::Av),
        )
        .unwrap();
        assert!(matches!(result.data, Data::Int(256)));
        assert_eq!(result.protection, Protection::Asv);

        let none = eval_binary(
            12,
            Value::new(Data::Int(2), Protection::Av),
            Value::new(Data::Int(-1), Protection::Sasv),
        )
        .unwrap();
        assert!(matches!(none.data, Data::None));
        assert_eq!(none.protection, Protection::Sasv);

        let root = eval_binary(
            12,
            Value::new(Data::Int(81), Protection::Av),
            Value::new(Data::Float(0.5), Protection::Asv),
        )
        .unwrap();
        assert!(matches!(root.data, Data::Float(value) if value == 9.0));
        assert_eq!(root.protection, Protection::Asv);

        let non_real = eval_binary(
            12,
            Value::new(Data::Float(-4.0), Protection::Av),
            Value::new(Data::Float(0.5), Protection::Av),
        )
        .unwrap();
        assert!(matches!(non_real.data, Data::None));
    }

    #[test]
    fn remainder_operator_uses_stable_id_and_preserves_protection() {
        let result = eval_binary(
            13,
            Value::new(Data::Int(-17), Protection::Asv),
            Value::new(Data::Int(5), Protection::Av),
        )
        .unwrap();
        assert!(matches!(result.data, Data::Int(-2)));
        assert_eq!(result.protection, Protection::Asv);

        assert_eq!(
            eval_binary(
                13,
                Value::new(Data::Int(1), Protection::Av),
                Value::new(Data::Int(0), Protection::Av),
            ),
            Err("remainder by zero".to_owned())
        );
    }

    #[test]
    fn list_replacement_supports_negative_indexes_and_refreshes_protection() {
        let mut value = Value::list(vec![
            Value::new(Data::Int(1), Protection::Sasv),
            Value::new(Data::Int(2), Protection::Av),
        ]);
        assert!(replace_list_value(
            &mut value,
            Value::new(Data::FromEnd(2), Protection::Av),
            Value::new(Data::Int(9), Protection::Av)
        ));

        assert_eq!(value.protection, Protection::Av);
        let Data::List(values) = value.data else {
            unreachable!();
        };
        assert!(matches!(values[0].data, Data::Int(9)));
        assert!(!replace_list_value(
            &mut Value::list(values.as_ref().clone()),
            Value::new(Data::Int(99), Protection::Av),
            Value::new(Data::Int(5), Protection::Av)
        ));

        let mut public = Value::list(vec![Value::new(Data::Int(1), Protection::Av)]);
        assert!(replace_list_value(
            &mut public,
            Value::new(Data::Int(0), Protection::Av),
            Value::new(Data::Int(2), Protection::Av)
        ));
        assert_eq!(public.protection, Protection::Av);
        assert!(replace_list_value(
            &mut public,
            Value::new(Data::Int(0), Protection::Asv),
            Value::new(Data::Int(3), Protection::Av)
        ));
        assert_eq!(public.protection, Protection::Asv);
    }

    #[test]
    fn mixed_secret_list_index_keeps_selected_element_protection() {
        let list = Value::list(vec![
            Value::new(Data::Int(100), Protection::Av),
            Value::new(Data::Str(Rc::new(RuntimeString::new("secret".to_owned()))), Protection::Asv),
        ]);
        let public = eval_index(list.clone(), Value::new(Data::Int(0), Protection::Av));
        assert!(matches!(public.data, Data::Int(100)));
        assert_eq!(public.effective_protection(), Protection::Av);
        let secret = eval_index(list, Value::new(Data::Int(1), Protection::Av));
        assert_eq!(secret.effective_protection(), Protection::Asv);
    }

    #[test]
    fn public_int_literal_slot_rejects_secret_or_shadowed_values() {
        let mut context = NativeContext::new(Vec::new());
        let name_record = [0_u64, 1, u64::from(b'x')];
        let other_record = [0_u64, 1, u64::from(b'y')];
        let literal_record = [1_u64, 8, 1];
        let name = name_record.as_ptr().cast::<AbiRecord>();
        let other = other_record.as_ptr().cast::<AbiRecord>();
        let literal = literal_record.as_ptr().cast::<AbiRecord>();
        context.absolute.insert(
            "x".to_owned(),
            AbsoluteSlot {
                value_type: ValueType::Int,
                protection: Protection::Av,
                initial: Value::new(Data::Int(2), Protection::Av),
                current: Value::new(Data::Int(2), Protection::Av),
            },
        );
        let slot = unsafe { apl_rt_public_int_literal_slot(&mut context, name, literal) };
        assert!(!slot.is_null());
        unsafe { *slot = 3 };
        assert!(matches!(context.absolute["x"].current.data, Data::Int(3)));
        context.absolute.insert(
            "y".to_owned(),
            AbsoluteSlot {
                value_type: ValueType::Int,
                protection: Protection::Av,
                initial: Value::new(Data::Int(5), Protection::Av),
                current: Value::new(Data::Int(5), Protection::Av),
            },
        );
        assert_eq!(unsafe { apl_rt_public_int_compare_names(&mut context, name, other, 3) }, 0);
        assert_eq!(unsafe { apl_rt_public_int_compare_names(&mut context, name, other, 2) }, 1);

        context.scopes[0].insert("x".to_owned(), Value::new(Data::Int(4), Protection::Av));
        assert!(unsafe { apl_rt_public_int_literal_slot(&mut context, name, literal) }.is_null());
        assert_eq!(unsafe { apl_rt_public_int_compare_names(&mut context, name, other, 3) }, -2);
        context.scopes[0].remove("x");
        context.absolute.get_mut("x").unwrap().protection = Protection::Asv;
        assert!(unsafe { apl_rt_public_int_literal_slot(&mut context, name, literal) }.is_null());
        assert_eq!(unsafe { apl_rt_public_int_compare_names(&mut context, name, other, 3) }, -2);
        context.absolute.get_mut("x").unwrap().protection = Protection::Av;
        context.absolute.get_mut("x").unwrap().current = Value::none(Protection::Av);
        assert!(unsafe { apl_rt_public_int_literal_slot(&mut context, name, literal) }.is_null());
        assert_eq!(unsafe { apl_rt_public_int_compare_names(&mut context, name, other, 3) }, -2);
    }

    #[test]
    fn typed_declarations_restore_caller_values_after_nested_scopes() {
        let mut context = NativeContext::new(Vec::new());
        let slot = |text: &str| AbsoluteSlot {
            value_type: ValueType::Str,
            protection: Protection::Av,
            initial: Value::str(text),
            current: Value::str(text),
        };

        context.declare_absolute("key".to_owned(), slot("alpha"));
        context.push_scope();
        context.declare_absolute("key".to_owned(), slot("version"));
        context.declare_absolute("local".to_owned(), slot("only here"));
        assert!(matches!(context.lookup("key").unwrap().data, Data::Str(ref text) if text.as_str() == "version"));
        context.push_scope();
        context.declare_absolute("key".to_owned(), slot("nested"));
        assert!(matches!(context.lookup("key").unwrap().data, Data::Str(ref text) if text.as_str() == "nested"));
        context.truncate_scopes(1).unwrap();
        assert!(matches!(context.lookup("key").unwrap().data, Data::Str(ref text) if text.as_str() == "alpha"));
        assert!(context.lookup("local").is_err());
    }

    #[test]
    fn simple_public_int_loop_preserves_limit_and_overflow() {
        let mut context = NativeContext::new(Vec::new());
        let counter_record = [0_u64, 1, u64::from(b'x')];
        let bound_record = [0_u64, 1, u64::from(b'y')];
        let step_record = [1_u64, 8, 1];
        let limit_record = [1_u64, 8, 2];
        let records = [
            counter_record.as_ptr().cast::<AbiRecord>(),
            bound_record.as_ptr().cast::<AbiRecord>(),
            step_record.as_ptr().cast::<AbiRecord>(),
            limit_record.as_ptr().cast::<AbiRecord>(),
        ];
        for (name, value) in [("x", 0), ("y", 3)] {
            context.absolute.insert(
                name.to_owned(),
                AbsoluteSlot {
                    value_type: ValueType::Int,
                    protection: Protection::Av,
                    initial: Value::new(Data::Int(value), Protection::Av),
                    current: Value::new(Data::Int(value), Protection::Av),
                },
            );
        }
        assert_eq!(unsafe { apl_rt_public_int_simple_loop(&mut context, records.as_ptr(), 3, 1) }, 1);
        assert!(matches!(context.absolute["x"].current.data, Data::Int(2)));
        assert!(context.loops.is_empty());

        context.absolute.get_mut("x").unwrap().protection = Protection::Asv;
        assert_eq!(unsafe { apl_rt_public_int_simple_loop(&mut context, records.as_ptr(), 3, 1) }, 0);
        assert!(matches!(context.absolute["x"].current.data, Data::Int(2)));
        context.absolute.get_mut("x").unwrap().protection = Protection::Av;
        context.absolute.get_mut("x").unwrap().current = Value::new(Data::Int(4), Protection::Av);
        assert_eq!(unsafe { apl_rt_public_int_simple_loop(&mut context, records.as_ptr(), 3, 1) }, 1);
        assert!(matches!(context.absolute["x"].current.data, Data::Int(4)));
        context.absolute.get_mut("x").unwrap().current = Value::new(Data::Int(i64::MAX), Protection::Av);
        context.absolute.get_mut("y").unwrap().current = Value::new(Data::Int(0), Protection::Av);
        assert_eq!(unsafe { apl_rt_public_int_simple_loop(&mut context, records.as_ptr(), 2, 1) }, -1);
        assert!(matches!(context.absolute["x"].current.data, Data::Int(i64::MAX)));
        assert!(matches!(context.termination, Termination::Error(ref text) if text == "integer overflow in add"));
    }

    #[test]
    fn public_list_get_offset_preserves_bounds_and_secret_fallback() {
        let mut context = NativeContext::new(Vec::new());
        let list_record = [0_u64, 1, u64::from(b'v')];
        let index_record = [0_u64, 1, u64::from(b'i')];
        let offset_record = [1_u64, 8, 1];
        context.lists.insert(
            "v".to_owned(),
            Value::list(vec![Value::new(Data::Int(10), Protection::Av), Value::new(Data::Int(20), Protection::Av)]),
        );
        context.scopes[0].insert("i".to_owned(), Value::new(Data::Int(0), Protection::Av));
        let call = |context: &mut NativeContext| unsafe {
            apl_rt_public_list_get_offset(
                context,
                list_record.as_ptr().cast::<AbiRecord>(),
                index_record.as_ptr().cast::<AbiRecord>(),
                offset_record.as_ptr().cast::<AbiRecord>(),
            )
        };
        assert_eq!(call(&mut context), 1);
        assert!(matches!(context.stack.pop().unwrap().data, Data::Int(20)));
        context.scopes[0].insert("i".to_owned(), Value::new(Data::Int(4), Protection::Av));
        assert_eq!(call(&mut context), 1);
        assert!(matches!(context.stack.pop().unwrap().data, Data::None));
        context.scopes[0].insert("i".to_owned(), Value::new(Data::Int(0), Protection::Asv));
        assert_eq!(call(&mut context), 0);
        assert!(context.stack.is_empty());
        context.scopes[0].insert("i".to_owned(), Value::new(Data::Int(0), Protection::Av));
        context.lists.get_mut("v").unwrap().protection = Protection::Asv;
        assert_eq!(call(&mut context), 0);
        assert!(context.stack.is_empty());
    }

    #[test]
    fn framed_input_preserves_multiline_unicode_and_empty_values() {
        let frame = b"\0APLIN1:3:10:first\nline4:\xD0\x90\xD0\x9F0:";
        assert_eq!(
            decode_input_frame(frame).unwrap().unwrap(),
            vec!["first\nline", "\u{410}\u{41f}", ""]
        );
        assert!(decode_input_frame(b"ordinary\ninput").unwrap().is_none());
        assert!(decode_input_frame(b"\0APLIN1:1:4:bad").is_err());
    }

    #[test]
    fn normalized_argument_frame_preserves_numbered_named_and_unicode_values() {
        let frame = "APLARGS2:2:N:2:5:valueS:4:sell6:привет";
        let arguments = decode_input_arguments_frame(frame).unwrap();
        assert_eq!(arguments.numbered.get(&2), Some(&"value".to_owned()));
        assert_eq!(arguments.named.get("sell"), Some(&"привет".to_owned()));
        assert!(decode_input_arguments_frame("APLARGS2:1:N:0:1:x").is_err());
        assert!(decode_input_arguments_frame("APLARGS2:1:S:4:sell1:x").is_ok());
        assert!(decode_input_arguments_frame("APLARGS2:0:trailing").is_err());
    }

    #[test]
    fn conversions_truncate_floats_and_validate_json() {
        let positive = Value::new(Data::Float(3.7), Protection::Av).convert(ValueType::Int);
        let negative = Value::new(Data::Float(-3.7), Protection::Av).convert(ValueType::Int);
        assert!(matches!(positive.data, Data::Int(3)));
        assert!(matches!(negative.data, Data::Int(-3)));

        let invalid = Value::str("{").convert(ValueType::Json);
        let valid = Value::str("[1, 2]").convert(ValueType::Json);
        assert!(matches!(invalid.data, Data::None));
        assert!(matches!(valid.data, Data::Json(ref value) if value == "[1, 2]"));
    }

    #[test]
    fn encode_decodes_utf8_bytes() {
        let bytes = Value::new(Data::Bytes(b"APL".to_vec()), Protection::Av);
        let text = encode_native_value("Str", bytes).unwrap();
        assert!(matches!(text.data, Data::Str(ref value) if value.as_str() == "APL"));
        let packed = encode_native_value(
            "Bytes",
            Value::list(vec![
                Value::new(Data::Int(65), Protection::Av),
                Value::new(Data::Int(80), Protection::Av),
                Value::new(Data::Int(76), Protection::Av),
            ]),
        )
        .unwrap();
        assert!(matches!(packed.data, Data::Bytes(ref value) if value == b"APL"));
        let invalid = encode_native_value("utf8", Value::new(Data::Bytes(vec![0xff]), Protection::Av)).unwrap();
        assert!(matches!(invalid.data, Data::None));
    }

    #[test]
    fn loop_state_is_reentrant_for_recursive_function_slots() {
        let mut context = NativeContext::new(Vec::new());
        let context_ptr = &mut context as *mut NativeContext;
        unsafe {
            assert_eq!(apl_rt_loop_enter(context_ptr, 7, 2), 0);
            assert_eq!(apl_rt_loop_check(context_ptr, 7), 0);
            assert_eq!(apl_rt_loop_enter(context_ptr, 7, 1), 0);
            assert_eq!(apl_rt_loop_check(context_ptr, 7), 0);
            assert_eq!(apl_rt_loop_check(context_ptr, 7), 1);
            assert_eq!(apl_rt_loop_exit(context_ptr, 7), 0);
            assert_eq!(apl_rt_loop_check(context_ptr, 7), 0);
            assert_eq!(apl_rt_loop_check(context_ptr, 7), 1);
            assert_eq!(apl_rt_loop_exit(context_ptr, 7), 0);
        }
    }

    #[test]
    fn return_discards_control_state_owned_by_the_call() {
        let mut context = NativeContext::new(Vec::new());
        let context_ptr = &mut context as *mut NativeContext;
        unsafe {
            assert_eq!(apl_rt_loop_enter(context_ptr, 7, 3), 0);
            assert_eq!(apl_rt_loop_check(context_ptr, 7), 0);
            assert_eq!(apl_rt_function_enter(context_ptr, ptr::null(), 0), 0);
            assert_eq!(apl_rt_loop_enter(context_ptr, 7, 1), 0);
            context.stack.push(Value::str("xy"));
            assert_eq!(apl_rt_pick_enter(context_ptr, 9), 0);
            assert_eq!(apl_rt_return(context_ptr, 0), 0);
            assert!(context.picks.is_empty());
            assert_eq!(context.loops.get(&7).map(Vec::len), Some(1));
            assert_eq!(apl_rt_loop_check(context_ptr, 7), 0);
            assert_eq!(apl_rt_loop_exit(context_ptr, 7), 0);
        }
    }
}
