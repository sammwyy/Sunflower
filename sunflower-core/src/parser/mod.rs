// Parses raw `.class` file bytes into a ClassNode AST.

mod reader;
mod attributes;
mod instructions;

use crate::ast::*;
use crate::error::SunflowerError;
use crate::types::{AccessFlags, Constant, ConstantPool, parse_method_descriptor, parse_type_descriptor};
use reader::ByteReader;

const MAGIC: u32 = 0xCAFEBABE;

pub struct ClassParser<'a> {
    reader: ByteReader<'a>,
}

impl<'a> ClassParser<'a> {
    pub fn new(bytes: &'a [u8]) -> Self {
        Self {
            reader: ByteReader::new(bytes),
        }
    }

    pub fn parse(&mut self) -> Result<ClassNode, SunflowerError> {
        let magic = self.reader.read_u32()?;
        if magic != MAGIC {
            return Err(SunflowerError::InvalidMagic);
        }

        let minor = self.reader.read_u16()?;
        let major = self.reader.read_u16()?;
        if major < 45 {
            return Err(SunflowerError::UnsupportedVersion { major, minor });
        }

        let cp = self.parse_constant_pool()?;

        let access_flags = self.reader.read_u16()?;
        let this_class = self.reader.read_u16()?;
        let super_class = self.reader.read_u16()?;

        let this_name = cp.get_class_name(this_class)?;
        let super_name = if super_class == 0 {
            None
        } else {
            Some(cp.get_class_name(super_class)?)
        };

        let interface_count = self.reader.read_u16()? as usize;
        let mut interfaces = Vec::with_capacity(interface_count);
        for _ in 0..interface_count {
            let idx = self.reader.read_u16()?;
            interfaces.push(cp.get_class_name(idx)?);
        }

        let field_count = self.reader.read_u16()? as usize;
        let mut fields = Vec::with_capacity(field_count);
        for _ in 0..field_count {
            fields.push(self.parse_field(&cp)?);
        }

        let method_count = self.reader.read_u16()? as usize;
        let mut methods = Vec::with_capacity(method_count);
        for _ in 0..method_count {
            methods.push(self.parse_method(&cp)?);
        }

        let attr_count = self.reader.read_u16()? as usize;
        let mut source_file = None;
        for _ in 0..attr_count {
            if let Some(sf) = attributes::parse_source_file_attr(&mut self.reader, &cp)? {
                source_file = Some(sf);
            } else {
                // Other class-level attributes are skipped.
            }
        }

        let (package, simple_name) = split_class_name(&this_name);
        let flags = AccessFlags(access_flags);

        let class_kind = if flags.is_annotation() {
            ClassKind::Annotation
        } else if flags.is_interface() {
            ClassKind::Interface
        } else if flags.is_enum() {
            ClassKind::Enum
        } else {
            ClassKind::Class
        };

        Ok(ClassNode {
            package,
            simple_name,
            access: access_flags,
            superclass: super_name,
            interfaces,
            fields,
            methods,
            source_file,
            class_kind,
        })
    }

    fn parse_constant_pool(&mut self) -> Result<ConstantPool, SunflowerError> {
        let count = self.reader.read_u16()? as usize;
        // Slot 0 is unused; entries are 1-indexed.
        let mut entries: Vec<Constant> = vec![Constant::Placeholder; count];
        let mut i = 1usize;
        while i < count {
            let tag = self.reader.read_u8()?;
            let entry = match tag {
                1 => {
                    let len = self.reader.read_u16()? as usize;
                    let bytes = self.reader.read_bytes(len)?;
                    Constant::Utf8(String::from_utf8(bytes.to_vec())?)
                }
                3  => Constant::Integer(self.reader.read_i32()?),
                4  => Constant::Float(f32::from_bits(self.reader.read_u32()?)),
                5  => {
                    let v = Constant::Long(self.reader.read_i64()?);
                    entries[i] = v;
                    i += 1;
                    entries[i] = Constant::Placeholder;
                    i += 1;
                    continue;
                }
                6  => {
                    let v = Constant::Double(f64::from_bits(self.reader.read_u64()?));
                    entries[i] = v;
                    i += 1;
                    entries[i] = Constant::Placeholder;
                    i += 1;
                    continue;
                }
                7  => Constant::Class { name_index: self.reader.read_u16()? },
                8  => Constant::String { string_index: self.reader.read_u16()? },
                9  => Constant::FieldRef {
                    class_index: self.reader.read_u16()?,
                    name_and_type_index: self.reader.read_u16()?,
                },
                10 => Constant::MethodRef {
                    class_index: self.reader.read_u16()?,
                    name_and_type_index: self.reader.read_u16()?,
                },
                11 => Constant::InterfaceMethodRef {
                    class_index: self.reader.read_u16()?,
                    name_and_type_index: self.reader.read_u16()?,
                },
                12 => Constant::NameAndType {
                    name_index: self.reader.read_u16()?,
                    descriptor_index: self.reader.read_u16()?,
                },
                15 => Constant::MethodHandle {
                    reference_kind: self.reader.read_u8()?,
                    reference_index: self.reader.read_u16()?,
                },
                16 => Constant::MethodType { descriptor_index: self.reader.read_u16()? },
                17 => Constant::Dynamic {
                    bootstrap_method_attr_index: self.reader.read_u16()?,
                    name_and_type_index: self.reader.read_u16()?,
                },
                18 => Constant::InvokeDynamic {
                    bootstrap_method_attr_index: self.reader.read_u16()?,
                    name_and_type_index: self.reader.read_u16()?,
                },
                19 => Constant::Module { name_index: self.reader.read_u16()? },
                20 => Constant::Package { name_index: self.reader.read_u16()? },
                _  => return Err(SunflowerError::InvalidConstantPoolTag(tag)),
            };
            entries[i] = entry;
            i += 1;
        }
        Ok(ConstantPool::new(entries))
    }

    fn parse_field(&mut self, cp: &ConstantPool) -> Result<FieldNode, SunflowerError> {
        let access = self.reader.read_u16()?;
        let name_index = self.reader.read_u16()?;
        let descriptor_index = self.reader.read_u16()?;
        let name = cp.get_utf8(name_index)?.to_owned();
        let descriptor = cp.get_utf8(descriptor_index)?.to_owned();
        let java_type = parse_type_descriptor(&descriptor);

        let attr_count = self.reader.read_u16()? as usize;
        let mut constant_value = None;
        for _ in 0..attr_count {
            if let Some(cv) = attributes::parse_constant_value_attr(&mut self.reader, cp)? {
                constant_value = Some(cv);
            }
        }

        Ok(FieldNode {
            name,
            descriptor,
            java_type,
            access,
            constant_value,
        })
    }

    fn parse_method(&mut self, cp: &ConstantPool) -> Result<MethodNode, SunflowerError> {
        let access = self.reader.read_u16()?;
        let name_index = self.reader.read_u16()?;
        let descriptor_index = self.reader.read_u16()?;
        let name = cp.get_utf8(name_index)?.to_owned();
        let descriptor = cp.get_utf8(descriptor_index)?.to_owned();

        let (param_types, return_type) = parse_method_descriptor(&descriptor);
        let params = param_types
            .into_iter()
            .enumerate()
            .map(|(i, t)| ParamNode {
                name: format!("arg{}", i),
                java_type: t,
            })
            .collect();

        let attr_count = self.reader.read_u16()? as usize;
        let mut body = None;
        let mut exceptions = Vec::new();
        for _ in 0..attr_count {
            let attr_name_idx = self.reader.read_u16()?;
            let attr_len = self.reader.read_u32()? as usize;
            let attr_name = cp.get_utf8(attr_name_idx).unwrap_or("").to_owned();

            match attr_name.as_str() {
                "Code" => {
                    body = Some(attributes::parse_code_attr(&mut self.reader, cp)?);
                }
                "Exceptions" => {
                    let ex_count = self.reader.read_u16()? as usize;
                    for _ in 0..ex_count {
                        let idx = self.reader.read_u16()?;
                        exceptions.push(cp.get_class_name(idx)?);
                    }
                }
                _ => {
                    self.reader.skip(attr_len)?;
                }
            }
        }

        Ok(MethodNode {
            name,
            descriptor,
            access,
            params,
            return_type,
            body,
            exceptions,
        })
    }
}

fn split_class_name(fqn: &str) -> (String, String) {
    match fqn.rfind('.') {
        Some(pos) => (fqn[..pos].to_owned(), fqn[pos + 1..].to_owned()),
        None => (String::new(), fqn.to_owned()),
    }
}
