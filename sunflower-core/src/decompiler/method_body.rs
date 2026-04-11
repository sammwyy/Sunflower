// Reconstructs readable Java statements from a method's instruction list.
//
// Strategy: a two-phase approach.
//   1. Build an offset→index map from the instruction list.
//   2. Walk instructions recursively via `emit_range`.  When a conditional
//      branch is encountered we look ahead to classify the structure:
//
//        if/else  →  cond_branch T  /  [then body]  /  goto E  /  T:[else body]  /  E:…
//        plain if →  cond_branch T  /  [then body]  /  T:…
//        loop     →  backward goto (emitted as a comment)
//        other    →  raw `// goto N` comment (unresolvable)

use std::collections::HashMap;
use crate::ast::nodes::{Instruction, LdcValue, MethodBody, Opcode};

// ─────────────────────────────────────────────────────────────────────────────
// Public type
// ─────────────────────────────────────────────────────────────────────────────

pub struct MethodBodyEmitter<'a> {
    body: &'a MethodBody,
    local_names: HashMap<u16, String>,
    /// True when emitting a constructor (suppresses the trailing bare `return;`).
    is_constructor: bool,
}

// ─────────────────────────────────────────────────────────────────────────────
// Conditional-branch descriptor
// ─────────────────────────────────────────────────────────────────────────────

struct CondBranch {
    /// The *inverted* condition string so the if-body maps to the fall-through path.
    condition: String,
    /// Bytecode offset of the jump target (executed when original condition is true).
    target: i32,
    /// 1 for single-value tests (IfEq/…), 2 for two-value comparisons (IfICmp…/IfACmp…).
    pop_count: u8,
}

impl CondBranch {
    fn from_opcode(op: &Opcode) -> Option<Self> {
        macro_rules! b1 {
            ($cond:expr, $t:expr) => {
                Some(Self { condition: $cond.to_owned(), target: *$t, pop_count: 1 })
            };
        }
        macro_rules! b2 {
            ($cond:expr, $t:expr) => {
                Some(Self { condition: $cond.to_owned(), target: *$t, pop_count: 2 })
            };
        }
        // The JVM branches when the condition is TRUE, so we emit the inverted
        // condition to keep the if-body as the fall-through (natural) path.
        match op {
            Opcode::IfEq(t)      => b1!("!= 0",   t),
            Opcode::IfNe(t)      => b1!("== 0",   t),
            Opcode::IfLt(t)      => b1!(">= 0",   t),
            Opcode::IfGe(t)      => b1!("< 0",    t),
            Opcode::IfGt(t)      => b1!("<= 0",   t),
            Opcode::IfLe(t)      => b1!("> 0",    t),
            Opcode::IfNull(t)    => b1!("!= null", t),
            Opcode::IfNonNull(t) => b1!("== null", t),
            Opcode::IfICmpEq(t)  => b2!("!=", t),
            Opcode::IfICmpNe(t)  => b2!("==", t),
            Opcode::IfICmpLt(t)  => b2!(">=", t),
            Opcode::IfICmpGe(t)  => b2!("<",  t),
            Opcode::IfICmpGt(t)  => b2!("<=", t),
            Opcode::IfICmpLe(t)  => b2!(">",  t),
            Opcode::IfACmpEq(t)  => b2!("!=", t),
            Opcode::IfACmpNe(t)  => b2!("==", t),
            _ => None,
        }
    }

    /// Pops the required number of values from the stack and builds the
    /// full condition expression string.
    fn build_expr(&self, stack: &mut Vec<String>) -> String {
        if self.pop_count == 2 {
            let rhs = stack.pop().unwrap_or_else(|| "?".into());
            let lhs = stack.pop().unwrap_or_else(|| "?".into());
            format!("{} {} {}", lhs, self.condition, rhs)
        } else {
            let val = stack.pop().unwrap_or_else(|| "?".into());
            format!("{} {}", val, self.condition)
        }
    }
}

// ─────────────────────────────────────────────────────────────────────────────
// Emitter impl
// ─────────────────────────────────────────────────────────────────────────────

impl<'a> MethodBodyEmitter<'a> {
    pub fn new(
        body: &'a MethodBody,
        local_names: HashMap<u16, String>,
        is_constructor: bool,
    ) -> Self {
        Self { body, local_names, is_constructor }
    }

    pub fn emit(&self) -> String {
        // Build offset → instruction-index map for O(1) CFG lookups.
        let offset_map: HashMap<u32, usize> = self.body.instructions
            .iter()
            .enumerate()
            .map(|(i, instr)| (instr.offset, i))
            .collect();

        let mut stack: Vec<String> = Vec::new();
        let mut lines: Vec<String> = Vec::new();
        let indent = "        ";

        self.emit_range(
            &self.body.instructions,
            0,
            self.body.instructions.len(),
            &offset_map,
            &mut stack,
            &mut lines,
            indent,
        );

        // Flush any values left on the stack, suppressing stale NEW placeholders.
        for remaining in stack.drain(..) {
            if !is_new_pending(&remaining) {
                lines.push(format!("{}{};", indent, remaining));
            }
        }

        lines.join("\n") + "\n"
    }

    // ── Core recursive emitter ───────────────────────────────────────────────

    /// Emits instructions in the half-open range `[start, end)`, recursing into
    /// structured sub-blocks when branch patterns are detected.
    fn emit_range(
        &self,
        instrs: &[Instruction],
        start: usize,
        end: usize,
        offset_map: &HashMap<u32, usize>,
        stack: &mut Vec<String>,
        lines: &mut Vec<String>,
        indent: &str,
    ) {
        let mut i = start;
        while i < end {
            let instr = &instrs[i];

            // ── Conditional branches → if / if-else reconstruction ───────────
            if let Some(cb) = CondBranch::from_opcode(&instr.opcode) {
                let cond_expr = cb.build_expr(stack);
                let handled   = self.try_emit_if(
                    instrs, i, end, &cb, &cond_expr, offset_map, stack, lines, indent,
                );
                if let Some(next_i) = handled {
                    i = next_i;
                } else {
                    // Unresolvable branch – best-effort inline comment
                    lines.push(format!("{}if ({}) {{ /* goto {} */ }}", indent, cond_expr, cb.target));
                    i += 1;
                }
                continue;
            }

            // ── Goto ─────────────────────────────────────────────────────────
            if let Opcode::Goto(target) = &instr.opcode {
                let target_as_u32 = *target as u32;
                if let Some(tidx) = offset_map.get(&target_as_u32).copied() {
                    if tidx <= i {
                        // Backward goto → loop edge
                        lines.push(format!("{}// continue (loop)", indent));
                    }
                    // Forward goto within the range was already consumed by the
                    // if/else detection; silently skip.
                } else {
                    lines.push(format!("{}// goto {}", indent, target));
                }
                i += 1;
                continue;
            }

            // ── All other instructions ────────────────────────────────────────
            let is_last_overall = i + 1 == instrs.len();
            self.emit_single(instr, is_last_overall, stack, lines, indent);
            i += 1;
        }
    }

    /// Attempts to classify and emit a structured `if` or `if/else` block
    /// starting at `branch_idx`.  Returns `Some(next_index)` on success.
    fn try_emit_if(
        &self,
        instrs: &[Instruction],
        branch_idx: usize,
        range_end: usize,
        cb: &CondBranch,
        cond_expr: &str,
        offset_map: &HashMap<u32, usize>,
        stack: &mut Vec<String>,
        lines: &mut Vec<String>,
        indent: &str,
    ) -> Option<usize> {
        // The jump target must resolve to an instruction index inside [branch_idx+1 .. range_end].
        let target_idx = offset_map.get(&(cb.target as u32)).copied()?;
        if target_idx <= branch_idx || target_idx > range_end {
            return None;
        }

        let child_indent = format!("{}    ", indent);

        // Detect if/else: the instruction immediately before the jump target
        // should be a forward `goto` that closes the then-block.
        //
        //   branch_idx : IfXxx → target_idx
        //   …          : [then body]
        //   target_idx-1 : goto → else_end
        //   target_idx : [else body]
        //   else_end   : …
        //
        if target_idx > 0 {
            if let Opcode::Goto(after_offset) = &instrs[target_idx - 1].opcode {
                if let Some(else_end_idx) = offset_map.get(&(*after_offset as u32)).copied() {
                    // The goto must jump forward (not into the then-block) and stay within range.
                    if else_end_idx >= target_idx && else_end_idx <= range_end {
                        lines.push(format!("{}if ({}) {{", indent, cond_expr));
                        // then-block: branch_idx+1 .. target_idx-1  (skip the closing goto)
                        self.emit_range(instrs, branch_idx + 1, target_idx - 1,
                                        offset_map, stack, lines, &child_indent);
                        lines.push(format!("{}}} else {{", indent));
                        // else-block: target_idx .. else_end_idx
                        self.emit_range(instrs, target_idx, else_end_idx,
                                        offset_map, stack, lines, &child_indent);
                        lines.push(format!("{}}}", indent));
                        return Some(else_end_idx);
                    }
                }
            }
        }

        // Plain if (no else): body is the fall-through up to target_idx.
        lines.push(format!("{}if ({}) {{", indent, cond_expr));
        self.emit_range(instrs, branch_idx + 1, target_idx,
                        offset_map, stack, lines, &child_indent);
        lines.push(format!("{}}}", indent));
        Some(target_idx)
    }

    // ── Single-instruction emitter (no branching opcodes) ────────────────────

    fn emit_single(
        &self,
        instr: &Instruction,
        is_last: bool,
        stack: &mut Vec<String>,
        lines: &mut Vec<String>,
        indent: &str,
    ) {
        match &instr.opcode {
            Opcode::Nop => {}

            // ── Constants ────────────────────────────────────────────────────
            Opcode::AConstNull  => stack.push("null".into()),
            Opcode::IConst(v)   => stack.push(v.to_string()),
            Opcode::LConst(v)   => stack.push(format!("{}L", v)),
            Opcode::FConst(v)   => stack.push(format!("{}f", v)),
            Opcode::DConst(v)   => stack.push(format!("{}d", v)),
            Opcode::BIPush(v)   => stack.push(v.to_string()),
            Opcode::SIPush(v)   => stack.push(v.to_string()),
            Opcode::Ldc(val)    => stack.push(format_ldc(val)),

            // ── Loads ────────────────────────────────────────────────────────
            Opcode::ILoad(i) | Opcode::LLoad(i) | Opcode::FLoad(i) |
            Opcode::DLoad(i) | Opcode::ALoad(i) => stack.push(self.local_name(*i)),

            // ── Array loads ──────────────────────────────────────────────────
            Opcode::IALoad | Opcode::LALoad | Opcode::FALoad | Opcode::DALoad |
            Opcode::AALoad | Opcode::BALoad | Opcode::CALoad | Opcode::SALoad => {
                let index = stack.pop().unwrap_or_else(|| "?".into());
                let array = stack.pop().unwrap_or_else(|| "?".into());
                stack.push(format!("{}[{}]", array, index));
            }

            // ── Stores ───────────────────────────────────────────────────────
            Opcode::IStore(i) | Opcode::LStore(i) | Opcode::FStore(i) |
            Opcode::DStore(i) | Opcode::AStore(i) => {
                let value = stack.pop().unwrap_or_else(|| "?".into());
                let name  = self.local_name(*i);
                // Suppress `this = this;` that javac generates in some constructors.
                if !(name == "this" && value == "this") {
                    lines.push(format!("{}{} = {};", indent, name, value));
                }
            }

            // ── Array stores ─────────────────────────────────────────────────
            Opcode::IAStore | Opcode::LAStore | Opcode::FAStore | Opcode::DAStore |
            Opcode::AAStore | Opcode::BAStore | Opcode::CAStore | Opcode::SAStore => {
                let value = stack.pop().unwrap_or_else(|| "?".into());
                let index = stack.pop().unwrap_or_else(|| "?".into());
                let array = stack.pop().unwrap_or_else(|| "?".into());
                lines.push(format!("{}{}[{}] = {};", indent, array, index, value));
            }

            // ── Stack manipulation ───────────────────────────────────────────
            Opcode::Pop  => { stack.pop(); }
            Opcode::Pop2 => { stack.pop(); stack.pop(); }
            Opcode::Dup  => {
                if let Some(top) = stack.last().cloned() { stack.push(top); }
            }
            Opcode::DupX1 => {
                let top  = stack.pop().unwrap_or_else(|| "?".into());
                let next = stack.pop().unwrap_or_else(|| "?".into());
                stack.push(top.clone()); stack.push(next); stack.push(top);
            }
            Opcode::Dup2 => {
                let top = stack.last().cloned().unwrap_or_else(|| "?".into());
                stack.push(top);
            }
            Opcode::Swap => {
                let a = stack.pop().unwrap_or_else(|| "?".into());
                let b = stack.pop().unwrap_or_else(|| "?".into());
                stack.push(a); stack.push(b);
            }

            // ── Arithmetic ───────────────────────────────────────────────────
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
                let name = self.local_name(*index);
                match *amount {
                    1  => lines.push(format!("{}{}++;",    indent, name)),
                    -1 => lines.push(format!("{}{}--;",    indent, name)),
                    n  => lines.push(format!("{}{} += {};", indent, name, n)),
                }
            }

            // ── Type conversions ─────────────────────────────────────────────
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

            // ── Comparisons ──────────────────────────────────────────────────
            Opcode::LCmp | Opcode::FCmpL | Opcode::FCmpG |
            Opcode::DCmpL | Opcode::DCmpG => binary(stack, "<=>"),

            // ── Returns ──────────────────────────────────────────────────────
            Opcode::Return => {
                // Suppress the trailing bare `return;` that javac always emits
                // at the end of constructors and void methods.
                if !(is_last && self.is_constructor) {
                    lines.push(format!("{}return;", indent));
                }
            }
            Opcode::IReturn | Opcode::LReturn | Opcode::FReturn |
            Opcode::DReturn | Opcode::AReturn => {
                let val = stack.pop().unwrap_or_else(|| "?".into());
                lines.push(format!("{}return {};", indent, val));
            }

            // ── Field access ─────────────────────────────────────────────────
            Opcode::GetStatic { class, name, .. } => {
                stack.push(format!("{}.{}", sname(class), name));
            }
            Opcode::PutStatic { class, name, .. } => {
                let val = stack.pop().unwrap_or_else(|| "?".into());
                lines.push(format!("{}{}.{} = {};", indent, sname(class), name, val));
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

            // ── Method invocations ───────────────────────────────────────────
            Opcode::InvokeVirtual { name, descriptor, .. } |
            Opcode::InvokeInterface { name, descriptor, .. } => {
                let args = pop_args(stack, descriptor);
                let obj  = stack.pop().unwrap_or_else(|| "this".into());
                let call = format!("{}.{}({})", obj, name, args);
                emit_call(lines, indent, &call, descriptor, stack);
            }
            Opcode::InvokeSpecial { class, name, descriptor } => {
                let args = pop_args(stack, descriptor);
                if name == "<init>" {
                    let obj = stack.pop().unwrap_or_else(|| "?".into());
                    if is_new_pending(&obj) {
                        // NEW + DUP + invokespecial <init>  →  `new Foo(args)`
                        stack.push(format!("new {}({})", sname(class), args));
                    } else if obj == "this" {
                        // super() call: suppress the implicit Object default constructor.
                        let is_implicit = class == "java.lang.Object" && args.is_empty();
                        if !is_implicit {
                            lines.push(format!("{}super({});", indent, args));
                        }
                    } else {
                        lines.push(format!("{}{}.{}({});", indent, obj, name, args));
                    }
                } else {
                    let obj  = stack.pop().unwrap_or_else(|| "this".into());
                    let call = format!("{}.{}({})", obj, name, args);
                    emit_call(lines, indent, &call, descriptor, stack);
                }
            }
            Opcode::InvokeStatic { class, name, descriptor } => {
                let args = pop_args(stack, descriptor);
                let call = format!("{}.{}({})", sname(class), name, args);
                emit_call(lines, indent, &call, descriptor, stack);
            }
            Opcode::InvokeDynamic { name, descriptor } => {
                let args = pop_args(stack, descriptor);
                let call = format!("/* lambda */ {}({})", name, args);
                emit_call(lines, indent, &call, descriptor, stack);
            }

            // ── Object creation ──────────────────────────────────────────────
            // Pattern: NEW Foo / DUP / (push args) / INVOKESPECIAL <init>
            // We push a sentinel; InvokeSpecial recognises it and replaces with
            // `new Foo(args)`.  Any leaked sentinel is suppressed in `emit()`.
            Opcode::New(class) => {
                stack.push(format!("new_{}__pending", sname(class)));
            }
            Opcode::NewArray(at) => {
                let len = stack.pop().unwrap_or_else(|| "?".into());
                stack.push(format!("new {}[{}]", at.as_str(), len));
            }
            Opcode::ANewArray(class) => {
                let len = stack.pop().unwrap_or_else(|| "?".into());
                stack.push(format!("new {}[{}]", sname(class), len));
            }
            Opcode::MultiANewArray { class, dimensions } => {
                let dims: Vec<String> = (0..*dimensions)
                    .map(|_| format!("[{}]", stack.pop().unwrap_or_else(|| "?".into())))
                    .rev()
                    .collect();
                stack.push(format!("new {}{}", sname(class), dims.concat()));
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
                let obj = stack.pop().unwrap_or_else(|| "?".into());
                stack.push(format!("(({}) {})", sname(class), obj));
            }
            Opcode::InstanceOf(class) => {
                let obj = stack.pop().unwrap_or_else(|| "?".into());
                stack.push(format!("{} instanceof {}", obj, sname(class)));
            }
            Opcode::MonitorEnter => {
                let obj = stack.pop().unwrap_or_else(|| "?".into());
                lines.push(format!("{}synchronized ({}) {{", indent, obj));
            }
            Opcode::MonitorExit => {
                lines.push(format!("{}}}", indent));
            }

            // ── Switch ───────────────────────────────────────────────────────
            Opcode::TableSwitch { default, low, high: _high, offsets } => {
                let val = stack.pop().unwrap_or_else(|| "?".into());
                lines.push(format!("{}switch ({}) {{", indent, val));
                for (k, off) in offsets.iter().enumerate() {
                    lines.push(format!("{}    case {}:", indent, low + k as i32));
                    lines.push(format!("{}        // goto {}", indent, off));
                    lines.push(format!("{}        break;", indent));
                }
                lines.push(format!("{}    default:", indent));
                lines.push(format!("{}        // goto {}", indent, default));
                lines.push(format!("{}        break;", indent));
                lines.push(format!("{}}}", indent));
            }
            Opcode::LookupSwitch { default, pairs } => {
                let val = stack.pop().unwrap_or_else(|| "?".into());
                lines.push(format!("{}switch ({}) {{", indent, val));
                for (key, off) in pairs {
                    lines.push(format!("{}    case {}:", indent, key));
                    lines.push(format!("{}        // goto {}", indent, off));
                    lines.push(format!("{}        break;", indent));
                }
                lines.push(format!("{}    default:", indent));
                lines.push(format!("{}        // goto {}", indent, default));
                lines.push(format!("{}        break;", indent));
                lines.push(format!("{}}}", indent));
            }

            Opcode::Ret(_) | Opcode::Jsr(_) => {
                lines.push(format!("{}// jsr/ret (deprecated subroutine)", indent));
            }
            Opcode::Unknown(b) => {
                lines.push(format!("{}// unknown opcode: 0x{:02x}", indent, b));
            }

            // Unhandled (e.g. DupX2, Dup2X1, Dup2X2, Swap already above)
            _ => {}
        }
    }

    fn local_name(&self, index: u16) -> String {
        self.local_names
            .get(&index)
            .cloned()
            .unwrap_or_else(|| match index {
                0 => "this".into(),
                n => format!("local{}", n),
            })
    }
}

// ─────────────────────────────────────────────────────────────────────────────
// Module-level helpers
// ─────────────────────────────────────────────────────────────────────────────

/// Returns the simple (unqualified) class name from a fully-qualified string.
fn sname(fqn: &str) -> &str {
    fqn.split('.').last().unwrap_or(fqn)
}

/// True for the `new_Foo__pending` sentinel pushed by the NEW opcode.
fn is_new_pending(s: &str) -> bool {
    s.starts_with("new_") && s.ends_with("__pending")
}

/// Pops method arguments from the stack in call order.
fn pop_args(stack: &mut Vec<String>, descriptor: &str) -> String {
    let (params, _) = crate::types::parse_method_descriptor(descriptor);
    let mut args: Vec<String> = (0..params.len())
        .map(|_| stack.pop().unwrap_or_else(|| "?".into()))
        .collect();
    args.reverse();
    args.join(", ")
}

/// Emits a method call as a statement (void) or pushes it as an expression.
fn emit_call(
    lines: &mut Vec<String>,
    indent: &str,
    call: &str,
    descriptor: &str,
    stack: &mut Vec<String>,
) {
    if descriptor.ends_with(")V") {
        lines.push(format!("{}{};", indent, call));
    } else {
        stack.push(call.to_owned());
    }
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
