// Public API surface for the Sunflower Java decompiler core.

pub mod ast;
pub mod decompiler;
pub mod error;
pub mod parser;
pub mod types;

use std::collections::HashMap;
use std::io::{Cursor, Read};

use ast::ClassNode;
use decompiler::Decompiler;
use error::SunflowerError;
use parser::ClassParser;

/// A single decompiled class entry stored in the registry.
pub struct DecompiledClass {
    /// Parsed AST representation of the class.
    pub ast: ClassNode,
    /// Cached Java source output, populated on first decompile.
    pub source: Option<String>,
}

/// Central decompiler instance. Holds a registry of all loaded class files
/// keyed by their fully-qualified class name (e.g. `com.example.Foo`).
pub struct Sunflower {
    /// Map from fully-qualified class name to its decompiled class entry.
    registry: HashMap<String, DecompiledClass>,
    /// Map from file path to raw resource content for non-class files.
    resources: HashMap<String, Vec<u8>>,
}

impl Sunflower {
    /// Creates a new empty Sunflower instance.
    pub fn new() -> Self {
        Self {
            registry: HashMap::new(),
            resources: HashMap::new(),
        }
    }

    /// Loads a single `.class` file from a raw byte slice and registers it.
    /// The class is parsed into an AST immediately, but source generation is deferred.
    pub fn load_class(&mut self, bytes: &[u8]) -> Result<String, SunflowerError> {
        let mut parser = ClassParser::new(bytes);
        let ast = parser.parse()?;
        let fqn = ast.fully_qualified_name();
        self.registry.insert(
            fqn.clone(),
            DecompiledClass { ast, source: None },
        );
        Ok(fqn)
    }

    /// Loads all entries from a JAR (ZIP) byte buffer.
    /// Returns the list of fully-qualified class names found.
    pub fn load_jar(&mut self, bytes: &[u8], include_resources: bool) -> Result<Vec<String>, SunflowerError> {
        let cursor = Cursor::new(bytes);
        let mut archive = zip::ZipArchive::new(cursor)
            .map_err(|e| SunflowerError::JarRead(e.to_string()))?;

        let mut loaded_classes = Vec::new();

        for i in 0..archive.len() {
            let mut entry = archive
                .by_index(i)
                .map_err(|e| SunflowerError::JarRead(e.to_string()))?;

            if entry.is_dir() {
                continue;
            }

            let name = entry.name().to_string();
            let mut buf = Vec::with_capacity(entry.size() as usize);
            entry
                .read_to_end(&mut buf)
                .map_err(|e| SunflowerError::JarRead(e.to_string()))?;

            if name.ends_with(".class") {
                match self.load_class(&buf) {
                    Ok(fqn) => loaded_classes.push(fqn),
                    Err(e) => {
                        // Skip unreadable entries but keep going.
                        eprintln!("warning: skipping class {}: {}", name, e);
                    }
                }
            } else if include_resources {
                self.resources.insert(name, buf);
            }
        }

        Ok(loaded_classes)
    }

    /// Returns the decompiled Java source for a class by its fully-qualified name.
    /// Performs on-demand decompilation and caches the result.
    pub fn decompile(&mut self, fqn: &str) -> Result<&str, SunflowerError> {
        let entry = self
            .registry
            .get_mut(fqn)
            .ok_or_else(|| SunflowerError::ClassNotFound(fqn.to_owned()))?;

        if entry.source.is_none() {
            let decompiler = Decompiler::new();
            let source = decompiler.emit(&entry.ast)?;
            entry.source = Some(source);
        }

        Ok(entry.source.as_deref().unwrap())
    }

    /// Decompiles every loaded class and returns a map of FQN -> source.
    pub fn decompile_all(&mut self) -> Result<HashMap<String, String>, SunflowerError> {
        let keys: Vec<String> = self.registry.keys().cloned().collect();
        let mut result = HashMap::new();
        for fqn in keys {
            let source = self.decompile(&fqn)?.to_owned();
            result.insert(fqn, source);
        }
        Ok(result)
    }

    /// Decompiles all classes and writes each as a `.java` file into a ZIP archive.
    /// Returns the raw bytes of the ZIP.
    pub fn decompile_all_to_zip(&mut self) -> Result<Vec<u8>, SunflowerError> {
        let sources = self.decompile_all()?;
        let buf = Vec::new();
        let cursor = Cursor::new(buf);
        let mut zip_writer = zip::ZipWriter::new(cursor);
        let options = zip::write::FileOptions::default()
            .compression_method(zip::CompressionMethod::Deflated);

        for (fqn, source) in &sources {
            let path = fqn_to_path(fqn);
            zip_writer
                .start_file(&path, options)
                .map_err(|e| SunflowerError::ZipWrite(e.to_string()))?;
            use std::io::Write;
            zip_writer
                .write_all(source.as_bytes())
                .map_err(|e| SunflowerError::ZipWrite(e.to_string()))?;
        }

        // Also include resources in the output ZIP
        for (path, content) in &self.resources {
            zip_writer
                .start_file(path, options)
                .map_err(|e| SunflowerError::ZipWrite(e.to_string()))?;
            use std::io::Write;
            zip_writer
                .write_all(content)
                .map_err(|e| SunflowerError::ZipWrite(e.to_string()))?;
        }

        let cursor = zip_writer
            .finish()
            .map_err(|e| SunflowerError::ZipWrite(e.to_string()))?;
        Ok(cursor.into_inner())
    }

    /// Returns the names of all classes currently in the registry.
    pub fn class_names(&self) -> Vec<&str> {
        self.registry.keys().map(String::as_str).collect()
    }

    /// Returns the paths of all resources currently in the registry.
    pub fn resource_names(&self) -> Vec<&str> {
        self.resources.keys().map(String::as_str).collect()
    }

    /// Returns raw resource content by its path.
    pub fn get_resource(&self, path: &str) -> Option<&[u8]> {
        self.resources.get(path).map(|v| v.as_slice())
    }

    /// Looks up a class by its fully-qualified name without decompiling.
    pub fn get_ast(&self, fqn: &str) -> Option<&ClassNode> {
        self.registry.get(fqn).map(|e| &e.ast)
    }

    /// Returns true if a class with the given FQN has been loaded.
    pub fn contains(&self, fqn: &str) -> bool {
        self.registry.contains_key(fqn)
    }
}

impl Default for Sunflower {
    fn default() -> Self {
        Self::new()
    }
}

// Converts a FQN like `com.example.Foo` into `com/example/Foo.java`.
fn fqn_to_path(fqn: &str) -> String {
    format!("{}.java", fqn.replace('.', "/"))
}

#[cfg(test)]
mod tests {
    use super::*;

    // Minimal valid class file for `public class Hello` in the default package.
    // Constant pool: [_, Utf8("Hello"), Utf8("java/lang/Object"), Class(1), Class(2),
    //                  Utf8("Code"), Utf8("SourceFile"), Utf8("Hello.java")]
    // Access: public (0x0001), this=3, super=4, no interfaces, no fields, no methods, 1 attr.
    fn minimal_class_bytes() -> Vec<u8> {
        let mut b = Vec::new();
        // Magic
        b.extend_from_slice(&[0xCA, 0xFE, 0xBA, 0xBE]);
        // Minor / Major (52 = Java 8)
        b.extend_from_slice(&[0x00, 0x00, 0x00, 0x34]);
        // Constant pool count = 9 (slots 1-8)
        b.extend_from_slice(&[0x00, 0x09]);
        // #1 Utf8 "Hello"
        b.extend_from_slice(&[0x01, 0x00, 0x05]); b.extend_from_slice(b"Hello");
        // #2 Utf8 "java/lang/Object"
        b.extend_from_slice(&[0x01, 0x00, 0x10]); b.extend_from_slice(b"java/lang/Object");
        // #3 Class -> #1
        b.extend_from_slice(&[0x07, 0x00, 0x01]);
        // #4 Class -> #2
        b.extend_from_slice(&[0x07, 0x00, 0x02]);
        // #5 Utf8 "Code"
        b.extend_from_slice(&[0x01, 0x00, 0x04]); b.extend_from_slice(b"Code");
        // #6 Utf8 "SourceFile"
        b.extend_from_slice(&[0x01, 0x00, 0x0A]); b.extend_from_slice(b"SourceFile");
        // #7 Utf8 "Hello.java"
        b.extend_from_slice(&[0x01, 0x00, 0x0A]); b.extend_from_slice(b"Hello.java");
        // #8 Utf8 "()" - placeholder
        b.extend_from_slice(&[0x01, 0x00, 0x02]); b.extend_from_slice(b"()");
        // Access flags: public
        b.extend_from_slice(&[0x00, 0x01]);
        // this_class = #3, super_class = #4
        b.extend_from_slice(&[0x00, 0x03, 0x00, 0x04]);
        // interfaces count = 0
        b.extend_from_slice(&[0x00, 0x00]);
        // fields count = 0
        b.extend_from_slice(&[0x00, 0x00]);
        // methods count = 0
        b.extend_from_slice(&[0x00, 0x00]);
        // attributes count = 1 (SourceFile)
        b.extend_from_slice(&[0x00, 0x01]);
        // attr name = #6 "SourceFile", len = 2
        b.extend_from_slice(&[0x00, 0x06, 0x00, 0x00, 0x00, 0x02]);
        // sourcefile index = #7
        b.extend_from_slice(&[0x00, 0x07]);
        b
    }

    #[test]
    fn load_and_decompile_minimal_class() {
        let mut sf = Sunflower::new();
        let bytes = minimal_class_bytes();
        let fqn = sf.load_class(&bytes).expect("load_class failed");
        assert_eq!(fqn, "Hello");
        let source = sf.decompile("Hello").expect("decompile failed");
        assert!(source.contains("class Hello"), "source missing class declaration");
    }

    #[test]
    fn class_not_found_error() {
        let mut sf = Sunflower::new();
        let result = sf.decompile("com.example.Missing");
        assert!(result.is_err());
    }

    #[test]
    fn invalid_magic_error() {
        let mut sf = Sunflower::new();
        let result = sf.load_class(&[0x00, 0x00, 0x00, 0x00]);
        assert!(result.is_err());
    }
}
