// Orchestrates loading, decompiling and writing output based on CliOptions.

use std::fs;
use std::path::Path;

use anyhow::{Context, Result};
use sunflower_core::Sunflower;

use crate::options::{CliOptions, InputSource, OutputMode};

pub fn run(opts: CliOptions) -> Result<()> {
    let mut sf = Sunflower::new();

    match &opts.input {
        InputSource::ClassFile(path) => {
            let bytes =
                fs::read(path).with_context(|| format!("cannot read class file: {}", path))?;
            let fqn = sf
                .load_class(&bytes)
                .with_context(|| format!("failed to parse class file: {}", path))?;

            println!("loaded: {}", fqn);

            if opts.list_only {
                return Ok(());
            }

            let source = sf.decompile(&fqn)?;

            match &opts.output {
                OutputMode::SingleFile(out_path) => {
                    fs::write(out_path, source)
                        .with_context(|| format!("cannot write output: {}", out_path))?;
                    println!("written: {}", out_path);
                }
                OutputMode::Stdout | _ => {
                    println!("{}", source);
                }
            }
        }

        InputSource::JarFile(path) => {
            let bytes = fs::read(path).with_context(|| format!("cannot read JAR: {}", path))?;
            let classes = sf
                .load_jar(&bytes, opts.include_resources)
                .with_context(|| format!("failed to read JAR: {}", path))?;

            println!("loaded {} class(es) from {}", classes.len(), path);

            if opts.list_only {
                for name in sf.class_names() {
                    println!("  {}", name);
                }
                return Ok(());
            }

            // Single class decompile via --class
            if let Some(fqn) = &opts.target_class {
                let source = sf.decompile(fqn)?;
                match &opts.output {
                    OutputMode::SingleFile(p) => {
                        fs::write(p, source)?;
                        println!("written: {}", p);
                    }
                    _ => println!("{}", source),
                }
                return Ok(());
            }

            // Decompile everything
            match &opts.output {
                OutputMode::Zip(zip_path) => {
                    let zip_bytes = sf.decompile_all_to_zip()?;
                    fs::write(zip_path, &zip_bytes)
                        .with_context(|| format!("cannot write ZIP: {}", zip_path))?;
                    println!("written ZIP: {}", zip_path);
                }
                OutputMode::Directory(dir) => {
                    let sources = sf.decompile_all()?;
                    for (fqn, source) in &sources {
                        let rel_path = fqn.replace('.', std::path::MAIN_SEPARATOR_STR);
                        let out_path = Path::new(dir).join(format!("{}.java", rel_path));
                        if let Some(parent) = out_path.parent() {
                            fs::create_dir_all(parent)?;
                        }
                        fs::write(&out_path, source)?;
                        println!("written: {}", out_path.display());
                    }
                }
                OutputMode::Stdout => {
                    let sources = sf.decompile_all()?;
                    for (fqn, source) in &sources {
                        println!("// === {} ===", fqn);
                        println!("{}", source);
                    }
                }
                OutputMode::SingleFile(p) => {
                    // Treat as directory if multiple classes
                    let sources = sf.decompile_all()?;
                    for (fqn, source) in &sources {
                        let rel_path = fqn.replace('.', std::path::MAIN_SEPARATOR_STR);
                        let out_path = Path::new(p).join(format!("{}.java", rel_path));
                        if let Some(parent) = out_path.parent() {
                            fs::create_dir_all(parent)?;
                        }
                        fs::write(&out_path, source)?;
                        println!("written: {}", out_path.display());
                    }
                }
            }
        }
    }

    Ok(())
}
