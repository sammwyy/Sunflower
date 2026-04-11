use super::instructions::parse_instructions;
use super::reader::ByteReader;
use crate::ast::nodes::{
    Annotation, AnnotationValue, ConstantValue, ExceptionHandler, LocalVariable, MethodBody,
};
use crate::ast::InnerClassNode;
use crate::error::SunflowerError;
use crate::types::{parse_type_descriptor, Constant, ConstantPool};

/// Parses an InnerClasses attribute.
pub fn parse_inner_classes_attr(
    reader: &mut ByteReader,
    cp: &ConstantPool,
) -> Result<Vec<InnerClassNode>, SunflowerError> {
    let count = reader.read_u16()? as usize;
    let mut classes = Vec::with_capacity(count);
    for _ in 0..count {
        let inner_idx = reader.read_u16()?;
        let outer_idx = reader.read_u16()?;
        let name_idx = reader.read_u16()?;
        let access = reader.read_u16()?;

        classes.push(InnerClassNode {
            inner_class: cp.get_class_name(inner_idx)?,
            outer_class: if outer_idx == 0 {
                None
            } else {
                Some(cp.get_class_name(outer_idx)?)
            },
            inner_name: if name_idx == 0 {
                None
            } else {
                Some(cp.get_utf8(name_idx)?.to_owned())
            },
            access,
        });
    }
    Ok(classes)
}

/// Parses a list of annotations (e.g. RuntimeVisibleAnnotations).
pub fn parse_annotations(
    reader: &mut ByteReader,
    cp: &ConstantPool,
) -> Result<Vec<Annotation>, SunflowerError> {
    let count = reader.read_u16()? as usize;
    let mut annotations = Vec::with_capacity(count);
    for _ in 0..count {
        annotations.push(parse_annotation(reader, cp)?);
    }
    Ok(annotations)
}

fn parse_annotation(
    reader: &mut ByteReader,
    cp: &ConstantPool,
) -> Result<Annotation, SunflowerError> {
    let type_name_idx = reader.read_u16()?;
    let type_name = parse_type_descriptor(cp.get_utf8(type_name_idx)?);
    let pair_count = reader.read_u16()? as usize;
    let mut values = Vec::with_capacity(pair_count);
    for _ in 0..pair_count {
        let name_idx = reader.read_u16()?;
        let name = cp.get_utf8(name_idx)?.to_owned();
        let value = parse_annotation_value(reader, cp)?;
        values.push((name, value));
    }
    Ok(Annotation { type_name, values })
}

fn parse_annotation_value(
    reader: &mut ByteReader,
    cp: &ConstantPool,
) -> Result<AnnotationValue, SunflowerError> {
    let tag = reader.read_u8()? as char;
    match tag {
        'B' | 'C' | 'D' | 'F' | 'I' | 'J' | 'S' | 'Z' | 's' => {
            let idx = reader.read_u16()?;
            let val = match cp.get(idx)? {
                Constant::Integer(v) => ConstantValue::Int(*v),
                Constant::Long(v) => ConstantValue::Long(*v),
                Constant::Float(v) => ConstantValue::Float(*v),
                Constant::Double(v) => ConstantValue::Double(*v),
                Constant::Utf8(s) => ConstantValue::String(s.clone()),
                Constant::String { string_index } => {
                    ConstantValue::String(cp.get_utf8(*string_index)?.to_owned())
                }
                _ => ConstantValue::Int(0),
            };
            Ok(AnnotationValue::Const(val))
        }
        'e' => {
            let type_idx = reader.read_u16()?;
            let val_idx = reader.read_u16()?;
            Ok(AnnotationValue::Enum {
                type_name: parse_type_descriptor(cp.get_utf8(type_idx)?),
                value: cp.get_utf8(val_idx)?.to_owned(),
            })
        }
        'c' => {
            let idx = reader.read_u16()?;
            Ok(AnnotationValue::Class(parse_type_descriptor(
                cp.get_utf8(idx)?,
            )))
        }
        '@' => Ok(AnnotationValue::Annotation(parse_annotation(reader, cp)?)),
        '[' => {
            let count = reader.read_u16()? as usize;
            let mut values = Vec::with_capacity(count);
            for _ in 0..count {
                values.push(parse_annotation_value(reader, cp)?);
            }
            Ok(AnnotationValue::Array(values))
        }
        _ => Err(SunflowerError::InvalidConstantPoolTag(tag as u8)), // Reuse tag error
    }
}

/// Parses a Code attribute and returns a MethodBody.
pub fn parse_code_attr(
    reader: &mut ByteReader,
    cp: &ConstantPool,
) -> Result<MethodBody, SunflowerError> {
    let max_stack = reader.read_u16()?;
    let max_locals = reader.read_u16()?;
    let code_len = reader.read_u32()? as usize;

    let mut code_reader = reader.sub_reader(code_len)?;
    let instructions = parse_instructions(&mut code_reader, cp)?;

    let exception_count = reader.read_u16()? as usize;
    let mut exception_table = Vec::with_capacity(exception_count);
    for _ in 0..exception_count {
        let start_pc = reader.read_u16()?;
        let end_pc = reader.read_u16()?;
        let handler_pc = reader.read_u16()?;
        let catch_idx = reader.read_u16()?;
        let catch_type = if catch_idx == 0 {
            None
        } else {
            Some(cp.get_class_name(catch_idx)?)
        };
        exception_table.push(ExceptionHandler {
            start_pc,
            end_pc,
            handler_pc,
            catch_type,
        });
    }

    let sub_attr_count = reader.read_u16()? as usize;
    let mut local_variables: Vec<LocalVariable> = Vec::new();
    for _ in 0..sub_attr_count {
        let sub_name_idx = reader.read_u16()?;
        let sub_len = reader.read_u32()? as usize;
        let sub_name = cp.get_utf8(sub_name_idx).unwrap_or("").to_owned();
        match sub_name.as_str() {
            "LocalVariableTable" => {
                let lv_count = reader.read_u16()? as usize;
                for _ in 0..lv_count {
                    let _start_pc = reader.read_u16()?;
                    let _length = reader.read_u16()?;
                    let name_idx = reader.read_u16()?;
                    let desc_idx = reader.read_u16()?;
                    let slot = reader.read_u16()?;
                    let name = cp.get_utf8(name_idx).unwrap_or("?").to_owned();
                    let descriptor = cp.get_utf8(desc_idx).unwrap_or("").to_owned();
                    local_variables.push(LocalVariable {
                        slot,
                        name,
                        descriptor,
                    });
                }
            }
            _ => {
                reader.skip(sub_len)?;
            }
        }
    }

    Ok(MethodBody {
        max_stack,
        max_locals,
        instructions,
        exception_table,
        local_variables,
    })
}
