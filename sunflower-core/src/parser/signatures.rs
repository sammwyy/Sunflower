/// Parser for JVM Generic Signatures (Chapter 4.7.9.1 of the JVM spec).
/// Used to provide type information for generics, wildcards, and more.

#[derive(Debug, Clone, PartialEq)]
pub enum TypeSignature {
    Base(char), // B, C, D, F, I, J, S, Z, V
    Class {
        name: String,
        type_arguments: Vec<TypeArgument>,
    },
    Array(Box<TypeSignature>),
    TypeVariable(String),
}

#[derive(Debug, Clone, PartialEq)]
pub enum TypeArgument {
    Any,
    Extends(TypeSignature),
    Super(TypeSignature),
    Exact(TypeSignature),
}

pub struct SignatureParser<'a> {
    input: &'a [u8],
    pos: usize,
}

impl<'a> SignatureParser<'a> {
    pub fn new(input: &'a str) -> Self {
        Self {
            input: input.as_bytes(),
            pos: 0,
        }
    }

    pub fn parse_type_signature(&mut self) -> Option<TypeSignature> {
        let tag = self.peek()?;
        match tag {
            b'B' | b'C' | b'D' | b'F' | b'I' | b'J' | b'S' | b'Z' | b'V' => {
                self.consume();
                Some(TypeSignature::Base(tag as char))
            }
            b'[' => {
                self.consume();
                let inner = self.parse_type_signature()?;
                Some(TypeSignature::Array(Box::new(inner)))
            }
            b'L' => {
                self.consume();
                let name = self.read_until_any(&[b'<', b';'])?;
                let mut type_arguments = Vec::new();
                if self.peek() == Some(b'<') {
                    type_arguments = self.parse_type_arguments()?;
                }
                if self.peek() == Some(b';') {
                    self.consume();
                }
                Some(TypeSignature::Class {
                    name: name.replace('/', "."),
                    type_arguments,
                })
            }
            b'T' => {
                self.consume();
                let name = self.read_until(b';')?;
                self.consume();
                Some(TypeSignature::TypeVariable(name))
            }
            _ => None,
        }
    }

    pub fn parse_method_signature(&mut self) -> Option<(Vec<TypeSignature>, TypeSignature)> {
        if self.peek() == Some(b'<') {
            // Skip formal type parameters for now
            self.read_until(b'>')?;
            self.consume();
        }

        if self.peek() != Some(b'(') {
            return None;
        }
        self.consume();

        let mut params = Vec::new();
        while self.peek() != Some(b')') {
            params.push(self.parse_type_signature()?);
        }
        self.consume();

        let ret = self.parse_type_signature()?;
        Some((params, ret))
    }

    fn parse_type_arguments(&mut self) -> Option<Vec<TypeArgument>> {
        self.consume(); // '<'
        let mut args = Vec::new();
        while self.peek() != Some(b'>') {
            args.push(self.parse_type_argument()?);
        }
        self.consume(); // '>'
        Some(args)
    }

    fn parse_type_argument(&mut self) -> Option<TypeArgument> {
        let tag = self.peek()?;
        match tag {
            b'*' => {
                self.consume();
                Some(TypeArgument::Any)
            }
            b'+' => {
                self.consume();
                Some(TypeArgument::Extends(self.parse_type_signature()?))
            }
            b'-' => {
                self.consume();
                Some(TypeArgument::Super(self.parse_type_signature()?))
            }
            _ => Some(TypeArgument::Exact(self.parse_type_signature()?)),
        }
    }

    fn peek(&self) -> Option<u8> {
        self.input.get(self.pos).copied()
    }

    fn consume(&mut self) {
        self.pos += 1;
    }

    fn read_until(&mut self, end: u8) -> Option<String> {
        let mut result = Vec::new();
        while let Some(b) = self.peek() {
            if b == end {
                break;
            }
            result.push(b);
            self.consume();
        }
        String::from_utf8(result).ok()
    }

    fn read_until_any(&mut self, ends: &[u8]) -> Option<String> {
        let mut result = Vec::new();
        while let Some(b) = self.peek() {
            if ends.contains(&b) {
                break;
            }
            result.push(b);
            self.consume();
        }
        String::from_utf8(result).ok()
    }

    pub fn format<F>(sig: &TypeSignature, resolver: &F) -> String
    where
        F: Fn(&str) -> String,
    {
        match sig {
            TypeSignature::Base(c) => match c {
                'B' => "byte".to_owned(),
                'C' => "char".to_owned(),
                'D' => "double".to_owned(),
                'F' => "float".to_owned(),
                'I' => "int".to_owned(),
                'J' => "long".to_owned(),
                'S' => "short".to_owned(),
                'Z' => "boolean".to_owned(),
                'V' => "void".to_owned(),
                _ => c.to_string(),
            },
            TypeSignature::Class {
                name,
                type_arguments,
            } => {
                let simple = resolver(name);
                if type_arguments.is_empty() {
                    simple
                } else {
                    let args: Vec<String> = type_arguments
                        .iter()
                        .map(|arg| Self::format_arg(arg, resolver))
                        .collect();
                    format!("{}<{}>", simple, args.join(", "))
                }
            }
            TypeSignature::Array(inner) => format!("{}[]", Self::format(inner, resolver)),
            TypeSignature::TypeVariable(name) => name.clone(),
        }
    }

    fn format_arg<F>(arg: &TypeArgument, resolver: &F) -> String
    where
        F: Fn(&str) -> String,
    {
        match arg {
            TypeArgument::Any => "?".to_owned(),
            TypeArgument::Extends(sig) => format!("? extends {}", Self::format(sig, resolver)),
            TypeArgument::Super(sig) => format!("? super {}", Self::format(sig, resolver)),
            TypeArgument::Exact(sig) => Self::format(sig, resolver),
        }
    }
}
