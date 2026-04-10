// WebAssembly bindings exposing the Sunflower decompiler to JavaScript.
//
// Build with:  wasm-pack build sunflower-wasm --target web
//
// The exported types are designed to be ergonomic from JS/TS:
//
//   const sf = new SunflowerWasm();
//   sf.loadClass(uint8Array);
//   const source = sf.decompile("com.example.Foo");

mod types;

use wasm_bindgen::prelude::*;
use sunflower_core::Sunflower;

/// JavaScript-facing wrapper around the core Sunflower decompiler.
#[wasm_bindgen]
pub struct SunflowerWasm {
    inner: Sunflower,
}

#[wasm_bindgen]
impl SunflowerWasm {
    /// Creates a new empty decompiler instance.
    #[wasm_bindgen(constructor)]
    pub fn new() -> SunflowerWasm {
        // Forward Rust panics to the browser console.
        #[cfg(feature = "console_error_panic_hook")]
        console_error_panic_hook::set_once();

        SunflowerWasm {
            inner: Sunflower::new(),
        }
    }

    /// Loads a single `.class` file from a JavaScript `Uint8Array`.
    /// Returns the fully-qualified class name on success.
    #[wasm_bindgen(js_name = loadClass)]
    pub fn load_class(&mut self, bytes: &[u8]) -> Result<String, JsError> {
        self.inner
            .load_class(bytes)
            .map_err(|e| JsError::new(&e.to_string()))
    }

    /// Loads all entries from a JAR byte buffer (`Uint8Array`).
    /// Returns a JS Array of fully-qualified class name strings.
    #[wasm_bindgen(js_name = loadJar)]
    pub fn load_jar(&mut self, bytes: &[u8]) -> Result<Vec<String>, JsError> {
        self.inner
            .load_jar(bytes, true)
            .map_err(|e| JsError::new(&e.to_string()))
    }

    /// Decompiles a class by its fully-qualified name and returns Java source.
    /// Results are cached; calling this multiple times is cheap.
    #[wasm_bindgen(js_name = decompile)]
    pub fn decompile(&mut self, fqn: &str) -> Result<String, JsError> {
        self.inner
            .decompile(fqn)
            .map(|s| s.to_owned())
            .map_err(|e| JsError::new(&e.to_string()))
    }

    /// Decompiles every loaded class and returns a JS object mapping FQN -> source.
    #[wasm_bindgen(js_name = decompileAll)]
    pub fn decompile_all(&mut self) -> Result<js_sys::Object, JsError> {
        let map = self
            .inner
            .decompile_all()
            .map_err(|e| JsError::new(&e.to_string()))?;

        let obj = js_sys::Object::new();
        for (fqn, source) in map {
            js_sys::Reflect::set(
                &obj,
                &JsValue::from_str(&fqn),
                &JsValue::from_str(&source),
            )
            .map_err(|e| JsError::new(&format!("{:?}", e)))?;
        }
        Ok(obj)
    }

    /// Decompiles all loaded classes and returns a ZIP archive as a `Uint8Array`.
    #[wasm_bindgen(js_name = decompileAllToZip)]
    pub fn decompile_all_to_zip(&mut self) -> Result<js_sys::Uint8Array, JsError> {
        let bytes = self
            .inner
            .decompile_all_to_zip()
            .map_err(|e| JsError::new(&e.to_string()))?;

        Ok(js_sys::Uint8Array::from(bytes.as_slice()))
    }

    /// Returns a JS Array of all fully-qualified class names currently loaded.
    #[wasm_bindgen(js_name = classNames)]
    pub fn class_names(&self) -> Vec<String> {
        self.inner.class_names().into_iter().map(|s| s.to_owned()).collect()
    }

    /// Returns a JS Array of all resource files currently loaded.
    #[wasm_bindgen(js_name = resourceNames)]
    pub fn resource_names(&self) -> Vec<String> {
        self.inner.resource_names().into_iter().map(|s| s.to_owned()).collect()
    }

    /// Returns the raw content of a resource file.
    #[wasm_bindgen(js_name = getResource)]
    pub fn get_resource(&self, path: &str) -> Option<js_sys::Uint8Array> {
        self.inner
            .get_resource(path)
            .map(|bytes| js_sys::Uint8Array::from(bytes))
    }

    /// Returns true if the given FQN is present in the registry.
    #[wasm_bindgen]
    pub fn contains(&self, fqn: &str) -> bool {
        self.inner.contains(fqn)
    }

    /// Returns a ClassSummary for the given FQN, or null if not found.
    #[wasm_bindgen(js_name = classSummary)]
    pub fn class_summary(&self, fqn: &str) -> Option<crate::types::ClassSummary> {
        self.inner
            .get_ast(fqn)
            .map(crate::types::ClassSummary::from_ast)
    }
}
