// Serializable response types for structured JS interop (reserved for future use).
//
// These types can be extended to expose richer AST information to JavaScript
// without requiring full serde serialization of internal AST nodes.

use wasm_bindgen::prelude::*;

/// A lightweight summary of a loaded class, safe to return to JavaScript.
#[wasm_bindgen]
pub struct ClassSummary {
    fqn: String,
    kind: String,
    field_count: usize,
    method_count: usize,
}

#[wasm_bindgen]
impl ClassSummary {
    #[wasm_bindgen(getter)]
    pub fn fqn(&self) -> String {
        self.fqn.clone()
    }

    #[wasm_bindgen(getter)]
    pub fn kind(&self) -> String {
        self.kind.clone()
    }

    #[wasm_bindgen(getter, js_name = fieldCount)]
    pub fn field_count(&self) -> usize {
        self.field_count
    }

    #[wasm_bindgen(getter, js_name = methodCount)]
    pub fn method_count(&self) -> usize {
        self.method_count
    }
}

impl ClassSummary {
    pub fn from_ast(ast: &sunflower_core::ast::ClassNode) -> Self {
        let kind = match ast.class_kind {
            sunflower_core::ast::ClassKind::Interface  => "interface",
            sunflower_core::ast::ClassKind::Enum       => "enum",
            sunflower_core::ast::ClassKind::Annotation => "annotation",
            sunflower_core::ast::ClassKind::Class      => "class",
        }
        .to_owned();

        ClassSummary {
            fqn: ast.fully_qualified_name(),
            kind,
            field_count: ast.fields.len(),
            method_count: ast.methods.len(),
        }
    }
}
