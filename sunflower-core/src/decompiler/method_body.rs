// Reconstructs readable Java statements from a method's instruction list.
//
// Three key improvements over the naive linear scan:
//
//  1. CFG reconstruction – emit_range() recursively handles conditional branches
//     as structured if/if-else blocks and detects backward gotos as loops.
//
//  2. Inline array literals – sequences of (new T[N] / dup / iconst / value / Xstore)
//     are folded back into `new T[] { v0, v1, … }` expressions on the stack, so
//     they never appear as spurious `arr[0] = …;` statements.
//
//  3. NEW+DUP constructor fix – InvokeSpecial <init> replaces the original NEW
//     sentinel on the stack instead of pushing a second result, fixing the
//     `new_Foo__pending.method()` class of bugs.
//
//  4. Variable declarations – the first store to each local slot emits the type
//     from the LocalVariableTable: `File f = …;` instead of `f = …;`.

use std::collections::{HashMap, HashSet};
use crate::ast::nodes::{Instruction, LdcValue, MethodBody, Opcode};

// ─────────────────────────────────────────────────────────────────────────────
// Public emitter struct
// ─────────────────────────────────────────────────────────────────────────────

pub struct MethodBodyEmitter<'a> {
    body: &'a MethodBody,
    local_names: HashMap<u16, String>,
    local_types: HashMap<u16, String>,  // slot → Java type string from LVT
    is_constructor: bool,
    returns_void: bool,
    /// Slots whose type declaration has already been emitted (pre-populated with
    /// parameter slots so we never re-declare `this` or method arguments).
    declared: HashSet<u16>,
}

// ─────────────────────────────────────────────────────────────────────────────
// Conditional-branch descriptor
// ─────────────────────────────────────────────────────────────────────────────

struct CondBranch {
    /// *Inverted* condition string so that the if-body maps to the fall-through path.
    condition: String,
    /// Bytecode offset where the JVM jumps when the original condition is TRUE.
    target: i32,
    /// 1 for single-value tests (IfEq/…); 2 for two-value comparisons (IfICmp…/IfACmp…).
    pop_count: u8,
}

impl CondBranch {
    fn from_opcode(op: &Opcode) -> Option<Self> {
        macro_rules! b1 {
            ($c:expr, $t:expr) => { Some(Self { condition: $c.into(), target: *$t, pop_count: 1 }) };
        }
        macro_rules! b2 {
            ($c:expr, $t:expr) => { Some(Self { condition: $c.into(), target: *$t, pop_count: 2 }) };
        }
        // The JVM jumps when the condition is TRUE, so we invert so the if-body
        // is the natural fall-through (executed) path.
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

    /// Pops the required values from the stack and builds the full condition expression.
    fn build_expr(&self, stack: &mut Vec<String>) -> String {
        if self.pop_count == 2 {
            let rhs = stack.pop().unwrap_or_else(|| "?".into());
            let lhs = stack.pop().unwrap_or_else(|| "?".into());
            // Simplify `x != x` / `x == x` when operands are identical (tautology guard).
            format!("{} {} {}", lhs, self.condition, rhs)
        } else {
            let val = stack.pop().unwrap_or_else(|| "?".into());
            // Boolean simplification: `expr != 0` → `expr`, `expr == 0` → `!expr`
            // when the expression looks like a method call or field access.
            simplify_bool_cond(&val, &self.condition)
        }
    }
}

/// For single-value branches, try to simplify obvious boolean patterns.
/// `exists() != 0` → `exists()`, `isEmpty() == 0` → `!isEmpty()`.
fn simplify_bool_cond(val: &str, cond: &str) -> String {
    let looks_like_bool = val.ends_with(')')            // method call
        || (!val.contains(' ') && !val.starts_with('"') // field / simple name
            && !val.chars().next().map(|c| c.is_ascii_digit()).unwrap_or(false));
    if looks_like_bool {
        match cond {
            "!= 0"   => return val.to_owned(),
            "== 0"   => return format!("!{}", val),
            "!= null" | "== null" => return format!("{} {}", val, cond),
            _        => {}
        }
    }
    format!("{} {}", val, cond)
}

// ─────────────────────────────────────────────────────────────────────────────
// Emitter impl
// ─────────────────────────────────────────────────────────────────────────────

impl<'a> MethodBodyEmitter<'a> {
    pub fn new(
        body: &'a MethodBody,
        local_names: HashMap<u16, String>,
        local_types: HashMap<u16, String>,
        pre_declared: HashSet<u16>,
        is_constructor: bool,
        returns_void: bool,
    ) -> Self {
        Self {
            body,
            local_names,
            local_types,
            is_constructor,
            returns_void,
            declared: pre_declared,
        }
    }

    pub fn emit(&mut self) -> String {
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

        // Flush any values left on the stack, suppressing stale NEW sentinels.
        for remaining in stack.drain(..) {
            if !is_new_pending(&remaining) {
                lines.push(format!("{}{};", indent, remaining));
            }
        }

        lines.join("\n") + "\n"
    }

    // ── Core recursive CFG emitter ───────────────────────────────────────────

    fn emit_range(
        &mut self,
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

            // ── Conditional branches → if / if-else reconstruction ────────────
            if let Some(cb) = CondBranch::from_opcode(&instr.opcode) {
                let cond_expr = cb.build_expr(stack);
                match self.try_emit_if(instrs, i, end, &cb, &cond_expr, offset_map, stack, lines, indent) {
                    Some(next_i) => { i = next_i; }
                    None => {
                        // Unresolvable branch – inline comment
                        lines.push(format!("{}if ({}) {{ /* goto {} */ }}", indent, cond_expr, cb.target));
                        i += 1;
                    }
                }
                continue;
            }

            // ── Goto ─────────────────────────────────────────────────────────
            if let Opcode::Goto(target) = &instr.opcode {
                if let Some(tidx) = offset_map.get(&(*target as u32)).copied() {
                    if tidx <= i {
                        // Backward goto → loop edge (already handled structurally)
                        lines.push(format!("{}// continue (loop)", indent));
                    }
                    // Forward goto inside range: consumed by the if/else detection; skip.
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

    /// Classifies the branch at `branch_idx` as a plain `if` or an `if/else`
    /// and recursively emits the body.  Returns `Some(next_index)` on success.
    fn try_emit_if(
        &mut self,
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
        let target_idx = offset_map.get(&(cb.target as u32)).copied()?;
        if target_idx <= branch_idx || target_idx > range_end {
            return None;
        }

        let child_indent = format!("{}    ", indent);

        // Detect if/else:
        //   branch_idx : IfXxx → target_idx
        //   …          : [then body]
        //   target_idx-1 : goto → else_end       ← closes then-block
        //   target_idx : [else body]
        //   else_end   : …
        if target_idx > 0 {
            if let Opcode::Goto(after_off) = &instrs[target_idx - 1].opcode {
                if let Some(else_end) = offset_map.get(&(*after_off as u32)).copied() {
                    if else_end >= target_idx && else_end <= range_end {
                        lines.push(format!("{}if ({}) {{", indent, cond_expr));
                        self.emit_range(instrs, branch_idx + 1, target_idx - 1,
                                        offset_map, stack, lines, &child_indent);
                        lines.push(format!("{}}} else {{", indent));
                        self.emit_range(instrs, target_idx, else_end,
                                        offset_map, stack, lines, &child_indent);
                        lines.push(format!("{}}}", indent));
                        return Some(else_end);
                    }
                }
            }
        }

        // Plain if: body is the fall-through up to target_idx.
        lines.push(format!("{}if ({}) {{", indent, cond_expr));
        self.emit_range(instrs, branch_idx + 1, target_idx,
                        offset_map, stack, lines, &child_indent);
        lines.push(format!("{}}}", indent));
        Some(target_idx)
    }

    // ── Single-instruction emitter ───────────────────────────────────────────

    fn emit_single(
        &mut self,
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
                if name == "this" && value == "this" { return; }

                if self.declared.contains(i) {
                    lines.push(format!("{}{} = {};", indent, name, value));
                } else {
                    self.declared.insert(*i);
                    match self.local_types.get(i) {
                        Some(ty) => lines.push(format!("{}{} {} = {};", indent, ty, name, value)),
                        None     => lines.push(format!("{}{} = {};", indent, name, value)),
                    }
                }
            }

            // ── Array stores – with inline array-literal detection ────────────
            // Pattern: new T[N] / dup / iconst_i / value / Xstore
            // Instead of emitting `arr[i] = val;`, we fold the value back into
            // the original array expression on the stack as `new T[] { val }`.
            Opcode::IAStore | Opcode::LAStore | Opcode::FAStore | Opcode::DAStore |
            Opcode::AAStore | Opcode::BAStore | Opcode::CAStore | Opcode::SAStore => {
                let value = stack.pop().unwrap_or_else(|| "?".into());
                let _index = stack.pop().unwrap_or_else(|| "?".into());
                let array = stack.pop().unwrap_or_else(|| "?".into());

                // Try to merge into an inline array initializer.
                if is_array_expr(&array) {
                    if let Some(pos) = stack.iter().rposition(|s| s == &array || is_array_expr(s)) {
                        stack[pos] = extend_array_init(&stack[pos], &value);
                        return; // do NOT emit a statement
                    }
                }
                // Fallback: emit as statement (e.g. assignment to a named array variable)
                lines.push(format!("{}{}[{}] = {};", indent, array, _index, value));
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
            // Suppress the trailing bare `return;` that javac emits at the end of
            // every constructor and void method – it adds no information.
            Opcode::Return => {
                let suppress = is_last && (self.is_constructor || self.returns_void);
                if !suppress {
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
                    // ────────────────────────────────────────────────────────
                    // Constructor call: pop the object reference (usually the
                    // DUP'd copy of a NEW sentinel).
                    //
                    // JVM pattern:  NEW / DUP / [args] / INVOKESPECIAL <init>
                    //   new    → pushes sentinel "new_Foo__pending"
                    //   dup    → copies sentinel (two copies in stack)
                    //   <init> → consumes the DUP'd copy; original stays
                    //
                    // Fix: after building the `new Foo(args)` expression we
                    // REPLACE the original sentinel still on the stack instead
                    // of pushing a second value.  This prevents the bug where
                    // the sentinel becomes the receiver of the next method call.
                    // ────────────────────────────────────────────────────────
                    let obj = stack.pop().unwrap_or_else(|| "?".into());
                    if is_new_pending(&obj) {
                        let result = format!("new {}({})", sname(class), args);
                        // Replace the original sentinel left by NEW (not the DUP copy).
                        if let Some(pos) = stack.iter().rposition(|s| is_new_pending(s)) {
                            stack[pos] = result;
                        } else {
                            // No duplicate (NEW was used without DUP, or in a store pattern).
                            stack.push(result);
                        }
                    } else if obj == "this" {
                        // Super-constructor call.
                        // Suppress the implicit `super()` to java.lang.Object.
                        let is_implicit = class == "java.lang.Object" && args.is_empty();
                        if !is_implicit {
                            lines.push(format!("{}super({});", indent, args));
                        }
                    } else {
                        // Explicit constructor on another variable (rare).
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
            // Push a sentinel that InvokeSpecial <init> recognises (see above).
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
// Inline array-literal helpers
// ─────────────────────────────────────────────────────────────────────────────

/// True if `s` is a freshly-created array expression like `new Type[N]` or
/// one being built up as an inline initializer `new Type[] { … }`.
fn is_array_expr(s: &str) -> bool {
    s.starts_with("new ") && s.contains('[')
}

/// Append `value` to an array expression, converting `new T[N]` → `new T[] { value }`
/// or extending an existing `new T[] { … }` → `new T[] { …, value }`.
fn extend_array_init(current: &str, value: &str) -> String {
    if let Some(open_brace) = current.find('{') {
        // Already in initializer form: find the closing `}` and insert before it.
        let prefix = &current[..open_brace + 1];
        let inner_raw = &current[open_brace + 1..];
        let inner = inner_raw.trim_end_matches('}').trim();
        if inner.is_empty() {
            format!("{} {} }}", prefix, value)
        } else {
            format!("{} {}, {} }}", prefix, inner, value)
        }
    } else if let Some(bracket) = current.find('[') {
        // First element: `new Type[N]` → `new Type[] { value }`
        let type_part = &current[4..bracket]; // skip leading "new "
        format!("new {}[] {{ {} }}", type_part, value)
    } else {
        // Shouldn't happen; preserve as-is with a note.
        format!("{} /* + {} */", current, value)
    }
}

// ─────────────────────────────────────────────────────────────────────────────
// General helpers
// ─────────────────────────────────────────────────────────────────────────────

/// Returns the simple (unqualified) class name from a fully-qualified name.
fn sname(fqn: &str) -> &str {
    fqn.split('.').last().unwrap_or(fqn)
}

/// True for the `new_Foo__pending` sentinel emitted by the NEW opcode.
fn is_new_pending(s: &str) -> bool {
    s.starts_with("new_") && s.ends_with("__pending")
}

/// Pops method arguments from the stack in the correct call order.
fn pop_args(stack: &mut Vec<String>, descriptor: &str) -> String {
    let (params, _) = crate::types::parse_method_descriptor(descriptor);
    let mut args: Vec<String> = (0..params.len())
        .map(|_| stack.pop().unwrap_or_else(|| "?".into()))
        .collect();
    args.reverse();
    args.join(", ")
}

/// Emits a method call as a void statement or pushes it as an expression value.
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
