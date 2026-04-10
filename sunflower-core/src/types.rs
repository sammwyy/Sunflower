// Constant pool entries and descriptor parsing utilities.

use crate::error::SunflowerError;

/// Every possible constant pool entry as defined in the JVM spec.
#[derive(Debug, Clone)]
pub enum Constant {
    Utf8(String),
    Integer(i32),
    Float(f32),
    Long(i64),
    Double(f64),
    Class { name_index: u16 },
    String { string_index: u16 },
    FieldRef { class_index: u16, name_and_type_index: u16 },
    MethodRef { class_index: u16, name_and_type_index: u16 },
    InterfaceMethodRef { class_index: u16, name_and_type_index: u16 },
    NameAndType { name_index: u16, descriptor_index: u16 },
    MethodHandle { reference_kind: u8, reference_index: u16 },
    MethodType { descriptor_index: u16 },
    Dynamic { bootstrap_method_attr_index: u16, name_and_type_index: u16 },
    InvokeDynamic { bootstrap_method_attr_index: u16, name_and_type_index: u16 },
    Module { name_index: u16 },
    Package { name_index: u16 },
    /// Placeholder for Long/Double entries that occupy two slots.
    Placeholder,
}

/// A resolved constant pool that provides convenient lookup methods.
pub struct ConstantPool {
    entries: Vec<Constant>,
}

impl ConstantPool {
    pub fn new(entries: Vec<Constant>) -> Self {
        Self { entries }
    }

    pub fn get(&self, index: u16) -> Result<&Constant, SunflowerError> {
        let i = index as usize;
        self.entries
            .get(i)
            .ok_or(SunflowerError::InvalidConstantPoolIndex(index))
    }

    pub fn get_utf8(&self, index: u16) -> Result<&str, SunflowerError> {
        match self.get(index)? {
            Constant::Utf8(s) => Ok(s.as_str()),
            _ => Err(SunflowerError::InvalidConstantPoolIndex(index)),
        }
    }

    pub fn get_class_name(&self, index: u16) -> Result<String, SunflowerError> {
        match self.get(index)? {
            Constant::Class { name_index } => {
                let raw = self.get_utf8(*name_index)?;
                Ok(raw.replace('/', "."))
            }
            _ => Err(SunflowerError::InvalidConstantPoolIndex(index)),
        }
    }

    pub fn get_name_and_type(
        &self,
        index: u16,
    ) -> Result<(String, String), SunflowerError> {
        match self.get(index)? {
            Constant::NameAndType {
                name_index,
                descriptor_index,
            } => {
                let name = self.get_utf8(*name_index)?.to_owned();
                let descriptor = self.get_utf8(*descriptor_index)?.to_owned();
                Ok((name, descriptor))
            }
            _ => Err(SunflowerError::InvalidConstantPoolIndex(index)),
        }
    }
}

/// Access flags bit masks as defined by the JVM spec.
pub struct AccessFlags(pub u16);

impl AccessFlags {
    pub fn is_public(&self) -> bool { self.0 & 0x0001 != 0 }
    pub fn is_private(&self) -> bool { self.0 & 0x0002 != 0 }
    pub fn is_protected(&self) -> bool { self.0 & 0x0004 != 0 }
    pub fn is_static(&self) -> bool { self.0 & 0x0008 != 0 }
    pub fn is_final(&self) -> bool { self.0 & 0x0010 != 0 }
    pub fn is_synchronized(&self) -> bool { self.0 & 0x0020 != 0 }
    pub fn is_volatile(&self) -> bool { self.0 & 0x0040 != 0 }
    pub fn is_transient(&self) -> bool { self.0 & 0x0080 != 0 }
    pub fn is_native(&self) -> bool { self.0 & 0x0100 != 0 }
    pub fn is_interface(&self) -> bool { self.0 & 0x0200 != 0 }
    pub fn is_abstract(&self) -> bool { self.0 & 0x0400 != 0 }
    pub fn is_strict(&self) -> bool { self.0 & 0x0800 != 0 }
    pub fn is_enum(&self) -> bool { self.0 & 0x4000 != 0 }
    pub fn is_annotation(&self) -> bool { self.0 & 0x2000 != 0 }

    pub fn visibility(&self) -> &'static str {
        if self.is_public() { "public" }
        else if self.is_protected() { "protected" }
        else if self.is_private() { "private" }
        else { "" }
    }
}

/// Parses a JVM type descriptor string into a human-readable Java type name.
/// e.g. `Ljava/lang/String;` -> `String`, `[I` -> `int[]`.
pub fn parse_type_descriptor(descriptor: &str) -> String {
    parse_descriptor_inner(descriptor).0
}

fn parse_descriptor_inner(descriptor: &str) -> (String, usize) {
    let bytes = descriptor.as_bytes();
    if bytes.is_empty() {
        return ("void".to_owned(), 0);
    }
    match bytes[0] {
        b'B' => ("byte".to_owned(), 1),
        b'C' => ("char".to_owned(), 1),
        b'D' => ("double".to_owned(), 1),
        b'F' => ("float".to_owned(), 1),
        b'I' => ("int".to_owned(), 1),
        b'J' => ("long".to_owned(), 1),
        b'S' => ("short".to_owned(), 1),
        b'Z' => ("boolean".to_owned(), 1),
        b'V' => ("void".to_owned(), 1),
        b'[' => {
            let (inner, consumed) = parse_descriptor_inner(&descriptor[1..]);
            (format!("{}[]", inner), consumed + 1)
        }
        b'L' => {
            if let Some(end) = descriptor.find(';') {
                let class_name = &descriptor[1..end];
                let simple = class_name
                    .replace('/', ".")
                    .split('.')
                    .last()
                    .unwrap_or(class_name)
                    .to_owned();
                (simple, end + 1)
            } else {
                (descriptor.to_owned(), descriptor.len())
            }
        }
        _ => (descriptor.to_owned(), 1),
    }
}

/// Parses a full method descriptor `(ILjava/lang/String;)V` into
/// `(param_types, return_type)`.
pub fn parse_method_descriptor(descriptor: &str) -> (Vec<String>, String) {
    let mut params = Vec::new();
    let mut i = 0;
    let bytes = descriptor.as_bytes();

    if bytes.first() == Some(&b'(') {
        i = 1;
        while i < bytes.len() && bytes[i] != b')' {
            let (ty, consumed) = parse_descriptor_inner(&descriptor[i..]);
            params.push(ty);
            i += consumed;
        }
        i += 1; // skip ')'
    }

    let ret = if i < descriptor.len() {
        parse_descriptor_inner(&descriptor[i..]).0
    } else {
        "void".to_owned()
    };

    (params, ret)
}
