// Walks a ClassNode and emits formatted Java source text.

use crate::ast::*;
use crate::error::SunflowerError;
use crate::types::AccessFlags;
use super::method_body::MethodBodyEmitter;

pub struct Decompiler;

impl Decompiler {
    pub fn new() -> Self {
        Self
    }

    /// Converts a ClassNode into Java source text.
    pub fn emit(&self, class: &ClassNode) -> Result<String, SunflowerError> {
        let mut out = String::new();

        // Package declaration
        if !class.package.is_empty() {
            out.push_str(&format!("package {};\n\n", class.package));
        }

        // Collect import candidates from field and method descriptors
        let imports = self.collect_imports(class);
        if !imports.is_empty() {
            for imp in &imports {
                out.push_str(&format!("import {};\n", imp));
            }
            out.push('\n');
        }

        // Class / interface / enum / annotation declaration
        let flags = AccessFlags(class.access);
        let visibility = flags.visibility();

        if !visibility.is_empty() {
            out.push_str(visibility);
            out.push(' ');
        }
        if flags.is_abstract() && class.class_kind == ClassKind::Class {
            out.push_str("abstract ");
        }
        if flags.is_final() && class.class_kind == ClassKind::Class {
            out.push_str("final ");
        }

        match class.class_kind {
            ClassKind::Interface  => out.push_str("interface "),
            ClassKind::Enum       => out.push_str("enum "),
            ClassKind::Annotation => out.push_str("@interface "),
            ClassKind::Class      => out.push_str("class "),
        }

        out.push_str(&class.simple_name);

        // Superclass (skip java.lang.Object - it is implicit)
        if let Some(sup) = &class.superclass {
            let skip = sup == "java.lang.Object" || class.class_kind == ClassKind::Enum;
            if !skip {
                out.push_str(&format!(" extends {}", simple_name(sup)));
            }
        }

        // Interfaces
        if !class.interfaces.is_empty() {
            let keyword = if class.class_kind == ClassKind::Interface {
                " extends "
            } else {
                " implements "
            };
            let names: Vec<String> = class.interfaces.iter().map(|i| simple_name(i)).collect();
            out.push_str(keyword);
            out.push_str(&names.join(", "));
        }

        out.push_str(" {\n");

        // Fields
        for field in &class.fields {
            out.push_str(&self.emit_field(field));
        }
        if !class.fields.is_empty() {
            out.push('\n');
        }

        // Methods
        for method in &class.methods {
            out.push_str(&self.emit_method(method, &class.simple_name));
            out.push('\n');
        }

        out.push_str("}\n");
        Ok(out)
    }

    fn emit_field(&self, field: &FieldNode) -> String {
        let flags = AccessFlags(field.access);
        let mut line = String::from("    ");

        let vis = flags.visibility();
        if !vis.is_empty() {
            line.push_str(vis);
            line.push(' ');
        }
        if flags.is_static()    { line.push_str("static ");    }
        if flags.is_final()     { line.push_str("final ");     }
        if flags.is_volatile()  { line.push_str("volatile ");  }
        if flags.is_transient() { line.push_str("transient "); }

        line.push_str(&field.java_type);
        line.push(' ');
        line.push_str(&field.name);

        if let Some(cv) = &field.constant_value {
            line.push_str(" = ");
            line.push_str(&format_constant_value(cv));
        }

        line.push_str(";\n");
        line
    }

    fn emit_method(&self, method: &MethodNode, class_name: &str) -> String {
        let flags = AccessFlags(method.access);
        let mut out = String::from("    ");

        let vis = flags.visibility();
        if !vis.is_empty() {
            out.push_str(vis);
            out.push(' ');
        }
        if flags.is_static()       { out.push_str("static ");       }
        if flags.is_final()        { out.push_str("final ");        }
        if flags.is_abstract()     { out.push_str("abstract ");     }
        if flags.is_synchronized() { out.push_str("synchronized "); }
        if flags.is_native()       { out.push_str("native ");       }

        let is_constructor = method.name == "<init>";
        let is_static_init = method.name == "<clinit>";

        if is_static_init {
            out.push_str("static {\n");
            if let Some(body) = &method.body {
                let local_names = std::collections::HashMap::new();
                let emitter = MethodBodyEmitter::new(body, local_names, false);
                out.push_str(&emitter.emit());
            }
            out.push_str("    }\n");
            return out;
        }

        if is_constructor {
            out.push_str(class_name);
        } else {
            out.push_str(&method.return_type);
            out.push(' ');
            out.push_str(&method.name);
        }

        // Parameters
        out.push('(');
        let param_strs: Vec<String> = method
            .params
            .iter()
            .map(|p| format!("{} {}", p.java_type, p.name))
            .collect();
        out.push_str(&param_strs.join(", "));
        out.push(')');

        // Throws clause
        if !method.exceptions.is_empty() {
            let names: Vec<String> = method.exceptions.iter().map(|e| simple_name(e)).collect();
            out.push_str(&format!(" throws {}", names.join(", ")));
        }

        if flags.is_abstract() || flags.is_native() {
            out.push_str(";\n");
            return out;
        }

        out.push_str(" {\n");
        if let Some(body) = &method.body {
            let mut local_names = std::collections::HashMap::new();

            if !flags.is_static() {
                local_names.insert(0u16, "this".to_string());
            }

            // Assign `argN` names for parameter slots first (lowest priority)
            let mut next_slot: u16 = if flags.is_static() { 0 } else { 1 };
            for param in &method.params {
                local_names.insert(next_slot, param.name.clone());
                next_slot += if param.java_type == "long" || param.java_type == "double" {
                    2
                } else {
                    1
                };
            }

            // Override with real names from LocalVariableTable when present.
            // LVT entries take priority over the generic `argN` names so that
            // source-level symbols (channelID, listener …) are always preferred.
            for lv in &body.local_variables {
                // Never overwrite `this` (slot 0 for instance methods).
                if lv.slot == 0 && !flags.is_static() {
                    continue;
                }
                local_names.insert(lv.slot, lv.name.clone());
            }

            let emitter = MethodBodyEmitter::new(body, local_names, is_constructor);
            out.push_str(&emitter.emit());
        } else {
            out.push_str("        // no body\n");
        }
        out.push_str("    }\n");
        out
    }

    /// Collects candidate import names from field/method type descriptors.
    fn collect_imports(&self, class: &ClassNode) -> Vec<String> {
        let mut candidates = std::collections::BTreeSet::new();

        let add = |set: &mut std::collections::BTreeSet<String>, descriptor: &str| {
            extract_class_refs(descriptor, set);
        };

        for field in &class.fields {
            add(&mut candidates, &field.descriptor);
        }
        for method in &class.methods {
            add(&mut candidates, &method.descriptor);
        }

        // Filter out java.lang.* (no import needed) and same package
        candidates
            .into_iter()
            .filter(|fqn| {
                !fqn.starts_with("java.lang.")
                    && fqn.contains('.')
                    && !fqn.starts_with(&class.package)
            })
            .collect()
    }
}

impl Default for Decompiler {
    fn default() -> Self {
        Self::new()
    }
}

fn simple_name(fqn: &str) -> String {
    fqn.split('.').last().unwrap_or(fqn).to_owned()
}

fn format_constant_value(cv: &ConstantValue) -> String {
    match cv {
        ConstantValue::Int(v)    => v.to_string(),
        ConstantValue::Long(v)   => format!("{}L", v),
        ConstantValue::Float(v)  => format!("{}f", v),
        ConstantValue::Double(v) => format!("{}d", v),
        ConstantValue::String(s) => format!("\"{}\"", s.replace('"', "\\\"")),
    }
}

fn extract_class_refs(descriptor: &str, set: &mut std::collections::BTreeSet<String>) {
    let bytes = descriptor.as_bytes();
    let mut i = 0;
    while i < bytes.len() {
        if bytes[i] == b'L' {
            if let Some(end) = descriptor[i..].find(';') {
                let class_name = &descriptor[i + 1..i + end];
                let fqn = class_name.replace('/', ".");
                set.insert(fqn);
                i += end + 1;
                continue;
            }
        }
        i += 1;
    }
}
