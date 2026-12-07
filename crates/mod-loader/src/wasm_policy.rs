//! Conservative validation policy for untrusted WebAssembly mod modules.
//!
//! This is a policy gate, not an execution engine. Runtime validation and
//! instruction metering must still be enforced by the selected WASM runtime.

#![forbid(unsafe_code)]

use rustoria_mod_api::ModCapabilities;

pub const MAX_WASM_MODULE_BYTES: usize = 8 * 1024 * 1024;
pub const MAX_WASM_MEMORY_PAGES: u32 = 64;
pub const MAX_WASM_FUNCTION_IMPORTS: u32 = 64;
pub const MAX_WASM_TABLE_ELEMENTS: u32 = 1_024;
const MAX_SECTIONS: usize = 32;
const MAX_IMPORT_NAME_BYTES: usize = 128;
const WASM_MAGIC: &[u8; 4] = b"\0asm";
const WASM_VERSION_1: &[u8; 4] = &[1, 0, 0, 0];

const ALLOWED_HOST_FUNCTIONS: &[&str] = &[
    "get_tick",
    "log",
    "random_u32",
    "register_block",
    "register_item",
    "register_recipe",
];

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum WasmPolicyError {
    ModuleTooLarge,
    InvalidHeader,
    UnsupportedVersion,
    MalformedLeb128,
    MalformedSection,
    TooManySections,
    UnsupportedSection,
    DuplicateSection,
    SectionOrder,
    UnsupportedImport,
    TooManyImports,
    UnsupportedTable,
    TableLimit,
    MemoryLimit,
    StartFunctionNotAllowed,
    CapabilityRequired,
}

#[derive(Clone, Copy, Debug, Default, Eq, PartialEq)]
pub struct WasmModulePolicy {
    pub function_imports: u32,
    pub memory_min_pages: u32,
    pub memory_max_pages: u32,
    pub table_min_elements: u32,
    pub table_max_elements: u32,
}

/// Applies the initial no-WASI, bounded-memory, no-start-function policy.
pub fn validate_wasm_module(bytes: &[u8]) -> Result<WasmModulePolicy, WasmPolicyError> {
    validate_module(bytes, None)
}

/// Validates module structure and ensures every imported host function was
/// declared in the package manifest's requested capability set.
pub fn validate_wasm_module_with_capabilities(
    bytes: &[u8],
    capabilities: ModCapabilities,
) -> Result<WasmModulePolicy, WasmPolicyError> {
    validate_module(bytes, Some(capabilities))
}

fn validate_module(
    bytes: &[u8],
    capabilities: Option<ModCapabilities>,
) -> Result<WasmModulePolicy, WasmPolicyError> {
    if bytes.len() > MAX_WASM_MODULE_BYTES {
        return Err(WasmPolicyError::ModuleTooLarge);
    }
    if bytes.len() < 8 || &bytes[..4] != WASM_MAGIC {
        return Err(WasmPolicyError::InvalidHeader);
    }
    if &bytes[4..8] != WASM_VERSION_1 {
        return Err(WasmPolicyError::UnsupportedVersion);
    }

    let mut cursor = 8usize;
    let mut section_count = 0usize;
    let mut previous_rank = 0u8;
    let mut seen = [false; 13];
    let mut policy = WasmModulePolicy::default();

    while cursor < bytes.len() {
        section_count += 1;
        if section_count > MAX_SECTIONS {
            return Err(WasmPolicyError::TooManySections);
        }
        let section_id = *bytes.get(cursor).ok_or(WasmPolicyError::MalformedSection)?;
        cursor += 1;
        if section_id > 12 {
            return Err(WasmPolicyError::UnsupportedSection);
        }
        let section_size = read_u32_leb(bytes, &mut cursor)? as usize;
        let section_end = cursor
            .checked_add(section_size)
            .filter(|end| *end <= bytes.len())
            .ok_or(WasmPolicyError::MalformedSection)?;
        let payload = &bytes[cursor..section_end];

        if section_id != 0 {
            if seen[section_id as usize] {
                return Err(WasmPolicyError::DuplicateSection);
            }
            seen[section_id as usize] = true;
            let rank = section_rank(section_id);
            if rank <= previous_rank {
                return Err(WasmPolicyError::SectionOrder);
            }
            previous_rank = rank;
        }

        match section_id {
            0 => validate_custom_section(payload)?,
            2 => parse_import_section(payload, &mut policy, capabilities)?,
            4 => parse_table_section(payload, &mut policy)?,
            5 => parse_memory_section(payload, &mut policy)?,
            8 => return Err(WasmPolicyError::StartFunctionNotAllowed),
            _ => {}
        }
        cursor = section_end;
    }

    Ok(policy)
}

fn section_rank(section_id: u8) -> u8 {
    match section_id {
        0 => 0,
        1..=9 => section_id,
        12 => 10,
        10 => 11,
        11 => 12,
        _ => u8::MAX,
    }
}

fn validate_custom_section(payload: &[u8]) -> Result<(), WasmPolicyError> {
    let mut cursor = 0;
    let _ = read_name(payload, &mut cursor)?;
    Ok(())
}

fn parse_import_section(
    payload: &[u8],
    policy: &mut WasmModulePolicy,
    capabilities: Option<ModCapabilities>,
) -> Result<(), WasmPolicyError> {
    let mut cursor = 0;
    let count = read_u32_leb(payload, &mut cursor)?;
    if count > MAX_WASM_FUNCTION_IMPORTS {
        return Err(WasmPolicyError::TooManyImports);
    }
    for _ in 0..count {
        let module = read_name(payload, &mut cursor)?;
        let name = read_name(payload, &mut cursor)?;
        let kind = *payload
            .get(cursor)
            .ok_or(WasmPolicyError::MalformedSection)?;
        cursor += 1;
        if kind != 0 {
            // Imported memories, tables, globals and tags are not part of the
            // initial host contract. In particular, memory cannot bypass caps.
            return Err(WasmPolicyError::UnsupportedImport);
        }
        let _type_index = read_u32_leb(payload, &mut cursor)?;
        if module != "rustoria" || !ALLOWED_HOST_FUNCTIONS.contains(&name.as_str()) {
            return Err(WasmPolicyError::UnsupportedImport);
        }
        if let Some(capabilities) = capabilities {
            let required = match name.as_str() {
                "get_tick" => ModCapabilities::GAME_STATE_READ,
                "log" => ModCapabilities::LOG,
                "random_u32" => ModCapabilities::RANDOM,
                "register_block" | "register_item" | "register_recipe" => {
                    ModCapabilities::CONTENT_REGISTER
                }
                _ => return Err(WasmPolicyError::UnsupportedImport),
            };
            if !capabilities.contains(required) {
                return Err(WasmPolicyError::CapabilityRequired);
            }
        }
        policy.function_imports += 1;
    }
    if cursor != payload.len() {
        return Err(WasmPolicyError::MalformedSection);
    }
    Ok(())
}

fn parse_table_section(
    payload: &[u8],
    policy: &mut WasmModulePolicy,
) -> Result<(), WasmPolicyError> {
    let mut cursor = 0;
    let count = read_u32_leb(payload, &mut cursor)?;
    if count > 1 {
        return Err(WasmPolicyError::UnsupportedTable);
    }
    if count == 1 {
        let element_type = *payload
            .get(cursor)
            .ok_or(WasmPolicyError::MalformedSection)?;
        cursor += 1;
        if element_type != 0x70 {
            return Err(WasmPolicyError::UnsupportedTable);
        }
        let flags = read_u32_leb(payload, &mut cursor)?;
        if flags != 1 {
            return Err(WasmPolicyError::TableLimit);
        }
        let minimum = read_u32_leb(payload, &mut cursor)?;
        let maximum = read_u32_leb(payload, &mut cursor)?;
        if minimum > maximum || maximum > MAX_WASM_TABLE_ELEMENTS {
            return Err(WasmPolicyError::TableLimit);
        }
        policy.table_min_elements = minimum;
        policy.table_max_elements = maximum;
    }
    if cursor != payload.len() {
        return Err(WasmPolicyError::MalformedSection);
    }
    Ok(())
}

fn parse_memory_section(
    payload: &[u8],
    policy: &mut WasmModulePolicy,
) -> Result<(), WasmPolicyError> {
    let mut cursor = 0;
    let count = read_u32_leb(payload, &mut cursor)?;
    if count > 1 {
        return Err(WasmPolicyError::MemoryLimit);
    }
    if count == 1 {
        let flags = read_u32_leb(payload, &mut cursor)?;
        // Require an explicit maximum. Shared memory and memory64 are denied.
        if flags != 1 {
            return Err(WasmPolicyError::MemoryLimit);
        }
        let minimum = read_u32_leb(payload, &mut cursor)?;
        let maximum = read_u32_leb(payload, &mut cursor)?;
        if minimum > maximum || maximum > MAX_WASM_MEMORY_PAGES {
            return Err(WasmPolicyError::MemoryLimit);
        }
        policy.memory_min_pages = minimum;
        policy.memory_max_pages = maximum;
    }
    if cursor != payload.len() {
        return Err(WasmPolicyError::MalformedSection);
    }
    Ok(())
}

fn read_name(bytes: &[u8], cursor: &mut usize) -> Result<String, WasmPolicyError> {
    let length = read_u32_leb(bytes, cursor)? as usize;
    if length == 0 || length > MAX_IMPORT_NAME_BYTES {
        return Err(WasmPolicyError::MalformedSection);
    }
    let end = cursor
        .checked_add(length)
        .filter(|end| *end <= bytes.len())
        .ok_or(WasmPolicyError::MalformedSection)?;
    let name = std::str::from_utf8(&bytes[*cursor..end])
        .map_err(|_| WasmPolicyError::MalformedSection)?
        .to_owned();
    *cursor = end;
    Ok(name)
}

fn read_u32_leb(bytes: &[u8], cursor: &mut usize) -> Result<u32, WasmPolicyError> {
    let mut value = 0u32;
    for index in 0..5 {
        let byte = *bytes.get(*cursor).ok_or(WasmPolicyError::MalformedLeb128)?;
        *cursor += 1;
        if index == 4 && byte & 0xF0 != 0 {
            return Err(WasmPolicyError::MalformedLeb128);
        }
        value |= u32::from(byte & 0x7F) << (index * 7);
        if byte & 0x80 == 0 {
            return Ok(value);
        }
    }
    Err(WasmPolicyError::MalformedLeb128)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn section(id: u8, payload: &[u8]) -> Vec<u8> {
        let mut bytes = vec![id, payload.len() as u8];
        bytes.extend_from_slice(payload);
        bytes
    }

    fn module(sections: &[Vec<u8>]) -> Vec<u8> {
        let mut bytes = b"\0asm\x01\0\0\0".to_vec();
        for section in sections {
            bytes.extend_from_slice(section);
        }
        bytes
    }

    #[test]
    fn accepts_only_allowlisted_host_imports_and_bounded_memory() {
        let imports = section(
            2,
            &[
                1, 8, b'r', b'u', b's', b't', b'o', b'r', b'i', b'a', 3, b'l', b'o', b'g', 0, 0,
            ],
        );
        let memory = section(5, &[1, 1, 1, 64]);
        let policy = validate_wasm_module(&module(&[imports, memory])).unwrap();
        assert_eq!(policy.function_imports, 1);
        assert_eq!(policy.memory_min_pages, 1);
        assert_eq!(policy.memory_max_pages, 64);
    }

    #[test]
    fn rejects_wasi_and_unknown_host_imports() {
        let imports = section(
            2,
            &[
                1, 22, b'w', b'a', b's', b'i', b'_', b's', b'n', b'a', b'p', b's', b'h', b'o',
                b't', b'_', b'p', b'r', b'e', b'v', b'i', b'e', b'w', b'1', 8, b'f', b'd', b'_',
                b'w', b'r', b'i', b't', b'e', 0, 0,
            ],
        );
        assert_eq!(
            validate_wasm_module(&module(&[imports])),
            Err(WasmPolicyError::UnsupportedImport)
        );
    }

    #[test]
    fn rejects_start_functions_unbounded_memory_and_tables() {
        assert_eq!(
            validate_wasm_module(&module(&[section(8, &[0])])),
            Err(WasmPolicyError::StartFunctionNotAllowed)
        );
        assert_eq!(
            validate_wasm_module(&module(&[section(5, &[1, 0, 1])])),
            Err(WasmPolicyError::MemoryLimit)
        );
        assert_eq!(
            validate_wasm_module(&module(&[section(5, &[1, 1, 1, 65])])),
            Err(WasmPolicyError::MemoryLimit)
        );
        assert_eq!(
            validate_wasm_module(&module(&[section(4, &[1])])),
            Err(WasmPolicyError::MalformedSection)
        );
        let table = validate_wasm_module(&module(&[section(4, &[1, 0x70, 1, 1, 128, 8])])).unwrap();
        assert_eq!(table.table_max_elements, 1_024);
        assert_eq!(
            validate_wasm_module(&module(&[section(4, &[1, 0x70, 1, 1, 129, 8])])),
            Err(WasmPolicyError::TableLimit)
        );
    }

    #[test]
    fn rejects_duplicate_out_of_order_and_truncated_sections() {
        assert_eq!(
            validate_wasm_module(&module(&[section(1, &[]), section(1, &[])])),
            Err(WasmPolicyError::DuplicateSection)
        );
        assert_eq!(
            validate_wasm_module(&module(&[section(5, &[0]), section(1, &[0])])),
            Err(WasmPolicyError::SectionOrder)
        );
        assert_eq!(
            validate_wasm_module(&[b"\0asm\x01\0\0\0".as_slice(), &[5, 9]].concat()),
            Err(WasmPolicyError::MalformedSection)
        );
    }
}
