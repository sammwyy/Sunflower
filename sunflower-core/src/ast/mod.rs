// Abstract Syntax Tree node types produced by the class file parser.

pub mod nodes;
pub use nodes::*;

/// The top-level AST node representing a single `.class` file.
#[derive(Debug, Clone)]
pub struct ClassNode {
    pub package: String,
    pub simple_name: String,
    pub access: u16,
    pub superclass: Option<String>,
    pub interfaces: Vec<String>,
    pub fields: Vec<FieldNode>,
    pub methods: Vec<MethodNode>,
    pub source_file: Option<String>,
    pub class_kind: ClassKind,
    pub signature: Option<String>,
    pub inner_classes: Vec<InnerClassNode>,
    pub annotations: Vec<Annotation>,
}

#[derive(Debug, Clone)]
pub struct InnerClassNode {
    pub inner_class: String,
    pub outer_class: Option<String>,
    pub inner_name: Option<String>,
    pub access: u16,
}

impl ClassNode {
    /// Returns the fully-qualified class name, e.g. `com.example.Foo`.
    pub fn fully_qualified_name(&self) -> String {
        if self.package.is_empty() {
            self.simple_name.clone()
        } else {
            format!("{}.{}", self.package, self.simple_name)
        }
    }
}

/// Distinguishes between class, interface, enum and annotation types.
#[derive(Debug, Clone, PartialEq)]
pub enum ClassKind {
    Class,
    Interface,
    Enum,
    Annotation,
}
