// Reconstructs readable Java statements from a method's instruction list.
//
// Strategy: a simple stack-simulation pass that tracks expression values as
// strings and emits statements when values are consumed by store/invoke/return
// instructions. This produces readable pseudo-Java that correctly represents
// the control flow structure at the bytecode level.

use crate::ast::nodes::{Instruction, LdcValue, MethodBody, Opcode};

pub struct MethodBodyEmitter<'a> {
    body: &'a MethodBody,
}

impl<'a> MethodBodyEmitter<'a> {
    pub fn new(body: &'a MethodBody) -> Self {
        Self { body }
    }

    pub fn emit(&self) -> String {
        let mut stack: Vec<String> = Vec::new();
        let mut lines: Vec<String> = Vec::new();
        let indent = "        ";

        for instr in &self.body.instructions {
            self.emit_instruction(instr, &mut stack, &mut lines, indent);
        }

        // Flush any remaining values on the stack as expression statements
        for remaining in stack.drain(..) {
            lines.push(format!("{}{};", indent, remaining));
        }

        lines.join("\n") + "\n"
    }

    fn emit_instruction(
        &self,
        instr: &Instruction,
        stack: &mut Vec<String>,
        lines: &mut Vec<String>,
        indent: &str,
    ) {
        match &instr.opcode {
            Opcode::Nop => {}

            // Push constants
            Opcode::AConstNull          => stack.push("null".into()),
            Opcode::IConst(v)           => stack.push(v.to_string()),
            Opcode::LConst(v)           => stack.push(format!("{}L", v)),
            Opcode::FConst(v)           => stack.push(format!("{}f", v)),
            Opcode::DConst(v)           => stack.push(format!("{}d", v)),
            Opcode::BIPush(v)           => stack.push(v.to_string()),
            Opcode::SIPush(v)           => stack.push(v.to_string()),
            Opcode::Ldc(val)            => stack.push(format_ldc(val)),

            // Loads
            Opcode::ILoad(i) | Opcode::LLoad(i) | Opcode::FLoad(i) |
            Opcode::DLoad(i) | Opcode::ALoad(i) => {
                stack.push(local_name(*i));
            }

            // Array loads
            Opcode::IALoad | Opcode::LALoad | Opcode::FALoad | Opcode::DALoad |
            Opcode::AALoad | Opcode::BALoad | Opcode::CALoad | Opcode::SALoad => {
                let index = stack.pop().unwrap_or_else(|| "?".into());
                let array = stack.pop().unwrap_or_else(|| "?".into());
                stack.push(format!("{}[{}]", array, index));
            }

            // Stores
            Opcode::IStore(i) | Opcode::LStore(i) | Opcode::FStore(i) |
            Opcode::DStore(i) | Opcode::AStore(i) => {
                let value = stack.pop().unwrap_or_else(|| "?".into());
                lines.push(format!("{}{} = {};", indent, local_name(*i), value));
            }

            // Array stores
            Opcode::IAStore | Opcode::LAStore | Opcode::FAStore | Opcode::DAStore |
            Opcode::AAStore | Opcode::BAStore | Opcode::CAStore | Opcode::SAStore => {
                let value = stack.pop().unwrap_or_else(|| "?".into());
                let index = stack.pop().unwrap_or_else(|| "?".into());
                let array = stack.pop().unwrap_or_else(|| "?".into());
                lines.push(format!("{}{}[{}] = {};", indent, array, index, value));
            }

            // Stack manipulation
            Opcode::Pop  => { stack.pop(); }
            Opcode::Pop2 => { stack.pop(); stack.pop(); }
            Opcode::Dup  => {
                if let Some(top) = stack.last().cloned() {
                    stack.push(top);
                }
            }
            Opcode::DupX1 => {
                let top  = stack.pop().unwrap_or_else(|| "?".into());
                let next = stack.pop().unwrap_or_else(|| "?".into());
                stack.push(top.clone());
                stack.push(next);
                stack.push(top);
            }
            Opcode::Dup2 => {
                let top = stack.last().cloned().unwrap_or_else(|| "?".into());
                stack.push(top);
            }
            Opcode::Swap => {
                let a = stack.pop().unwrap_or_else(|| "?".into());
                let b = stack.pop().unwrap_or_else(|| "?".into());
                stack.push(a);
                stack.push(b);
            }

            // Arithmetic
            Opcode::IAdd | Opcode::LAdd | Opcode::FAdd | Opcode::DAdd => binary(stack, "+"),
            Opcode::ISub | Opcode::LSub | Opcode::FSub | Opcode::DSub => binary(stack, "-"),
            Opcode::IMul | Opcode::LMul | Opcode::FMul | Opcode::DMul => binary(stack, "*"),
            Opcode::IDiv | Opcode::LDiv | Opcode::FDiv | Opcode::DDiv => binary(stack, "/"),
            Opcode::IRem | Opcode::LRem | Opcode::FRem | Opcode::DRem => binary(stack, "%"),
            Opcode::INeg | Opcode::LNeg | Opcode::FNeg | Opcode::DNeg => {
                let v = stack.pop().unwrap_or_else(|| "?".into());
                stack.push(format!("(-{})", v));
            }
            Opcode::IShl  | Opcode::LShl  => binary(stack, "<<"),
            Opcode::IShr  | Opcode::LShr  => binary(stack, ">>"),
            Opcode::IUShr | Opcode::LUShr => binary(stack, ">>>"),
            Opcode::IAnd  | Opcode::LAnd  => binary(stack, "&"),
            Opcode::IOr   | Opcode::LOr   => binary(stack, "|"),
            Opcode::IXor  | Opcode::LXor  => binary(stack, "^"),
            Opcode::IInc { index, amount } => {
                lines.push(format!("{}{} += {};", indent, local_name(*index), amount));
            }

            // Conversions
            Opcode::I2L => cast(stack, "long"),
            Opcode::I2F => cast(stack, "float"),
            Opcode::I2D => cast(stack, "double"),
            Opcode::L2I => cast(stack, "int"),
            Opcode::L2F => cast(stack, "float"),
            Opcode::L2D => cast(stack, "double"),
            Opcode::F2I => cast(stack, "int"),
            Opcode::F2L => cast(stack, "long"),
            Opcode::F2D => cast(stack, "double"),
            Opcode::D2I => cast(stack, "int"),
            Opcode::D2L => cast(stack, "long"),
            Opcode::D2F => cast(stack, "float"),
            Opcode::I2B => cast(stack, "byte"),
            Opcode::I2C => cast(stack, "char"),
            Opcode::I2S => cast(stack, "short"),

            // Comparisons (result pushed as an expression)
            Opcode::LCmp | Opcode::FCmpL | Opcode::FCmpG |
            Opcode::DCmpL | Opcode::DCmpG => binary(stack, "<=>"),

            // Branch conditions - emit as comments with target
            Opcode::IfEq(target)     => cond_branch(stack, lines, indent, "== 0", *target),
            Opcode::IfNe(target)     => cond_branch(stack, lines, indent, "!= 0", *target),
            Opcode::IfLt(target)     => cond_branch(stack, lines, indent, "< 0",  *target),
            Opcode::IfGe(target)     => cond_branch(stack, lines, indent, ">= 0", *target),
            Opcode::IfGt(target)     => cond_branch(stack, lines, indent, "> 0",  *target),
            Opcode::IfLe(target)     => cond_branch(stack, lines, indent, "<= 0", *target),
            Opcode::IfNull(target)   => cond_branch(stack, lines, indent, "== null", *target),
            Opcode::IfNonNull(target)=> cond_branch(stack, lines, indent, "!= null", *target),

            Opcode::IfICmpEq(t) => cmp_branch(stack, lines, indent, "==", *t),
            Opcode::IfICmpNe(t) => cmp_branch(stack, lines, indent, "!=", *t),
            Opcode::IfICmpLt(t) => cmp_branch(stack, lines, indent, "<",  *t),
            Opcode::IfICmpGe(t) => cmp_branch(stack, lines, indent, ">=", *t),
            Opcode::IfICmpGt(t) => cmp_branch(stack, lines, indent, ">",  *t),
            Opcode::IfICmpLe(t) => cmp_branch(stack, lines, indent, "<=", *t),
            Opcode::IfACmpEq(t) => cmp_branch(stack, lines, indent, "==", *t),
            Opcode::IfACmpNe(t) => cmp_branch(stack, lines, indent, "!=", *t),

            Opcode::Goto(target) => {
                lines.push(format!("{}// goto {}", indent, target));
            }

            Opcode::TableSwitch { default, low, high, offsets } => {
                let val = stack.pop().unwrap_or_else(|| "?".into());
                lines.push(format!("{}switch ({}) {{  // {} to {}, default: {}", indent, val, low, high, default));
                for (i, off) in offsets.iter().enumerate() {
                    lines.push(format!("{}    case {}: // goto {}", indent, low + i as i32, off));
                }
                lines.push(format!("{}    default: // goto {}", indent, default));
                lines.push(format!("{}}}", indent));
            }

            Opcode::LookupSwitch { default, pairs } => {
                let val = stack.pop().unwrap_or_else(|| "?".into());
                lines.push(format!("{}switch ({}) {{  // default: {}", indent, val, default));
                for (key, off) in pairs {
                    lines.push(format!("{}    case {}: // goto {}", indent, key, off));
                }
                lines.push(format!("{}    default: // goto {}", indent, default));
                lines.push(format!("{}}}", indent));
            }

            // Returns
            Opcode::Return => {
                lines.push(format!("{}return;", indent));
            }
            Opcode::IReturn | Opcode::LReturn | Opcode::FReturn |
            Opcode::DReturn | Opcode::AReturn => {
                let val = stack.pop().unwrap_or_else(|| "?".into());
                lines.push(format!("{}return {};", indent, val));
            }

            // Field access
            Opcode::GetStatic { class, name, .. } => {
                let simple = class.split('.').last().unwrap_or(class.as_str());
                stack.push(format!("{}.{}", simple, name));
            }
            Opcode::PutStatic { class, name, .. } => {
                let val = stack.pop().unwrap_or_else(|| "?".into());
                let simple = class.split('.').last().unwrap_or(class.as_str());
                lines.push(format!("{}{}.{} = {};", indent, simple, name, val));
            }
            Opcode::GetField { name, .. } => {
                let obj = stack.pop().unwrap_or_else(|| "?".into());
                stack.push(format!("{}.{}", obj, name));
            }
            Opcode::PutField { name, .. } => {
                let val = stack.pop().unwrap_or_else(|| "?".into());
                let obj = stack.pop().unwrap_or_else(|| "?".into());
                lines.push(format!("{}{}.{} = {};", indent, obj, name, val));
            }

            // Method invocations
            Opcode::InvokeVirtual { class: _, name, descriptor } |
            Opcode::InvokeInterface { class: _, name, descriptor } => {
                let args = pop_args(stack, descriptor);
                let obj  = stack.pop().unwrap_or_else(|| "this".into());
                let call = format!("{}.{}({})", obj, name, args);
                // If return type is void, emit as statement; otherwise push
                if descriptor.ends_with(")V") {
                    lines.push(format!("{}{};", indent, call));
                } else {
                    stack.push(call);
                }
            }
            Opcode::InvokeSpecial { class, name, descriptor } => {
                let args = pop_args(stack, descriptor);
                if name == "<init>" {
                    let obj = stack.pop().unwrap_or_else(|| "?".into());
                    if obj == "new_object" {
                        // Merged with preceding NEW
                        let simple = class.split('.').last().unwrap_or(class.as_str());
                        stack.push(format!("new {}({})", simple, args));
                    } else {
                        lines.push(format!("{}super({});", indent, args));
                    }
                } else {
                    let obj  = stack.pop().unwrap_or_else(|| "this".into());
                    let call = format!("{}.{}({})", obj, name, args);
                    if descriptor.ends_with(")V") {
                        lines.push(format!("{}{};", indent, call));
                    } else {
                        stack.push(call);
                    }
                }
            }
            Opcode::InvokeStatic { class, name, descriptor } => {
                let args   = pop_args(stack, descriptor);
                let simple = class.split('.').last().unwrap_or(class.as_str());
                let call   = format!("{}.{}({})", simple, name, args);
                if descriptor.ends_with(")V") {
                    lines.push(format!("{}{};", indent, call));
                } else {
                    stack.push(call);
                }
            }
            Opcode::InvokeDynamic { name, descriptor } => {
                let args = pop_args(stack, descriptor);
                let call = format!("/* lambda */ {}({})", name, args);
                if descriptor.ends_with(")V") {
                    lines.push(format!("{}{};", indent, call));
                } else {
                    stack.push(call);
                }
            }

            // Object creation
            Opcode::New(class) => {
                // We push a placeholder; InvokeSpecial <init> will merge it
                let simple = class.split('.').last().unwrap_or(class.as_str());
                stack.push(format!("new_{}__pending", simple));
            }
            Opcode::NewArray(at) => {
                let len = stack.pop().unwrap_or_else(|| "?".into());
                stack.push(format!("new {}[{}]", at.as_str(), len));
            }
            Opcode::ANewArray(class) => {
                let len    = stack.pop().unwrap_or_else(|| "?".into());
                let simple = class.split('.').last().unwrap_or(class.as_str());
                stack.push(format!("new {}[{}]", simple, len));
            }
            Opcode::MultiANewArray { class, dimensions } => {
                let dims: Vec<String> = (0..*dimensions)
                    .map(|_| format!("[{}]", stack.pop().unwrap_or_else(|| "?".into())))
                    .rev()
                    .collect();
                let simple = class.split('.').last().unwrap_or(class.as_str());
                stack.push(format!("new {}{}", simple, dims.concat()));
            }
            Opcode::ArrayLength => {
                let arr = stack.pop().unwrap_or_else(|| "?".into());
                stack.push(format!("{}.length", arr));
            }
            Opcode::AThrow => {
                let ex = stack.pop().unwrap_or_else(|| "?".into());
                lines.push(format!("{}throw {};", indent, ex));
            }
            Opcode::CheckCast(class) => {
                let obj    = stack.pop().unwrap_or_else(|| "?".into());
                let simple = class.split('.').last().unwrap_or(class.as_str());
                stack.push(format!("(({}) {})", simple, obj));
            }
            Opcode::InstanceOf(class) => {
                let obj    = stack.pop().unwrap_or_else(|| "?".into());
                let simple = class.split('.').last().unwrap_or(class.as_str());
                stack.push(format!("{} instanceof {}", obj, simple));
            }
            Opcode::MonitorEnter => {
                let obj = stack.pop().unwrap_or_else(|| "?".into());
                lines.push(format!("{}synchronized ({}) {{", indent, obj));
            }
            Opcode::MonitorExit => {
                lines.push(format!("{}}}", indent));
            }

            Opcode::Ret(_) | Opcode::Jsr(_) => {
                lines.push(format!("{}// jsr/ret (deprecated subroutine)", indent));
            }

            Opcode::Unknown(b) => {
                lines.push(format!("{}// unknown opcode: 0x{:02x}", indent, b));
            }

            // Remaining no-op stack-manipulation variants not handled above
            _ => {}
        }
    }
}

// Pops the correct number of arguments from the stack based on the descriptor.
fn pop_args(stack: &mut Vec<String>, descriptor: &str) -> String {
    // Use the proper descriptor parser to count parameters.
    let (params, _) = crate::types::parse_method_descriptor(descriptor);
    let count = params.len();

    let mut args: Vec<String> = (0..count)
        .map(|_| stack.pop().unwrap_or_else(|| "?".into()))
        .collect();
    args.reverse();
    args.join(", ")
}

fn binary(stack: &mut Vec<String>, op: &str) {
    let rhs = stack.pop().unwrap_or_else(|| "?".into());
    let lhs = stack.pop().unwrap_or_else(|| "?".into());
    stack.push(format!("({} {} {})", lhs, op, rhs));
}

fn cast(stack: &mut Vec<String>, ty: &str) {
    let val = stack.pop().unwrap_or_else(|| "?".into());
    stack.push(format!("(({}) {})", ty, val));
}

fn cond_branch(
    stack: &mut Vec<String>,
    lines: &mut Vec<String>,
    indent: &str,
    cmp: &str,
    target: i32,
) {
    let val = stack.pop().unwrap_or_else(|| "?".into());
    lines.push(format!("{}if ({} {}) {{ /* goto {} */ }}", indent, val, cmp, target));
}

fn cmp_branch(
    stack: &mut Vec<String>,
    lines: &mut Vec<String>,
    indent: &str,
    op: &str,
    target: i32,
) {
    let rhs = stack.pop().unwrap_or_else(|| "?".into());
    let lhs = stack.pop().unwrap_or_else(|| "?".into());
    lines.push(format!("{}if ({} {} {}) {{ /* goto {} */ }}", indent, lhs, op, rhs, target));
}

fn local_name(index: u16) -> String {
    match index {
        0 => "this".into(),
        n => format!("local{}", n),
    }
}

fn format_ldc(val: &LdcValue) -> String {
    match val {
        LdcValue::Int(v)    => v.to_string(),
        LdcValue::Long(v)   => format!("{}L", v),
        LdcValue::Float(v)  => format!("{}f", v),
        LdcValue::Double(v) => format!("{}d", v),
        LdcValue::String(s) => format!("\"{}\"", s.replace('"', "\\\"")),
        LdcValue::Class(c)  => {
            let simple = c.split('.').last().unwrap_or(c.as_str());
            format!("{}.class", simple)
        }
    }
}
