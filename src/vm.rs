use std::cell::RefCell;
use std::collections::HashMap;
use std::fmt;
use std::io::{self, BufRead, IsTerminal, Write};
use std::rc::Rc;

use crate::bytecode::{CompiledBlock, CompiledFunction, ConstValue, OpCode};
use crate::error::{ErrorStage, KumoError};

#[derive(Debug, Clone, Default)]
pub struct KumoMap {
    pub entries: Vec<(String, Value)>,
    index: HashMap<String, usize>,
}

impl KumoMap {
    pub fn get(&self, key: &str) -> Option<&Value> {
        self.index
            .get(key)
            .and_then(|&idx| self.entries.get(idx).map(|(_, v)| v))
    }

    pub fn insert(&mut self, key: String, val: Value) {
        if let Some(&idx) = self.index.get(&key) {
            self.entries[idx].1 = val;
        } else {
            let idx = self.entries.len();
            self.index.insert(key.clone(), idx);
            self.entries.push((key, val));
        }
    }

    pub fn remove(&mut self, key: &str) -> Option<Value> {
        let idx = self.index.remove(key)?;
        let (_, removed) = self.entries.remove(idx);
        for (i, (k, _)) in self.entries.iter().enumerate().skip(idx) {
            self.index.insert(k.clone(), i);
        }
        Some(removed)
    }

    pub fn contains_key(&self, key: &str) -> bool {
        self.index.contains_key(key)
    }

    pub fn len(&self) -> usize {
        self.entries.len()
    }

    pub fn is_empty(&self) -> bool {
        self.entries.is_empty()
    }
}

impl PartialEq for KumoMap {
    fn eq(&self, other: &Self) -> bool {
        self.len() == other.len() && self.entries.iter().all(|(k, v)| other.get(k) == Some(v))
    }
}

#[derive(Debug, Clone)]
pub enum Value {
    Int(i64),
    Float(f64),
    Bool(bool),
    Str(String),
    List(Rc<RefCell<Vec<Value>>>),
    Map(Rc<RefCell<KumoMap>>),
    Function(Rc<CompiledFunction>),
    TypeTag(&'static str),
    Builtin(&'static str),
    None,
}

impl Value {
    pub fn type_name(&self) -> &'static str {
        match self {
            Value::Int(_) => "int",
            Value::Float(_) => "float",
            Value::Bool(_) => "bool",
            Value::Str(_) => "text",
            Value::List(_) => "list",
            Value::Map(_) => "map",
            Value::Function(_) => "fn",
            Value::TypeTag(_) => "type",
            Value::Builtin(_) => "builtin",
            Value::None => "none",
        }
    }

    pub fn is_truthy(&self) -> bool {
        match self {
            Value::Bool(b) => *b,
            Value::Int(n) => *n != 0,
            Value::Float(f) => *f != 0.0 && !f.is_nan(),
            Value::Str(s) => !s.is_empty(),
            Value::List(l) => !l.borrow().is_empty(),
            Value::Map(m) => !m.borrow().is_empty(),
            Value::None => false,
            Value::Function(_) | Value::TypeTag(_) | Value::Builtin(_) => true,
        }
    }
}

impl PartialEq for Value {
    fn eq(&self, other: &Self) -> bool {
        match (self, other) {
            (Value::Int(a), Value::Int(b)) => a == b,
            (Value::Float(a), Value::Float(b)) => a == b,
            (Value::Int(a), Value::Float(b)) => (*a as f64) == *b,
            (Value::Float(a), Value::Int(b)) => *a == (*b as f64),
            (Value::Bool(a), Value::Bool(b)) => a == b,
            (Value::Str(a), Value::Str(b)) => a == b,
            (Value::None, Value::None) => true,
            (Value::TypeTag(a), Value::TypeTag(b)) => a == b,
            (Value::Builtin(a), Value::Builtin(b)) => a == b,
            (Value::List(a), Value::List(b)) => *a.borrow() == *b.borrow(),
            (Value::Map(a), Value::Map(b)) => *a.borrow() == *b.borrow(),
            (Value::Function(a), Value::Function(b)) => Rc::ptr_eq(a, b),
            _ => false,
        }
    }
}

impl fmt::Display for Value {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Value::Int(n) => write!(f, "{}", n),
            Value::Float(v) => {
                if v.fract() == 0.0 && v.is_finite() {
                    write!(f, "{:.1}", v)
                } else {
                    write!(f, "{}", v)
                }
            }
            Value::Bool(b) => write!(f, "{}", b),
            Value::Str(s) => write!(f, "{}", s),
            Value::None => write!(f, "none"),
            Value::TypeTag(name) => write!(f, "<type {}>", name),
            Value::Builtin(name) => write!(f, "<builtin {}>", name),
            Value::Function(func) => write!(f, "<fn {}>", func.name),
            Value::List(items) => {
                let list = items.borrow();
                write!(f, "[")?;
                for (i, item) in list.iter().enumerate() {
                    if i > 0 {
                        write!(f, ", ")?;
                    }
                    match item {
                        Value::Str(s) => write!(f, "'{}'", s)?,
                        other => write!(f, "{}", other)?,
                    }
                }
                write!(f, "]")
            }
            Value::Map(map) => {
                let m = map.borrow();
                write!(f, "{{")?;
                for (i, (k, v)) in m.entries.iter().enumerate() {
                    if i > 0 {
                        write!(f, ", ")?;
                    }
                    match v {
                        Value::Str(s) => write!(f, "'{}': '{}'", k, s)?,
                        other => write!(f, "'{}': {}", k, other)?,
                    }
                }
                write!(f, "}}")
            }
        }
    }
}

pub struct VmIo<'a> {
    pub stdin: Box<dyn BufRead + 'a>,
    pub stdout: Box<dyn Write + 'a>,
    pub interactive: bool,
}

impl<'a> VmIo<'a> {
    pub fn stdio() -> Self {
        let interactive = io::stdin().is_terminal();
        Self {
            stdin: Box::new(io::BufReader::new(io::stdin())),
            stdout: Box::new(io::stdout()),
            interactive,
        }
    }

    pub fn buffered(input: &'a [u8], output: &'a mut Vec<u8>) -> Self {
        Self {
            stdin: Box::new(io::Cursor::new(input)),
            stdout: Box::new(output),
            interactive: false,
        }
    }
}

pub struct Vm<'io, 'buf> {
    block_index: usize,
    globals: HashMap<String, Value>,
    stack: Vec<Value>,
    io: &'io mut VmIo<'buf>,
}

impl<'io, 'buf> Vm<'io, 'buf> {
    pub fn new(block_index: usize, io: &'io mut VmIo<'buf>) -> Self {
        let mut globals = HashMap::new();
        for name in [
            "print", "input", "len", "range", "type", "append", "pop", "keys", "contains", "trim",
            "upper", "lower", "split", "join", "abs", "min", "max",
        ] {
            globals.insert(name.to_string(), Value::Builtin(name));
        }
        for tag in ["text", "number", "int", "float", "bool", "list", "map"] {
            globals.insert(tag.to_string(), Value::TypeTag(tag));
        }
        Self {
            block_index,
            globals,
            stack: Vec::new(),
            io,
        }
    }

    pub fn execute_block(&mut self, block: &CompiledBlock) -> Result<Value, KumoError> {
        let func = Rc::new(block.entry.clone());
        self.call_function(func, &[], block.start_line)
    }

    fn runtime_err(&self, line: usize, code: &'static str, msg: impl Into<String>) -> KumoError {
        KumoError::new(
            code,
            ErrorStage::Runtime,
            Some(self.block_index),
            line,
            1,
            msg,
        )
    }

    fn call_function(
        &mut self,
        func: Rc<CompiledFunction>,
        args: &[Value],
        call_line: usize,
    ) -> Result<Value, KumoError> {
        if args.len() != func.params.len() {
            return Err(self.runtime_err(
                call_line,
                "KM403",
                format!(
                    "Function '{}' expected {} argument(s), got {}.",
                    func.name,
                    func.params.len(),
                    args.len()
                ),
            ));
        }

        let mut locals = vec![Value::None; func.local_count as usize];
        for (i, arg) in args.iter().enumerate() {
            locals[i] = arg.clone();
        }

        let code = &func.chunk.code;
        let lines = &func.chunk.lines;
        let consts = &func.chunk.constants;
        let mut ip: usize = 0;

        while ip < code.len() {
            let line = lines.get(ip).copied().unwrap_or(call_line);
            let op = code[ip];
            ip += 1;

            match op {
                OpCode::Const(idx) => {
                    let v = const_to_value(&consts[idx as usize]);
                    self.stack.push(v);
                }
                OpCode::LoadGlobal(idx) => {
                    let name = const_name(&consts[idx as usize]);
                    let val = self.globals.get(name).cloned().ok_or_else(|| {
                        self.runtime_err(line, "KM404", format!("Undefined variable '{}'.", name))
                    })?;
                    self.stack.push(val);
                }
                OpCode::StoreGlobal(idx) => {
                    let name = const_name(&consts[idx as usize]).to_string();
                    let val = self.pop_val(line)?;
                    self.globals.insert(name, val);
                }
                OpCode::LoadLocal(slot) => {
                    self.stack.push(locals[slot as usize].clone());
                }
                OpCode::StoreLocal(slot) => {
                    let val = self.pop_val(line)?;
                    locals[slot as usize] = val;
                }
                OpCode::BuildList(count) => {
                    let start = self.stack.len().saturating_sub(count as usize);
                    let items: Vec<Value> = self.stack.drain(start..).collect();
                    self.stack.push(Value::List(Rc::new(RefCell::new(items))));
                }
                OpCode::BuildMap(count) => {
                    let needed = (count as usize) * 2;
                    let start = self.stack.len().saturating_sub(needed);
                    let flat: Vec<Value> = self.stack.drain(start..).collect();
                    let mut map = KumoMap::default();
                    let mut iter = flat.into_iter();
                    while let (Some(k_val), Some(v_val)) = (iter.next(), iter.next()) {
                        let key = match k_val {
                            Value::Str(s) => s,
                            other => {
                                return Err(self.runtime_err(
                                    line,
                                    "KM407",
                                    format!("Map keys must be text, got '{}'.", other.type_name()),
                                ));
                            }
                        };
                        map.insert(key, v_val);
                    }
                    self.stack.push(Value::Map(Rc::new(RefCell::new(map))));
                }
                OpCode::Concat(count) => {
                    let start = self.stack.len().saturating_sub(count as usize);
                    let parts: Vec<Value> = self.stack.drain(start..).collect();
                    let mut out = String::new();
                    for part in parts {
                        out.push_str(&format!("{}", part));
                    }
                    self.stack.push(Value::Str(out));
                }
                OpCode::IndexGet => {
                    let idx_val = self.pop_val(line)?;
                    let target = self.pop_val(line)?;
                    let item = self.index_get(&target, &idx_val, line)?;
                    self.stack.push(item);
                }
                OpCode::IndexSet => {
                    let value = self.pop_val(line)?;
                    let idx_val = self.pop_val(line)?;
                    let target = self.pop_val(line)?;
                    self.index_set(&target, &idx_val, value, line)?;
                }
                OpCode::IterNext {
                    iter_slot,
                    idx_slot,
                    jump_if_done,
                } => {
                    let idx_val = match locals[idx_slot as usize] {
                        Value::Int(n) if n >= 0 => n as usize,
                        _ => {
                            return Err(self.runtime_err(line, "KM405", "Invalid iterator index."))
                        }
                    };
                    let next_item = match &locals[iter_slot as usize] {
                        Value::List(list) => list.borrow().get(idx_val).cloned(),
                        Value::Map(map) => map
                            .borrow()
                            .entries
                            .get(idx_val)
                            .map(|(k, _)| Value::Str(k.clone())),
                        Value::Str(s) => s.chars().nth(idx_val).map(|c| Value::Str(c.to_string())),
                        other => {
                            return Err(self.runtime_err(
                                line,
                                "KM405",
                                format!("Value of type '{}' is not iterable.", other.type_name()),
                            ));
                        }
                    };
                    match next_item {
                        Some(item) => {
                            locals[idx_slot as usize] = Value::Int((idx_val + 1) as i64);
                            self.stack.push(item);
                        }
                        None => {
                            ip = jump_if_done;
                        }
                    }
                }
                OpCode::Add => {
                    let b = self.pop_val(line)?;
                    let a = self.pop_val(line)?;
                    let res = self.eval_add(a, b, line)?;
                    self.stack.push(res);
                }
                OpCode::Sub => {
                    let b = self.pop_val(line)?;
                    let a = self.pop_val(line)?;
                    let res = self.eval_num_bin(a, b, line, NumOp::Sub)?;
                    self.stack.push(res);
                }
                OpCode::Mul => {
                    let b = self.pop_val(line)?;
                    let a = self.pop_val(line)?;
                    let res = self.eval_mul(a, b, line)?;
                    self.stack.push(res);
                }
                OpCode::Div => {
                    let b = self.pop_val(line)?;
                    let a = self.pop_val(line)?;
                    let res = self.eval_div(a, b, line)?;
                    self.stack.push(res);
                }
                OpCode::FloorDiv => {
                    let b = self.pop_val(line)?;
                    let a = self.pop_val(line)?;
                    let res = self.eval_num_bin(a, b, line, NumOp::FloorDiv)?;
                    self.stack.push(res);
                }
                OpCode::Mod => {
                    let b = self.pop_val(line)?;
                    let a = self.pop_val(line)?;
                    let res = self.eval_num_bin(a, b, line, NumOp::Mod)?;
                    self.stack.push(res);
                }
                OpCode::Neg => {
                    let v = self.pop_val(line)?;
                    match v {
                        Value::Int(n) => {
                            let res = n.checked_neg().ok_or_else(|| {
                                self.runtime_err(line, "KM406", "Integer negation overflow.")
                            })?;
                            self.stack.push(Value::Int(res));
                        }
                        Value::Float(f) => self.stack.push(Value::Float(-f)),
                        other => {
                            return Err(self.runtime_err(
                                line,
                                "KM407",
                                format!("Cannot negate value of type '{}'.", other.type_name()),
                            ));
                        }
                    }
                }
                OpCode::Not => {
                    let v = self.pop_val(line)?;
                    self.stack.push(Value::Bool(!v.is_truthy()));
                }
                OpCode::Eq => {
                    let b = self.pop_val(line)?;
                    let a = self.pop_val(line)?;
                    self.stack.push(Value::Bool(a == b));
                }
                OpCode::Ne => {
                    let b = self.pop_val(line)?;
                    let a = self.pop_val(line)?;
                    self.stack.push(Value::Bool(a != b));
                }
                OpCode::Lt | OpCode::Le | OpCode::Gt | OpCode::Ge => {
                    let b = self.pop_val(line)?;
                    let a = self.pop_val(line)?;
                    let res = self.eval_ord(&a, &b, op, line)?;
                    self.stack.push(Value::Bool(res));
                }
                OpCode::Jump(dst) => ip = dst,
                OpCode::JumpIfFalse(dst) => {
                    let v = self.pop_val(line)?;
                    if !v.is_truthy() {
                        ip = dst;
                    }
                }
                OpCode::JumpIfFalseKeep(dst) => {
                    let v = self.stack.last().ok_or_else(|| {
                        self.runtime_err(line, "KM499", "Stack underflow on logical branch.")
                    })?;
                    if !v.is_truthy() {
                        ip = dst;
                    }
                }
                OpCode::JumpIfTrueKeep(dst) => {
                    let v = self.stack.last().ok_or_else(|| {
                        self.runtime_err(line, "KM499", "Stack underflow on logical branch.")
                    })?;
                    if v.is_truthy() {
                        ip = dst;
                    }
                }
                OpCode::Pop => {
                    self.pop_val(line)?;
                }
                OpCode::Call(argc) => {
                    let n = argc as usize;
                    if self.stack.len() < n + 1 {
                        return Err(self.runtime_err(
                            line,
                            "KM499",
                            "Stack underflow during call.",
                        ));
                    }
                    let arg_start = self.stack.len() - n;
                    let call_args: Vec<Value> = self.stack.drain(arg_start..).collect();
                    let callee = self.pop_val(line)?;
                    let ret = match callee {
                        Value::Function(f) => self.call_function(f, &call_args, line)?,
                        Value::Builtin(name) => self.call_builtin(name, &call_args, line)?,
                        Value::TypeTag(tag) => self.call_type_cast(tag, &call_args, line)?,
                        other => {
                            return Err(self.runtime_err(
                                line,
                                "KM408",
                                format!("Value of type '{}' is not callable.", other.type_name()),
                            ));
                        }
                    };
                    self.stack.push(ret);
                }
                OpCode::Return => {
                    return self.pop_val(line);
                }
            }
        }

        Ok(Value::None)
    }

    fn pop_val(&mut self, line: usize) -> Result<Value, KumoError> {
        self.stack
            .pop()
            .ok_or_else(|| self.runtime_err(line, "KM499", "VM stack underflow."))
    }

    fn index_get(&self, target: &Value, index: &Value, line: usize) -> Result<Value, KumoError> {
        if let Value::Map(map) = target {
            let key = match index {
                Value::Str(s) => s.as_str(),
                other => {
                    return Err(self.runtime_err(
                        line,
                        "KM407",
                        format!("Map key must be text, got '{}'.", other.type_name()),
                    ));
                }
            };
            return map.borrow().get(key).cloned().ok_or_else(|| {
                self.runtime_err(line, "KM409", format!("Key '{}' not found in map.", key))
            });
        }
        let raw_idx = match index {
            Value::Int(i) => *i,
            other => {
                return Err(self.runtime_err(
                    line,
                    "KM407",
                    format!("Index must be int, got '{}'.", other.type_name()),
                ));
            }
        };
        match target {
            Value::List(list) => {
                let items = list.borrow();
                let resolved = resolve_index(raw_idx, items.len()).ok_or_else(|| {
                    self.runtime_err(
                        line,
                        "KM409",
                        format!("List index {} out of range.", raw_idx),
                    )
                })?;
                Ok(items[resolved].clone())
            }
            Value::Str(s) => {
                let chars: Vec<char> = s.chars().collect();
                let resolved = resolve_index(raw_idx, chars.len()).ok_or_else(|| {
                    self.runtime_err(
                        line,
                        "KM409",
                        format!("String index {} out of range.", raw_idx),
                    )
                })?;
                Ok(Value::Str(chars[resolved].to_string()))
            }
            other => Err(self.runtime_err(
                line,
                "KM407",
                format!("Type '{}' does not support indexing.", other.type_name()),
            )),
        }
    }

    fn index_set(
        &self,
        target: &Value,
        index: &Value,
        val: Value,
        line: usize,
    ) -> Result<(), KumoError> {
        if let Value::Map(map) = target {
            let key = match index {
                Value::Str(s) => s.clone(),
                other => {
                    return Err(self.runtime_err(
                        line,
                        "KM407",
                        format!("Map key must be text, got '{}'.", other.type_name()),
                    ));
                }
            };
            map.borrow_mut().insert(key, val);
            return Ok(());
        }
        let raw_idx = match index {
            Value::Int(i) => *i,
            other => {
                return Err(self.runtime_err(
                    line,
                    "KM407",
                    format!("Index must be int, got '{}'.", other.type_name()),
                ));
            }
        };
        match target {
            Value::List(list) => {
                let mut items = list.borrow_mut();
                let resolved = resolve_index(raw_idx, items.len()).ok_or_else(|| {
                    self.runtime_err(
                        line,
                        "KM409",
                        format!("List index {} out of range.", raw_idx),
                    )
                })?;
                items[resolved] = val;
                Ok(())
            }
            other => Err(self.runtime_err(
                line,
                "KM407",
                format!(
                    "Type '{}' does not support item assignment.",
                    other.type_name()
                ),
            )),
        }
    }

    fn eval_add(&self, a: Value, b: Value, line: usize) -> Result<Value, KumoError> {
        match (a, b) {
            (Value::Int(x), Value::Int(y)) => x
                .checked_add(y)
                .map(Value::Int)
                .ok_or_else(|| self.runtime_err(line, "KM406", "Integer addition overflow.")),
            (Value::Float(x), Value::Float(y)) => Ok(Value::Float(x + y)),
            (Value::Int(x), Value::Float(y)) => Ok(Value::Float(x as f64 + y)),
            (Value::Float(x), Value::Int(y)) => Ok(Value::Float(x + y as f64)),
            (Value::Str(x), Value::Str(y)) => Ok(Value::Str(x + &y)),
            (Value::List(x), Value::List(y)) => {
                let mut out = x.borrow().clone();
                out.extend(y.borrow().iter().cloned());
                Ok(Value::List(Rc::new(RefCell::new(out))))
            }
            (left, right) => Err(self.runtime_err(
                line,
                "KM407",
                format!(
                    "Unsupported '+' operands: '{}' and '{}'.",
                    left.type_name(),
                    right.type_name()
                ),
            )),
        }
    }

    fn eval_mul(&self, a: Value, b: Value, line: usize) -> Result<Value, KumoError> {
        match (a, b) {
            (Value::Int(x), Value::Int(y)) => x
                .checked_mul(y)
                .map(Value::Int)
                .ok_or_else(|| self.runtime_err(line, "KM406", "Integer multiplication overflow.")),
            (Value::Float(x), Value::Float(y)) => Ok(Value::Float(x * y)),
            (Value::Int(x), Value::Float(y)) => Ok(Value::Float(x as f64 * y)),
            (Value::Float(x), Value::Int(y)) => Ok(Value::Float(x * y as f64)),
            (Value::Str(s), Value::Int(n)) | (Value::Int(n), Value::Str(s)) => {
                Ok(Value::Str(s.repeat(n.max(0) as usize)))
            }
            (left, right) => Err(self.runtime_err(
                line,
                "KM407",
                format!(
                    "Unsupported '*' operands: '{}' and '{}'.",
                    left.type_name(),
                    right.type_name()
                ),
            )),
        }
    }

    fn eval_div(&self, a: Value, b: Value, line: usize) -> Result<Value, KumoError> {
        let (xf, yf) = match (a, b) {
            (Value::Int(x), Value::Int(y)) => (x as f64, y as f64),
            (Value::Float(x), Value::Float(y)) => (x, y),
            (Value::Int(x), Value::Float(y)) => (x as f64, y),
            (Value::Float(x), Value::Int(y)) => (x, y as f64),
            (left, right) => {
                return Err(self.runtime_err(
                    line,
                    "KM407",
                    format!(
                        "Unsupported '/' operands: '{}' and '{}'.",
                        left.type_name(),
                        right.type_name()
                    ),
                ));
            }
        };
        if yf == 0.0 {
            return Err(self.runtime_err(line, "KM410", "Division by zero."));
        }
        Ok(Value::Float(xf / yf))
    }

    fn eval_num_bin(&self, a: Value, b: Value, line: usize, op: NumOp) -> Result<Value, KumoError> {
        match (a, b) {
            (Value::Int(x), Value::Int(y)) => match op {
                NumOp::Sub => x.checked_sub(y).map(Value::Int).ok_or_else(|| {
                    self.runtime_err(line, "KM406", "Integer subtraction overflow.")
                }),
                NumOp::FloorDiv => {
                    if y == 0 {
                        return Err(self.runtime_err(line, "KM410", "Division by zero."));
                    }
                    x.checked_div_euclid(y).map(Value::Int).ok_or_else(|| {
                        self.runtime_err(line, "KM406", "Integer division overflow.")
                    })
                }
                NumOp::Mod => {
                    if y == 0 {
                        return Err(self.runtime_err(line, "KM410", "Modulo by zero."));
                    }
                    x.checked_rem(y)
                        .map(Value::Int)
                        .ok_or_else(|| self.runtime_err(line, "KM406", "Integer modulo overflow."))
                }
            },
            (left, right) => {
                let (xf, yf) = match (left, right) {
                    (Value::Float(x), Value::Float(y)) => (x, y),
                    (Value::Int(x), Value::Float(y)) => (x as f64, y),
                    (Value::Float(x), Value::Int(y)) => (x, y as f64),
                    (l, r) => {
                        return Err(self.runtime_err(
                            line,
                            "KM407",
                            format!(
                                "Unsupported numeric operands: '{}' and '{}'.",
                                l.type_name(),
                                r.type_name()
                            ),
                        ));
                    }
                };
                match op {
                    NumOp::Sub => Ok(Value::Float(xf - yf)),
                    NumOp::FloorDiv => {
                        if yf == 0.0 {
                            return Err(self.runtime_err(line, "KM410", "Division by zero."));
                        }
                        Ok(Value::Float((xf / yf).floor()))
                    }
                    NumOp::Mod => {
                        if yf == 0.0 {
                            return Err(self.runtime_err(line, "KM410", "Modulo by zero."));
                        }
                        Ok(Value::Float(xf % yf))
                    }
                }
            }
        }
    }

    fn eval_ord(&self, a: &Value, b: &Value, op: OpCode, line: usize) -> Result<bool, KumoError> {
        let ord = match (a, b) {
            (Value::Int(x), Value::Int(y)) => x.cmp(y),
            (Value::Float(x), Value::Float(y)) => x.partial_cmp(y).ok_or_else(|| {
                self.runtime_err(line, "KM407", "Cannot compare NaN floating-point values.")
            })?,
            (Value::Int(x), Value::Float(y)) => (*x as f64).partial_cmp(y).ok_or_else(|| {
                self.runtime_err(line, "KM407", "Cannot compare NaN floating-point values.")
            })?,
            (Value::Float(x), Value::Int(y)) => x.partial_cmp(&(*y as f64)).ok_or_else(|| {
                self.runtime_err(line, "KM407", "Cannot compare NaN floating-point values.")
            })?,
            (Value::Str(x), Value::Str(y)) => x.cmp(y),
            (left, right) => {
                return Err(self.runtime_err(
                    line,
                    "KM407",
                    format!(
                        "Cannot compare '{}' and '{}'.",
                        left.type_name(),
                        right.type_name()
                    ),
                ));
            }
        };
        Ok(match op {
            OpCode::Lt => ord.is_lt(),
            OpCode::Le => ord.is_le(),
            OpCode::Gt => ord.is_gt(),
            OpCode::Ge => ord.is_ge(),
            _ => unreachable!(),
        })
    }

    fn call_builtin(
        &mut self,
        name: &str,
        args: &[Value],
        line: usize,
    ) -> Result<Value, KumoError> {
        match name {
            "print" => {
                for (i, arg) in args.iter().enumerate() {
                    if i > 0 {
                        let _ = write!(self.io.stdout, " ");
                    }
                    let _ = write!(self.io.stdout, "{}", arg);
                }
                let _ = writeln!(self.io.stdout);
                let _ = self.io.stdout.flush();
                Ok(Value::None)
            }
            "input" => self.builtin_input(args, line),
            "len" => {
                if args.len() != 1 {
                    return Err(self.runtime_err(line, "KM403", "'len' takes exactly 1 argument."));
                }
                match &args[0] {
                    Value::List(l) => Ok(Value::Int(l.borrow().len() as i64)),
                    Value::Map(m) => Ok(Value::Int(m.borrow().len() as i64)),
                    Value::Str(s) => Ok(Value::Int(s.chars().count() as i64)),
                    other => Err(self.runtime_err(
                        line,
                        "KM407",
                        format!("Object of type '{}' has no length.", other.type_name()),
                    )),
                }
            }
            "type" => {
                if args.len() != 1 {
                    return Err(self.runtime_err(
                        line,
                        "KM403",
                        "'type' takes exactly 1 argument.",
                    ));
                }
                Ok(Value::Str(args[0].type_name().to_string()))
            }
            "range" => {
                let (start, end, step) = match args.len() {
                    1 => (0i64, as_int(&args[0], line, self.block_index)?, 1i64),
                    2 => (
                        as_int(&args[0], line, self.block_index)?,
                        as_int(&args[1], line, self.block_index)?,
                        1i64,
                    ),
                    3 => (
                        as_int(&args[0], line, self.block_index)?,
                        as_int(&args[1], line, self.block_index)?,
                        as_int(&args[2], line, self.block_index)?,
                    ),
                    _ => {
                        return Err(self.runtime_err(
                            line,
                            "KM403",
                            "'range' takes 1 to 3 integer arguments.",
                        ));
                    }
                };
                if step == 0 {
                    return Err(self.runtime_err(line, "KM410", "'range' step cannot be zero."));
                }
                let mut out = Vec::new();
                let mut cur = start;
                while (step > 0 && cur < end) || (step < 0 && cur > end) {
                    out.push(Value::Int(cur));
                    if out.len() > 1_000_000 {
                        return Err(self.runtime_err(
                            line,
                            "KM411",
                            "'range' exceeded 1,000,000 item safety cap.",
                        ));
                    }
                    cur += step;
                }
                Ok(Value::List(Rc::new(RefCell::new(out))))
            }
            "append" => {
                if args.len() != 2 {
                    return Err(self.runtime_err(line, "KM403", "'append' takes (list, item)."));
                }
                match &args[0] {
                    Value::List(list) => {
                        list.borrow_mut().push(args[1].clone());
                        Ok(Value::None)
                    }
                    other => Err(self.runtime_err(
                        line,
                        "KM407",
                        format!(
                            "First argument to 'append' must be list, got '{}'.",
                            other.type_name()
                        ),
                    )),
                }
            }
            "pop" => {
                if args.is_empty() || args.len() > 2 {
                    return Err(self.runtime_err(
                        line,
                        "KM403",
                        "'pop' takes (list[, index]) or (map, key).",
                    ));
                }
                match &args[0] {
                    Value::List(list) => {
                        let mut items = list.borrow_mut();
                        if args.len() == 1 {
                            items.pop().ok_or_else(|| {
                                self.runtime_err(line, "KM409", "Cannot pop from empty list.")
                            })
                        } else {
                            let raw_idx = as_int(&args[1], line, self.block_index)?;
                            let resolved =
                                resolve_index(raw_idx, items.len()).ok_or_else(|| {
                                    self.runtime_err(
                                        line,
                                        "KM409",
                                        format!("List index {} out of range.", raw_idx),
                                    )
                                })?;
                            Ok(items.remove(resolved))
                        }
                    }
                    Value::Map(map) => {
                        let key = match args.get(1) {
                            Some(Value::Str(s)) => s.as_str(),
                            _ => {
                                return Err(self.runtime_err(
                                    line,
                                    "KM403",
                                    "'pop(map, key)' requires a text key.",
                                ));
                            }
                        };
                        map.borrow_mut().remove(key).ok_or_else(|| {
                            self.runtime_err(
                                line,
                                "KM409",
                                format!("Key '{}' not found in map.", key),
                            )
                        })
                    }
                    other => Err(self.runtime_err(
                        line,
                        "KM407",
                        format!("Cannot pop from '{}'.", other.type_name()),
                    )),
                }
            }
            "keys" => {
                if args.len() != 1 {
                    return Err(self.runtime_err(
                        line,
                        "KM403",
                        "'keys' takes exactly 1 map argument.",
                    ));
                }
                match &args[0] {
                    Value::Map(map) => {
                        let out = map
                            .borrow()
                            .entries
                            .iter()
                            .map(|(k, _)| Value::Str(k.clone()))
                            .collect();
                        Ok(Value::List(Rc::new(RefCell::new(out))))
                    }
                    other => Err(self.runtime_err(
                        line,
                        "KM407",
                        format!("'keys' requires map, got '{}'.", other.type_name()),
                    )),
                }
            }
            "contains" => {
                if args.len() != 2 {
                    return Err(self.runtime_err(
                        line,
                        "KM403",
                        "'contains' takes (container, item).",
                    ));
                }
                match &args[0] {
                    Value::Map(map) => match &args[1] {
                        Value::Str(k) => Ok(Value::Bool(map.borrow().contains_key(k))),
                        other => Err(self.runtime_err(
                            line,
                            "KM407",
                            format!("Map key must be text, got '{}'.", other.type_name()),
                        )),
                    },
                    Value::List(list) => {
                        Ok(Value::Bool(list.borrow().iter().any(|x| x == &args[1])))
                    }
                    Value::Str(s) => match &args[1] {
                        Value::Str(sub) => Ok(Value::Bool(s.contains(sub.as_str()))),
                        other => Err(self.runtime_err(
                            line,
                            "KM407",
                            format!(
                                "Substring check requires text, got '{}'.",
                                other.type_name()
                            ),
                        )),
                    },
                    other => Err(self.runtime_err(
                        line,
                        "KM407",
                        format!("'contains' does not support '{}'.", other.type_name()),
                    )),
                }
            }
            "trim" | "upper" | "lower" => {
                if args.len() != 1 {
                    return Err(self.runtime_err(
                        line,
                        "KM403",
                        format!("'{}' takes exactly 1 text argument.", name),
                    ));
                }
                match &args[0] {
                    Value::Str(s) => {
                        let out = match name {
                            "trim" => s.trim().to_string(),
                            "upper" => s.to_uppercase(),
                            "lower" => s.to_lowercase(),
                            _ => unreachable!(),
                        };
                        Ok(Value::Str(out))
                    }
                    other => Err(self.runtime_err(
                        line,
                        "KM407",
                        format!("'{}' requires text, got '{}'.", name, other.type_name()),
                    )),
                }
            }
            "split" => {
                if args.is_empty() || args.len() > 2 {
                    return Err(self.runtime_err(
                        line,
                        "KM403",
                        "'split' takes (text[, separator]).",
                    ));
                }
                let s = match &args[0] {
                    Value::Str(s) => s,
                    other => {
                        return Err(self.runtime_err(
                            line,
                            "KM407",
                            format!("'split' requires text, got '{}'.", other.type_name()),
                        ));
                    }
                };
                let parts: Vec<Value> = if args.len() == 1 {
                    s.split_whitespace()
                        .map(|p| Value::Str(p.to_string()))
                        .collect()
                } else {
                    let sep = match &args[1] {
                        Value::Str(sep) => sep,
                        other => {
                            return Err(self.runtime_err(
                                line,
                                "KM407",
                                format!(
                                    "'split' separator must be text, got '{}'.",
                                    other.type_name()
                                ),
                            ));
                        }
                    };
                    if sep.is_empty() {
                        s.chars().map(|c| Value::Str(c.to_string())).collect()
                    } else {
                        s.split(sep.as_str())
                            .map(|p| Value::Str(p.to_string()))
                            .collect()
                    }
                };
                Ok(Value::List(Rc::new(RefCell::new(parts))))
            }
            "join" => {
                if args.len() != 2 {
                    return Err(self.runtime_err(line, "KM403", "'join' takes (list, separator)."));
                }
                let list = match &args[0] {
                    Value::List(l) => l,
                    other => {
                        return Err(self.runtime_err(
                            line,
                            "KM407",
                            format!(
                                "First argument to 'join' must be list, got '{}'.",
                                other.type_name()
                            ),
                        ));
                    }
                };
                let sep = match &args[1] {
                    Value::Str(s) => s,
                    other => {
                        return Err(self.runtime_err(
                            line,
                            "KM407",
                            format!(
                                "'join' separator must be text, got '{}'.",
                                other.type_name()
                            ),
                        ));
                    }
                };
                let rendered: Vec<String> =
                    list.borrow().iter().map(|v| format!("{}", v)).collect();
                Ok(Value::Str(rendered.join(sep)))
            }
            "abs" => {
                if args.len() != 1 {
                    return Err(self.runtime_err(line, "KM403", "'abs' takes exactly 1 argument."));
                }
                match &args[0] {
                    Value::Int(n) => Ok(Value::Int(n.abs())),
                    Value::Float(f) => Ok(Value::Float(f.abs())),
                    other => Err(self.runtime_err(
                        line,
                        "KM407",
                        format!("'abs' requires number, got '{}'.", other.type_name()),
                    )),
                }
            }
            "min" | "max" => {
                if args.is_empty() {
                    return Err(self.runtime_err(
                        line,
                        "KM403",
                        format!("'{}' requires at least 1 argument.", name),
                    ));
                }
                let want_gt = name == "max";
                let mut best = args[0].clone();
                for item in &args[1..] {
                    let cmp_op = if want_gt { OpCode::Gt } else { OpCode::Lt };
                    if self.eval_ord(item, &best, cmp_op, line)? {
                        best = item.clone();
                    }
                }
                Ok(best)
            }
            _ => Err(self.runtime_err(line, "KM404", format!("Unknown builtin '{}'.", name))),
        }
    }

    fn call_type_cast(&self, tag: &str, args: &[Value], line: usize) -> Result<Value, KumoError> {
        if args.len() != 1 {
            return Err(self.runtime_err(
                line,
                "KM403",
                format!("'{}' conversion takes exactly 1 argument.", tag),
            ));
        }
        let v = &args[0];
        match tag {
            "text" => Ok(Value::Str(format!("{}", v))),
            "bool" => Ok(Value::Bool(v.is_truthy())),
            "int" => match v {
                Value::Int(n) => Ok(Value::Int(*n)),
                Value::Float(f) => Ok(Value::Int(*f as i64)),
                Value::Bool(b) => Ok(Value::Int(if *b { 1 } else { 0 })),
                Value::Str(s) => s.trim().parse::<i64>().map(Value::Int).map_err(|_| {
                    self.runtime_err(line, "KM402", format!("Cannot parse '{}' as int.", s))
                }),
                other => Err(self.runtime_err(
                    line,
                    "KM407",
                    format!("Cannot convert '{}' to int.", other.type_name()),
                )),
            },
            "float" | "number" => match v {
                Value::Int(n) => Ok(if tag == "number" {
                    Value::Int(*n)
                } else {
                    Value::Float(*n as f64)
                }),
                Value::Float(f) => Ok(Value::Float(*f)),
                Value::Str(s) => {
                    let trimmed = s.trim();
                    if tag == "number" {
                        if let Some(num) = parse_number_value(trimmed) {
                            return Ok(num);
                        }
                    } else if let Ok(f) = trimmed.parse::<f64>() {
                        if f.is_finite() {
                            return Ok(Value::Float(f));
                        }
                    }
                    Err(self.runtime_err(
                        line,
                        "KM402",
                        format!("Cannot parse '{}' as {}.", s, tag),
                    ))
                }
                other => Err(self.runtime_err(
                    line,
                    "KM407",
                    format!("Cannot convert '{}' to {}.", other.type_name(), tag),
                )),
            },
            _ => Err(self.runtime_err(line, "KM408", format!("Type '{}' is not callable.", tag))),
        }
    }

    fn builtin_input(&mut self, args: &[Value], line: usize) -> Result<Value, KumoError> {
        let mut allow_text = args.is_empty();
        let mut allow_int = false;
        let mut allow_float = false;
        let mut prompt: Option<String> = None;

        for arg in args {
            match arg {
                Value::TypeTag("text") => allow_text = true,
                Value::TypeTag("number") => {
                    allow_int = true;
                    allow_float = true;
                }
                Value::TypeTag("int") => allow_int = true,
                Value::TypeTag("float") => allow_float = true,
                Value::Str(p) if prompt.is_none() => prompt = Some(p.clone()),
                other => {
                    return Err(self.runtime_err(
                        line,
                        "KM402",
                        format!(
                            "Unsupported argument '{}' to input(); expected text, number, int, float, or prompt string.",
                            other
                        ),
                    ));
                }
            }
        }

        if let Some(ref p) = prompt {
            let _ = write!(self.io.stdout, "{}", p);
            let _ = self.io.stdout.flush();
        }

        loop {
            let _ = self.io.stdout.flush();
            let mut raw = String::new();
            let n = self.io.stdin.read_line(&mut raw).map_err(|e| {
                self.runtime_err(line, "KM401", format!("Failed reading input: {}", e))
            })?;
            if n == 0 {
                return Err(self.runtime_err(
                    line,
                    "KM401",
                    "Unexpected end of input while waiting for input().",
                ));
            }
            let cleaned = raw.trim_end_matches(&['\r', '\n'][..]).to_string();
            let trimmed = cleaned.trim();

            if allow_int || allow_float {
                if let Some(num) = parse_matching_number(trimmed, allow_int, allow_float) {
                    return Ok(num);
                }
                if allow_text {
                    return Ok(Value::Str(cleaned));
                }
                if self.io.interactive {
                    let _ = writeln!(self.io.stdout, "[kumo] 請輸入有效的數字：");
                    let _ = self.io.stdout.flush();
                    continue;
                }
                return Err(self.runtime_err(
                    line,
                    "KM402",
                    format!("Expected numeric input, got '{}'.", trimmed),
                ));
            }

            return Ok(Value::Str(cleaned));
        }
    }
}

#[derive(Clone, Copy)]
enum NumOp {
    Sub,
    FloorDiv,
    Mod,
}

fn const_to_value(c: &ConstValue) -> Value {
    match c {
        ConstValue::Int(n) => Value::Int(*n),
        ConstValue::Float(f) => Value::Float(*f),
        ConstValue::Bool(b) => Value::Bool(*b),
        ConstValue::Str(s) => Value::Str(s.clone()),
        ConstValue::None => Value::None,
        ConstValue::Function(f) => Value::Function(Rc::new(f.clone())),
    }
}

fn const_name(c: &ConstValue) -> &str {
    match c {
        ConstValue::Str(s) => s.as_str(),
        _ => "",
    }
}

fn resolve_index(raw: i64, len: usize) -> Option<usize> {
    if raw >= 0 {
        let u = raw as usize;
        (u < len).then_some(u)
    } else {
        let abs = (-raw) as usize;
        len.checked_sub(abs)
    }
}

fn as_int(v: &Value, line: usize, block_index: usize) -> Result<i64, KumoError> {
    match v {
        Value::Int(n) => Ok(*n),
        other => Err(KumoError::new(
            "KM407",
            ErrorStage::Runtime,
            Some(block_index),
            line,
            1,
            format!("Expected int, got '{}'.", other.type_name()),
        )),
    }
}

fn parse_number_value(trimmed: &str) -> Option<Value> {
    parse_matching_number(trimmed, true, true)
}

fn parse_matching_number(trimmed: &str, allow_int: bool, allow_float: bool) -> Option<Value> {
    if trimmed.is_empty() {
        return None;
    }
    if allow_int {
        if let Ok(n) = trimmed.parse::<i64>() {
            return Some(Value::Int(n));
        }
    }
    if allow_float {
        if let Ok(f) = trimmed.parse::<f64>() {
            if f.is_finite() {
                return Some(Value::Float(f));
            }
        }
    }
    None
}
