# Sunflower

A Java bytecode decompiler written in Rust, structured as a Cargo workspace with three crates:

| Crate | Purpose |
|---|---|
| `sunflower-core` | Parser, AST, and decompiler library — no I/O, pure logic |
| `sunflower-cli`  | `sunflower` binary for terminal use |
| `sunflower-wasm` | `wasm-bindgen` bindings for browser / Node.js use |

---

## How it works

```
.class bytes
    -> ClassParser   (constant pool, fields, methods, Code attribute)
    -> ClassNode AST (package, fields, MethodNode with Instruction list)
    -> Decompiler    (stack simulation -> readable Java statements)
    -> String source
```

The core never touches the filesystem. It operates entirely on `&[u8]` / `Vec<u8>`, making it trivial to embed in CLI tools, web servers, or WASM modules.

---

## CLI usage

### Decompile a single `.class` file

```sh
sunflower MyClass.class
# writes MyClass.java

sunflower MyClass.class -o /tmp/out.java
```

### Decompile from a JAR

```sh
# List classes without decompiling
sunflower --jar app.jar --list

# Decompile one class to stdout
sunflower --jar app.jar --class com.example.Foo

# Decompile one class to file
sunflower --jar app.jar --class com.example.Foo -o Foo.java

# Decompile all classes into a directory
sunflower --jar app.jar -o ./output

# Decompile all classes into a ZIP archive
sunflower --jar app.jar -o all-sources.zip --zip
```

---

## Library usage (`sunflower-core`)

```rust
use sunflower_core::Sunflower;

let mut sf = Sunflower::new();

// Load a single class
let fqn = sf.load_class(&class_bytes)?;

// Load an entire JAR (on-demand; nothing is decompiled yet)
let names = sf.load_jar(&jar_bytes)?;

// Decompile on demand — result is cached
let source: &str = sf.decompile("com.example.Foo")?;

// Decompile everything at once
let all: HashMap<String, String> = sf.decompile_all()?;

// Export everything as a ZIP
let zip: Vec<u8> = sf.decompile_all_to_zip()?;

// Inspect the AST without decompiling
let ast = sf.get_ast("com.example.Foo");
```

---

## WASM usage

Build the WASM package:

```sh
wasm-pack build sunflower-wasm --target web
```

Use it in JavaScript:

```js
import init, { SunflowerWasm } from './sunflower_wasm.js';
await init();

const sf = new SunflowerWasm();

// Load a .class file from a fetch/FileReader Uint8Array
const fqn = sf.loadClass(uint8Array);

// Load a JAR
const names = sf.loadJar(jarBytes);   // returns JS Array of strings

// Decompile on demand
const source = sf.decompile("com.example.Foo");

// Decompile everything -> { "com.example.Foo": "public class Foo { ... }" }
const all = sf.decompileAll();

// Get a ZIP Uint8Array
const zipBytes = sf.decompileAllToZip();

// Metadata without decompiling
const summary = sf.classSummary("com.example.Foo");
// summary.fqn, summary.kind, summary.fieldCount, summary.methodCount
```

---

## Building

```sh
# Core + CLI only (stable Rust)
cargo build --release --package sunflower-core --package sunflower-cli

# All crates (requires rustc >= 1.77 for wasm-bindgen)
cargo build --release

# WASM package
wasm-pack build sunflower-wasm --target web --release
```

---

## Supported JVM features

- Class files from Java 1.1 (major 45) through Java 21+
- All 200+ JVM opcodes including `tableswitch`, `lookupswitch`, `wide`, `invokedynamic`
- Constant pool tags 1-20
- Fields with `ConstantValue` attributes
- Methods with full `Code` attribute decoding
- Exception tables
- `SourceFile` class attribute
- JAR/ZIP reading via the `zip` crate
- ZIP output of decompiled sources

## Known limitations

- Local variable names are synthesized (`local1`, `local2`, …) — `LocalVariableTable` parsing is not yet implemented
- Control flow is emitted at the bytecode level (branches shown as `if (...) { /* goto N */ }`) rather than reconstructed into structured `if/else/while` blocks
- Inner class relationships and generic signatures are not yet reconstructed
- Annotations on declarations are not yet emitted
