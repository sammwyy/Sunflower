// Decodes the raw bytecode stream of a Code attribute into Instruction nodes.

use crate::ast::nodes::{ArrayType, Instruction, LdcValue, Opcode};
use crate::error::SunflowerError;
use crate::types::{Constant, ConstantPool};
use super::reader::ByteReader;

/// Decodes all instructions from a code byte slice into a vector of Instruction nodes.
pub fn parse_instructions(
    reader: &mut ByteReader,
    cp: &ConstantPool,
) -> Result<Vec<Instruction>, SunflowerError> {
    let mut instructions = Vec::new();

    loop {
        let offset = reader.pos() as u32;
        let opcode_byte = match reader.read_u8() {
            Ok(b) => b,
            Err(SunflowerError::UnexpectedEof) => break,
            Err(e) => return Err(e),
        };

        let opcode = decode_opcode(opcode_byte, offset, reader, cp)?;
        instructions.push(Instruction { offset, opcode });
    }

    Ok(instructions)
}

fn resolve_method_ref(
    cp: &ConstantPool,
    index: u16,
) -> Result<(String, String, String), SunflowerError> {
    let (class_index, nat_index) = match cp.get(index)? {
        Constant::MethodRef { class_index, name_and_type_index } |
        Constant::InterfaceMethodRef { class_index, name_and_type_index } => {
            (*class_index, *name_and_type_index)
        }
        _ => return Err(SunflowerError::InvalidConstantPoolIndex(index)),
    };
    let class = cp.get_class_name(class_index)?;
    let (name, descriptor) = cp.get_name_and_type(nat_index)?;
    Ok((class, name, descriptor))
}

fn resolve_field_ref(
    cp: &ConstantPool,
    index: u16,
) -> Result<(String, String, String), SunflowerError> {
    let (class_index, nat_index) = match cp.get(index)? {
        Constant::FieldRef { class_index, name_and_type_index } => {
            (*class_index, *name_and_type_index)
        }
        _ => return Err(SunflowerError::InvalidConstantPoolIndex(index)),
    };
    let class = cp.get_class_name(class_index)?;
    let (name, descriptor) = cp.get_name_and_type(nat_index)?;
    Ok((class, name, descriptor))
}

fn ldc_from_cp(cp: &ConstantPool, index: u16) -> Result<LdcValue, SunflowerError> {
    match cp.get(index)? {
        Constant::Integer(v) => Ok(LdcValue::Int(*v)),
        Constant::Float(v)   => Ok(LdcValue::Float(*v)),
        Constant::Long(v)    => Ok(LdcValue::Long(*v)),
        Constant::Double(v)  => Ok(LdcValue::Double(*v)),
        Constant::String { string_index } => {
            Ok(LdcValue::String(cp.get_utf8(*string_index)?.to_owned()))
        }
        Constant::Class { name_index } => {
            Ok(LdcValue::Class(cp.get_utf8(*name_index)?.replace('/', ".")))
        }
        _ => Err(SunflowerError::InvalidConstantPoolIndex(index)),
    }
}

#[allow(clippy::too_many_lines)]
fn decode_opcode(
    byte: u8,
    offset: u32,
    r: &mut ByteReader,
    cp: &ConstantPool,
) -> Result<Opcode, SunflowerError> {
    let op = match byte {
        0x00 => Opcode::Nop,
        0x01 => Opcode::AConstNull,
        0x02 => Opcode::IConst(-1),
        0x03 => Opcode::IConst(0),
        0x04 => Opcode::IConst(1),
        0x05 => Opcode::IConst(2),
        0x06 => Opcode::IConst(3),
        0x07 => Opcode::IConst(4),
        0x08 => Opcode::IConst(5),
        0x09 => Opcode::LConst(0),
        0x0a => Opcode::LConst(1),
        0x0b => Opcode::FConst(0.0),
        0x0c => Opcode::FConst(1.0),
        0x0d => Opcode::FConst(2.0),
        0x0e => Opcode::DConst(0.0),
        0x0f => Opcode::DConst(1.0),
        0x10 => Opcode::BIPush(r.read_i8()?),
        0x11 => Opcode::SIPush(r.read_i16()?),
        0x12 => { let idx = r.read_u8()? as u16; Opcode::Ldc(ldc_from_cp(cp, idx)?) }
        0x13 => { let idx = r.read_u16()?; Opcode::Ldc(ldc_from_cp(cp, idx)?) }
        0x14 => { let idx = r.read_u16()?; Opcode::Ldc(ldc_from_cp(cp, idx)?) }

        0x15 => Opcode::ILoad(r.read_u8()? as u16),
        0x16 => Opcode::LLoad(r.read_u8()? as u16),
        0x17 => Opcode::FLoad(r.read_u8()? as u16),
        0x18 => Opcode::DLoad(r.read_u8()? as u16),
        0x19 => Opcode::ALoad(r.read_u8()? as u16),
        0x1a..=0x1d => Opcode::ILoad((byte - 0x1a) as u16),
        0x1e..=0x21 => Opcode::LLoad((byte - 0x1e) as u16),
        0x22..=0x25 => Opcode::FLoad((byte - 0x22) as u16),
        0x26..=0x29 => Opcode::DLoad((byte - 0x26) as u16),
        0x2a..=0x2d => Opcode::ALoad((byte - 0x2a) as u16),
        0x2e => Opcode::IALoad,
        0x2f => Opcode::LALoad,
        0x30 => Opcode::FALoad,
        0x31 => Opcode::DALoad,
        0x32 => Opcode::AALoad,
        0x33 => Opcode::BALoad,
        0x34 => Opcode::CALoad,
        0x35 => Opcode::SALoad,

        0x36 => Opcode::IStore(r.read_u8()? as u16),
        0x37 => Opcode::LStore(r.read_u8()? as u16),
        0x38 => Opcode::FStore(r.read_u8()? as u16),
        0x39 => Opcode::DStore(r.read_u8()? as u16),
        0x3a => Opcode::AStore(r.read_u8()? as u16),
        0x3b..=0x3e => Opcode::IStore((byte - 0x3b) as u16),
        0x3f..=0x42 => Opcode::LStore((byte - 0x3f) as u16),
        0x43..=0x46 => Opcode::FStore((byte - 0x43) as u16),
        0x47..=0x4a => Opcode::DStore((byte - 0x47) as u16),
        0x4b..=0x4e => Opcode::AStore((byte - 0x4b) as u16),
        0x4f => Opcode::IAStore,
        0x50 => Opcode::LAStore,
        0x51 => Opcode::FAStore,
        0x52 => Opcode::DAStore,
        0x53 => Opcode::AAStore,
        0x54 => Opcode::BAStore,
        0x55 => Opcode::CAStore,
        0x56 => Opcode::SAStore,

        0x57 => Opcode::Pop,
        0x58 => Opcode::Pop2,
        0x59 => Opcode::Dup,
        0x5a => Opcode::DupX1,
        0x5b => Opcode::DupX2,
        0x5c => Opcode::Dup2,
        0x5d => Opcode::Dup2X1,
        0x5e => Opcode::Dup2X2,
        0x5f => Opcode::Swap,

        0x60 => Opcode::IAdd, 0x61 => Opcode::LAdd, 0x62 => Opcode::FAdd, 0x63 => Opcode::DAdd,
        0x64 => Opcode::ISub, 0x65 => Opcode::LSub, 0x66 => Opcode::FSub, 0x67 => Opcode::DSub,
        0x68 => Opcode::IMul, 0x69 => Opcode::LMul, 0x6a => Opcode::FMul, 0x6b => Opcode::DMul,
        0x6c => Opcode::IDiv, 0x6d => Opcode::LDiv, 0x6e => Opcode::FDiv, 0x6f => Opcode::DDiv,
        0x70 => Opcode::IRem, 0x71 => Opcode::LRem, 0x72 => Opcode::FRem, 0x73 => Opcode::DRem,
        0x74 => Opcode::INeg, 0x75 => Opcode::LNeg, 0x76 => Opcode::FNeg, 0x77 => Opcode::DNeg,
        0x78 => Opcode::IShl, 0x79 => Opcode::LShl, 0x7a => Opcode::IShr, 0x7b => Opcode::LShr,
        0x7c => Opcode::IUShr, 0x7d => Opcode::LUShr,
        0x7e => Opcode::IAnd, 0x7f => Opcode::LAnd,
        0x80 => Opcode::IOr,  0x81 => Opcode::LOr,
        0x82 => Opcode::IXor, 0x83 => Opcode::LXor,
        0x84 => {
            let index  = r.read_u8()? as u16;
            let amount = r.read_i8()? as i16;
            Opcode::IInc { index, amount }
        }

        0x85 => Opcode::I2L, 0x86 => Opcode::I2F, 0x87 => Opcode::I2D,
        0x88 => Opcode::L2I, 0x89 => Opcode::L2F, 0x8a => Opcode::L2D,
        0x8b => Opcode::F2I, 0x8c => Opcode::F2L, 0x8d => Opcode::F2D,
        0x8e => Opcode::D2I, 0x8f => Opcode::D2L, 0x90 => Opcode::D2F,
        0x91 => Opcode::I2B, 0x92 => Opcode::I2C, 0x93 => Opcode::I2S,

        0x94 => Opcode::LCmp,
        0x95 => Opcode::FCmpL, 0x96 => Opcode::FCmpG,
        0x97 => Opcode::DCmpL, 0x98 => Opcode::DCmpG,

        0x99 => Opcode::IfEq(offset as i32 + r.read_i16()? as i32),
        0x9a => Opcode::IfNe(offset as i32 + r.read_i16()? as i32),
        0x9b => Opcode::IfLt(offset as i32 + r.read_i16()? as i32),
        0x9c => Opcode::IfGe(offset as i32 + r.read_i16()? as i32),
        0x9d => Opcode::IfGt(offset as i32 + r.read_i16()? as i32),
        0x9e => Opcode::IfLe(offset as i32 + r.read_i16()? as i32),
        0x9f => Opcode::IfICmpEq(offset as i32 + r.read_i16()? as i32),
        0xa0 => Opcode::IfICmpNe(offset as i32 + r.read_i16()? as i32),
        0xa1 => Opcode::IfICmpLt(offset as i32 + r.read_i16()? as i32),
        0xa2 => Opcode::IfICmpGe(offset as i32 + r.read_i16()? as i32),
        0xa3 => Opcode::IfICmpGt(offset as i32 + r.read_i16()? as i32),
        0xa4 => Opcode::IfICmpLe(offset as i32 + r.read_i16()? as i32),
        0xa5 => Opcode::IfACmpEq(offset as i32 + r.read_i16()? as i32),
        0xa6 => Opcode::IfACmpNe(offset as i32 + r.read_i16()? as i32),

        0xa7 => Opcode::Goto(offset as i32 + r.read_i16()? as i32),
        0xa8 => Opcode::Jsr(offset as i32 + r.read_i16()? as i32),
        0xa9 => Opcode::Ret(r.read_u8()? as u16),

        0xaa => {
            // tableswitch - pad to 4-byte alignment
            let base = offset as usize + 1;
            r.align4(base)?;
            let default = r.read_i32()?;
            let low     = r.read_i32()?;
            let high    = r.read_i32()?;
            let count   = (high - low + 1) as usize;
            let mut offsets = Vec::with_capacity(count);
            for _ in 0..count {
                offsets.push(offset as i32 + r.read_i32()?);
            }
            Opcode::TableSwitch { default: offset as i32 + default, low, high, offsets }
        }

        0xab => {
            // lookupswitch - pad to 4-byte alignment
            let base = offset as usize + 1;
            r.align4(base)?;
            let default    = r.read_i32()?;
            let pair_count = r.read_i32()? as usize;
            let mut pairs  = Vec::with_capacity(pair_count);
            for _ in 0..pair_count {
                let key    = r.read_i32()?;
                let branch = offset as i32 + r.read_i32()?;
                pairs.push((key, branch));
            }
            Opcode::LookupSwitch { default: offset as i32 + default, pairs }
        }

        0xac => Opcode::IReturn, 0xad => Opcode::LReturn, 0xae => Opcode::FReturn,
        0xaf => Opcode::DReturn, 0xb0 => Opcode::AReturn, 0xb1 => Opcode::Return,

        0xb2 => {
            let idx = r.read_u16()?;
            let (class, name, descriptor) = resolve_field_ref(cp, idx)?;
            Opcode::GetStatic { class, name, descriptor }
        }
        0xb3 => {
            let idx = r.read_u16()?;
            let (class, name, descriptor) = resolve_field_ref(cp, idx)?;
            Opcode::PutStatic { class, name, descriptor }
        }
        0xb4 => {
            let idx = r.read_u16()?;
            let (class, name, descriptor) = resolve_field_ref(cp, idx)?;
            Opcode::GetField { class, name, descriptor }
        }
        0xb5 => {
            let idx = r.read_u16()?;
            let (class, name, descriptor) = resolve_field_ref(cp, idx)?;
            Opcode::PutField { class, name, descriptor }
        }
        0xb6 => {
            let idx = r.read_u16()?;
            let (class, name, descriptor) = resolve_method_ref(cp, idx)?;
            Opcode::InvokeVirtual { class, name, descriptor }
        }
        0xb7 => {
            let idx = r.read_u16()?;
            let (class, name, descriptor) = resolve_method_ref(cp, idx)?;
            Opcode::InvokeSpecial { class, name, descriptor }
        }
        0xb8 => {
            let idx = r.read_u16()?;
            let (class, name, descriptor) = resolve_method_ref(cp, idx)?;
            Opcode::InvokeStatic { class, name, descriptor }
        }
        0xb9 => {
            let idx = r.read_u16()?;
            r.skip(2)?; // count + 0
            let (class, name, descriptor) = resolve_method_ref(cp, idx)?;
            Opcode::InvokeInterface { class, name, descriptor }
        }
        0xba => {
            let idx = r.read_u16()?;
            r.skip(2)?; // reserved bytes
            let (name, descriptor) = match cp.get(idx)? {
                Constant::InvokeDynamic { name_and_type_index, .. } => {
                    cp.get_name_and_type(*name_and_type_index)?
                }
                _ => return Err(SunflowerError::InvalidConstantPoolIndex(idx)),
            };
            Opcode::InvokeDynamic { name, descriptor }
        }

        0xbb => {
            let idx = r.read_u16()?;
            Opcode::New(cp.get_class_name(idx)?)
        }
        0xbc => Opcode::NewArray(ArrayType::from_code(r.read_u8()?)),
        0xbd => {
            let idx = r.read_u16()?;
            Opcode::ANewArray(cp.get_class_name(idx)?)
        }
        0xbe => Opcode::ArrayLength,
        0xbf => Opcode::AThrow,
        0xc0 => {
            let idx = r.read_u16()?;
            Opcode::CheckCast(cp.get_class_name(idx)?)
        }
        0xc1 => {
            let idx = r.read_u16()?;
            Opcode::InstanceOf(cp.get_class_name(idx)?)
        }
        0xc2 => Opcode::MonitorEnter,
        0xc3 => Opcode::MonitorExit,

        0xc4 => {
            // Wide prefix: re-read next opcode with u16 index
            let wide_byte = r.read_u8()?;
            match wide_byte {
                0x15 => Opcode::ILoad(r.read_u16()?),
                0x16 => Opcode::LLoad(r.read_u16()?),
                0x17 => Opcode::FLoad(r.read_u16()?),
                0x18 => Opcode::DLoad(r.read_u16()?),
                0x19 => Opcode::ALoad(r.read_u16()?),
                0x36 => Opcode::IStore(r.read_u16()?),
                0x37 => Opcode::LStore(r.read_u16()?),
                0x38 => Opcode::FStore(r.read_u16()?),
                0x39 => Opcode::DStore(r.read_u16()?),
                0x3a => Opcode::AStore(r.read_u16()?),
                0x84 => {
                    let index  = r.read_u16()?;
                    let amount = r.read_i16()?;
                    Opcode::IInc { index, amount }
                }
                _ => Opcode::Unknown(wide_byte),
            }
        }

        0xc5 => {
            let idx        = r.read_u16()?;
            let dimensions = r.read_u8()?;
            Opcode::MultiANewArray {
                class: cp.get_class_name(idx)?,
                dimensions,
            }
        }
        0xc6 => Opcode::IfNull(offset as i32 + r.read_i16()? as i32),
        0xc7 => Opcode::IfNonNull(offset as i32 + r.read_i16()? as i32),
        0xc8 => Opcode::Goto(offset as i32 + r.read_i32()?),
        0xc9 => Opcode::Jsr(offset as i32 + r.read_i32()?),

        other => Opcode::Unknown(other),
    };
    Ok(op)
}
