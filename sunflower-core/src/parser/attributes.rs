// Parsers for individual class file attribute structures.

use crate::ast::nodes::{ConstantValue, ExceptionHandler, LocalVariable, MethodBody};
use crate::error::SunflowerError;
use crate::types::{Constant, ConstantPool};
use super::reader::ByteReader;
use super::instructions::parse_instructions;

/// Parses a ConstantValue attribute if the next attribute in `reader` has that name.
/// Always consumes exactly one attribute (name index + length + data).
pub fn parse_constant_value_attr(
    reader: &mut ByteReader,
    cp: &ConstantPool,
) -> Result<Option<ConstantValue>, SunflowerError> {
    let attr_name_idx = reader.read_u16()?;
    let attr_len = reader.read_u32()? as usize;
    let attr_name = cp.get_utf8(attr_name_idx).unwrap_or("").to_owned();

    if attr_name != "ConstantValue" {
        reader.skip(attr_len)?;
        return Ok(None);
    }

    let cv_index = reader.read_u16()?;
    let value = match cp.get(cv_index)? {
        Constant::Integer(v) => ConstantValue::Int(*v),
        Constant::Long(v)    => ConstantValue::Long(*v),
        Constant::Float(v)   => ConstantValue::Float(*v),
        Constant::Double(v)  => ConstantValue::Double(*v),
        Constant::String { string_index } => {
            ConstantValue::String(cp.get_utf8(*string_index)?.to_owned())
        }
        _ => return Ok(None),
    };
    Ok(Some(value))
}

/// Parses a SourceFile attribute, returning the source file name.
pub fn parse_source_file_attr(
    reader: &mut ByteReader,
    cp: &ConstantPool,
) -> Result<Option<String>, SunflowerError> {
    let attr_name_idx = reader.read_u16()?;
    let attr_len = reader.read_u32()? as usize;
    let attr_name = cp.get_utf8(attr_name_idx).unwrap_or("").to_owned();

    if attr_name != "SourceFile" {
        reader.skip(attr_len)?;
        return Ok(None);
    }

    let sf_index = reader.read_u16()?;
    Ok(Some(cp.get_utf8(sf_index)?.to_owned()))
}

/// Parses a Code attribute and returns a MethodBody.
/// Assumes the caller has already consumed the attribute name index and length.
pub fn parse_code_attr(
    reader: &mut ByteReader,
    cp: &ConstantPool,
) -> Result<MethodBody, SunflowerError> {
    let max_stack  = reader.read_u16()?;
    let max_locals = reader.read_u16()?;
    let code_len   = reader.read_u32()? as usize;

    let mut code_reader = reader.sub_reader(code_len)?;
    let instructions = parse_instructions(&mut code_reader, cp)?;

    let exception_count = reader.read_u16()? as usize;
    let mut exception_table = Vec::with_capacity(exception_count);
    for _ in 0..exception_count {
        let start_pc   = reader.read_u16()?;
        let end_pc     = reader.read_u16()?;
        let handler_pc = reader.read_u16()?;
        let catch_idx  = reader.read_u16()?;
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

    // Parse Code sub-attributes: extract LocalVariableTable, skip others.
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
                    let _start_pc  = reader.read_u16()?;
                    let _length    = reader.read_u16()?;
                    let name_idx   = reader.read_u16()?;
                    let desc_idx   = reader.read_u16()?;
                    let slot       = reader.read_u16()?;
                    let name       = cp.get_utf8(name_idx).unwrap_or("?").to_owned();
                    let descriptor = cp.get_utf8(desc_idx).unwrap_or("").to_owned();
                    local_variables.push(LocalVariable { slot, name, descriptor });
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
