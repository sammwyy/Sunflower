// Parses command-line arguments into a structured CliOptions value.
//
// Supported invocations:
//   sunflower <file.class> [-o output.java]
//   sunflower --jar <file.jar> [-o output_dir]
//   sunflower --jar <file.jar> -o output.zip --zip
//   sunflower --list --jar <file.jar>
//   sunflower --help

use anyhow::{bail, Result};

#[derive(Debug)]
pub enum InputSource {
    ClassFile(String),
    JarFile(String),
}

#[derive(Debug)]
pub enum OutputMode {
    /// Write a single .java file (used when input is a single .class)
    SingleFile(String),
    /// Write each .java into a directory
    Directory(String),
    /// Pack all .java files into a single .zip
    Zip(String),
    /// Print to stdout
    Stdout,
}

#[derive(Debug)]
pub struct CliOptions {
    pub input: InputSource,
    pub output: OutputMode,
    /// Only list detected class names; do not decompile
    pub list_only: bool,
    /// Decompile a specific class by FQN (only for JAR mode)
    pub target_class: Option<String>,
    /// Include non-class files from the JAR
    pub include_resources: bool,
}

impl CliOptions {
    pub fn parse_args(args: Vec<String>) -> Result<Self> {
        if args.len() < 2 || args.iter().any(|a| a == "--help" || a == "-h") {
            print_help();
            std::process::exit(0);
        }

        let mut iter = args.into_iter().skip(1).peekable();

        let mut input: Option<InputSource> = None;
        let mut output_path: Option<String> = None;
        let mut zip_mode = false;
        let mut list_only = false;
        let mut target_class: Option<String> = None;
        let mut emit_stdout = false;
        let mut include_resources = false;

        while let Some(arg) = iter.next() {
            match arg.as_str() {
                "--jar" => {
                    let path = iter
                        .next()
                        .ok_or_else(|| anyhow::anyhow!("--jar requires a path"))?;
                    input = Some(InputSource::JarFile(path));
                }
                "-o" | "--output" => {
                    output_path = Some(
                        iter.next()
                            .ok_or_else(|| anyhow::anyhow!("-o requires a path"))?,
                    );
                }
                "--zip" => {
                    zip_mode = true;
                }
                "--list" => {
                    list_only = true;
                }
                "--resources" => {
                    include_resources = true;
                }
                "--class" => {
                    target_class = Some(
                        iter.next()
                            .ok_or_else(|| anyhow::anyhow!("--class requires a FQN"))?,
                    );
                }
                "--emit" => {
                    emit_stdout = true;
                }
                other if other.starts_with('-') => {
                    bail!("unknown option: {}", other);
                }
                path => {
                    if input.is_none() {
                        if path.ends_with(".jar") {
                            input = Some(InputSource::JarFile(path.to_owned()));
                        } else {
                            input = Some(InputSource::ClassFile(path.to_owned()));
                        }
                    } else {
                        bail!("unexpected argument: {}", path);
                    }
                }
            }
        }

        let input = input.ok_or_else(|| anyhow::anyhow!("no input file specified"))?;

        let output = if emit_stdout {
            OutputMode::Stdout
        } else {
            match &input {
                InputSource::ClassFile(path) => match output_path {
                    Some(p) => OutputMode::SingleFile(p),
                    None => OutputMode::SingleFile(replace_ext(path, "java")),
                },
                InputSource::JarFile(_) => match output_path {
                    Some(p) if zip_mode => OutputMode::Zip(p),
                    Some(p) => OutputMode::Directory(p),
                    None => OutputMode::Stdout,
                },
            }
        };

        Ok(CliOptions {
            input,
            output,
            list_only,
            target_class,
            include_resources,
        })
    }
}

fn replace_ext(path: &str, new_ext: &str) -> String {
    if let Some(dot) = path.rfind('.') {
        format!("{}.{}", &path[..dot], new_ext)
    } else {
        format!("{}.{}", path, new_ext)
    }
}

fn print_help() {
    println!("sunflower - Java bytecode decompiler\n");
    println!("USAGE:");
    println!("  sunflower <file.class> [-o output.java]");
    println!("  sunflower --jar <file.jar> [-o output_dir]");
    println!("  sunflower --jar <file.jar> -o output.zip --zip");
    println!("  sunflower --jar <file.jar> --list");
    println!("  sunflower --jar <file.jar> --class com.example.Foo");
    println!();
    println!("OPTIONS:");
    println!("  -o, --output <path>   Output file or directory (default: input name)");
    println!("  --jar <file.jar>      Read from a JAR archive");
    println!("  --zip                 Write all output into a ZIP archive");
    println!("  --list                List class names without decompiling");
    println!("  --resources           Include non-class files (only for JAR mode)");
    println!("  --class <fqn>         Decompile only the given fully-qualified class name");
    println!("  --emit                Emit output to stdout instead of writing to file");
    println!("  -h, --help            Print this message");
}
