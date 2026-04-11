// Fine-grained AST node definitions for fields, methods and bytecode instructions.

/// A field declared in a class.
#[derive(Debug, Clone)]
pub struct FieldNode {
    pub name: String,
    pub descriptor: String,
    pub java_type: String,
    pub access: u16,
    pub constant_value: Option<ConstantValue>,
    pub signature: Option<String>,
    pub annotations: Vec<Annotation>,
}

/// A method (or constructor) declared in a class.
#[derive(Debug, Clone)]
pub struct MethodNode {
    pub name: String,
    pub descriptor: String,
    pub access: u16,
    pub params: Vec<ParamNode>,
    pub return_type: String,
    pub body: Option<MethodBody>,
    pub exceptions: Vec<String>,
    pub signature: Option<String>,
    pub annotations: Vec<Annotation>,
}

/// A single method parameter.
#[derive(Debug, Clone)]
pub struct ParamNode {
    pub name: String,
    pub java_type: String,
    pub annotations: Vec<Annotation>,
}

#[derive(Debug, Clone)]
pub struct Annotation {
    pub type_name: String,
    pub values: Vec<(String, AnnotationValue)>,
}

#[derive(Debug, Clone)]
pub enum AnnotationValue {
    Const(ConstantValue),
    Enum { type_name: String, value: String },
    Class(String),
    Annotation(Annotation),
    Array(Vec<AnnotationValue>),
}

/// Debug symbol entry from the LocalVariableTable attribute.
#[derive(Debug, Clone)]
pub struct LocalVariable {
    /// Local slot index (matches ILoad/ALoad/etc. operand).
    pub slot: u16,
    /// Variable name as it appeared in source (e.g. `channelID`).
    pub name: String,
    /// JVM type descriptor (e.g. `Ljava/lang/String;`).
    pub descriptor: String,
}

/// The parsed body of a method.
#[derive(Debug, Clone)]
pub struct MethodBody {
    pub max_stack: u16,
    pub max_locals: u16,
    pub instructions: Vec<Instruction>,
    pub exception_table: Vec<ExceptionHandler>,
    /// Variable names from the LocalVariableTable debug attribute (may be empty).
    pub local_variables: Vec<LocalVariable>,
}

/// A single JVM bytecode instruction with its decoded operands.
#[derive(Debug, Clone)]
pub struct Instruction {
    pub offset: u32,
    pub opcode: Opcode,
}

/// A decoded JVM opcode with its operands already resolved.
#[derive(Debug, Clone)]
pub enum Opcode {
    // Constants
    Nop,
    AConstNull,
    IConst(i32),
    LConst(i64),
    FConst(f32),
    DConst(f64),
    BIPush(i8),
    SIPush(i16),
    Ldc(LdcValue),

    // Loads
    ILoad(u16),
    LLoad(u16),
    FLoad(u16),
    DLoad(u16),
    ALoad(u16),
    IALoad,
    LALoad,
    FALoad,
    DALoad,
    AALoad,
    BALoad,
    CALoad,
    SALoad,

    // Stores
    IStore(u16),
    LStore(u16),
    FStore(u16),
    DStore(u16),
    AStore(u16),
    IAStore,
    LAStore,
    FAStore,
    DAStore,
    AAStore,
    BAStore,
    CAStore,
    SAStore,

    // Stack
    Pop,
    Pop2,
    Dup,
    DupX1,
    DupX2,
    Dup2,
    Dup2X1,
    Dup2X2,
    Swap,

    // Arithmetic
    IAdd, LAdd, FAdd, DAdd,
    ISub, LSub, FSub, DSub,
    IMul, LMul, FMul, DMul,
    IDiv, LDiv, FDiv, DDiv,
    IRem, LRem, FRem, DRem,
    INeg, LNeg, FNeg, DNeg,
    IShl, LShl, IShr, LShr, IUShr, LUShr,
    IAnd, LAnd, IOr, LOr, IXor, LXor,
    IInc { index: u16, amount: i16 },

    // Conversions
    I2L, I2F, I2D, L2I, L2F, L2D,
    F2I, F2L, F2D, D2I, D2L, D2F,
    I2B, I2C, I2S,

    // Comparisons
    LCmp, FCmpL, FCmpG, DCmpL, DCmpG,
    IfEq(i32), IfNe(i32), IfLt(i32), IfGe(i32), IfGt(i32), IfLe(i32),
    IfICmpEq(i32), IfICmpNe(i32), IfICmpLt(i32), IfICmpGe(i32),
    IfICmpGt(i32), IfICmpLe(i32),
    IfACmpEq(i32), IfACmpNe(i32),

    // Control
    Goto(i32),
    Jsr(i32),
    Ret(u16),
    TableSwitch { default: i32, low: i32, high: i32, offsets: Vec<i32> },
    LookupSwitch { default: i32, pairs: Vec<(i32, i32)> },

    // Returns
    IReturn, LReturn, FReturn, DReturn, AReturn, Return,

    // Field access
    GetStatic { class: String, name: String, descriptor: String },
    PutStatic { class: String, name: String, descriptor: String },
    GetField  { class: String, name: String, descriptor: String },
    PutField  { class: String, name: String, descriptor: String },

    // Method invocations
    InvokeVirtual   { class: String, name: String, descriptor: String },
    InvokeSpecial   { class: String, name: String, descriptor: String },
    InvokeStatic    { class: String, name: String, descriptor: String },
    InvokeInterface { class: String, name: String, descriptor: String },
    InvokeDynamic   { name: String, descriptor: String },

    // Objects
    New(String),
    NewArray(ArrayType),
    ANewArray(String),
    ArrayLength,
    AThrow,
    CheckCast(String),
    InstanceOf(String),
    MonitorEnter,
    MonitorExit,

    // Wide prefix (handled transparently during parsing)
    MultiANewArray { class: String, dimensions: u8 },
    IfNull(i32),
    IfNonNull(i32),

    // Unknown or not yet implemented
    Unknown(u8),
}

/// Value carried by an LDC instruction.
#[derive(Debug, Clone)]
pub enum LdcValue {
    Int(i32),
    Float(f32),
    Long(i64),
    Double(f64),
    String(String),
    Class(String),
}

/// Primitive array type codes for the NEWARRAY instruction.
#[derive(Debug, Clone)]
pub enum ArrayType {
    Boolean,
    Char,
    Float,
    Double,
    Byte,
    Short,
    Int,
    Long,
}

impl ArrayType {
    pub fn from_code(code: u8) -> Self {
        match code {
            4  => ArrayType::Boolean,
            5  => ArrayType::Char,
            6  => ArrayType::Float,
            7  => ArrayType::Double,
            8  => ArrayType::Byte,
            9  => ArrayType::Short,
            10 => ArrayType::Int,
            11 => ArrayType::Long,
            _  => ArrayType::Int,
        }
    }

    pub fn as_str(&self) -> &'static str {
        match self {
            ArrayType::Boolean => "boolean",
            ArrayType::Char    => "char",
            ArrayType::Float   => "float",
            ArrayType::Double  => "double",
            ArrayType::Byte    => "byte",
            ArrayType::Short   => "short",
            ArrayType::Int     => "int",
            ArrayType::Long    => "long",
        }
    }
}

/// Exception handler entry from the Code attribute.
#[derive(Debug, Clone)]
pub struct ExceptionHandler {
    pub start_pc: u16,
    pub end_pc: u16,
    pub handler_pc: u16,
    pub catch_type: Option<String>,
}

/// Compile-time constant value attached to a field.
#[derive(Debug, Clone)]
pub enum ConstantValue {
    Int(i32),
    Long(i64),
    Float(f32),
    Double(f64),
    String(String),
}
