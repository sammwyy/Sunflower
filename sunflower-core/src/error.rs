// Unified error type for all decompiler operations.

use thiserror::Error;

#[derive(Debug, Error)]
pub enum SunflowerError {
    #[error("invalid class file magic bytes")]
    InvalidMagic,

    #[error("unsupported class file version {major}.{minor}")]
    UnsupportedVersion { major: u16, minor: u16 },

    #[error("unexpected end of bytecode stream")]
    UnexpectedEof,

    #[error("invalid constant pool index {0}")]
    InvalidConstantPoolIndex(u16),

    #[error("invalid constant pool tag {0}")]
    InvalidConstantPoolTag(u8),

    #[error("class not found in registry: {0}")]
    ClassNotFound(String),

    #[error("failed to read JAR: {0}")]
    JarRead(String),

    #[error("failed to write ZIP: {0}")]
    ZipWrite(String),

    #[error("decompiler error: {0}")]
    Decompiler(String),

    #[error("unsupported opcode 0x{0:02x}")]
    UnsupportedOpcode(u8),

    #[error("utf8 decode error: {0}")]
    Utf8(#[from] std::string::FromUtf8Error),
}
