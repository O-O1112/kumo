use std::fmt;

#[derive(Debug, Clone, PartialEq)]
pub enum ConstValue {
    Int(i64),
    Float(f64),
    Bool(bool),
    Str(String),
    None,
    Function(CompiledFunction),
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum OpCode {
    Const(u16),
    LoadGlobal(u16),
    StoreGlobal(u16),
    LoadLocal(u16),
    StoreLocal(u16),
    BuildList(u16),
    BuildMap(u16),
    Concat(u16),
    IndexGet,
    IndexSet,
    IterNext {
        iter_slot: u16,
        idx_slot: u16,
        jump_if_done: usize,
    },
    Add,
    Sub,
    Mul,
    Div,
    FloorDiv,
    Mod,
    Neg,
    Not,
    Eq,
    Ne,
    Lt,
    Le,
    Gt,
    Ge,
    Jump(usize),
    JumpIfFalse(usize),
    JumpIfFalseKeep(usize),
    JumpIfTrueKeep(usize),
    Pop,
    Call(u8),
    Return,
}

#[derive(Debug, Clone, PartialEq)]
pub struct Chunk {
    pub code: Vec<OpCode>,
    pub lines: Vec<usize>,
    pub constants: Vec<ConstValue>,
}

impl Default for Chunk {
    fn default() -> Self {
        Self::new()
    }
}

impl Chunk {
    pub fn new() -> Self {
        Self {
            code: Vec::new(),
            lines: Vec::new(),
            constants: Vec::new(),
        }
    }

    pub fn emit(&mut self, op: OpCode, line: usize) -> usize {
        let idx = self.code.len();
        self.code.push(op);
        self.lines.push(line);
        idx
    }

    pub fn add_const(&mut self, val: ConstValue) -> u16 {
        if let Some(pos) = self.constants.iter().position(|c| c == &val) {
            return pos as u16;
        }
        let idx = self.constants.len();
        self.constants.push(val);
        idx as u16
    }

    pub fn patch_jump(&mut self, offset: usize, target: usize) {
        match &mut self.code[offset] {
            OpCode::Jump(ref mut dst)
            | OpCode::JumpIfFalse(ref mut dst)
            | OpCode::JumpIfFalseKeep(ref mut dst)
            | OpCode::JumpIfTrueKeep(ref mut dst) => *dst = target,
            OpCode::IterNext {
                ref mut jump_if_done,
                ..
            } => *jump_if_done = target,
            _ => unreachable!("Attempted to patch non-jump opcode"),
        }
    }

    pub fn disassemble(&self, label: &str) -> String {
        let mut out = format!("== {} ==\n", label);
        for (ip, op) in self.code.iter().enumerate() {
            let line = self.lines.get(ip).copied().unwrap_or(0);
            out.push_str(&format!(
                "{:04}  line {:>4}  {}\n",
                ip,
                line,
                format_op(op, self)
            ));
        }
        for c in &self.constants {
            if let ConstValue::Function(f) = c {
                out.push('\n');
                out.push_str(&f.chunk.disassemble(&format!(
                    "fn {}({})",
                    f.name,
                    f.params.join(", ")
                )));
            }
        }
        out
    }
}

fn format_op(op: &OpCode, chunk: &Chunk) -> String {
    match op {
        OpCode::Const(idx) => {
            let repr = chunk
                .constants
                .get(*idx as usize)
                .map(|c| format!("{}", c))
                .unwrap_or_else(|| "?".to_string());
            format!("CONST {} ({})", idx, repr)
        }
        OpCode::LoadGlobal(idx) => format!("LOAD_GLOBAL {} ({})", idx, const_str(chunk, *idx)),
        OpCode::StoreGlobal(idx) => format!("STORE_GLOBAL {} ({})", idx, const_str(chunk, *idx)),
        OpCode::LoadLocal(slot) => format!("LOAD_LOCAL {}", slot),
        OpCode::StoreLocal(slot) => format!("STORE_LOCAL {}", slot),
        OpCode::BuildList(n) => format!("BUILD_LIST {}", n),
        OpCode::BuildMap(n) => format!("BUILD_MAP {}", n),
        OpCode::Concat(n) => format!("CONCAT {}", n),
        OpCode::IndexGet => "INDEX_GET".to_string(),
        OpCode::IndexSet => "INDEX_SET".to_string(),
        OpCode::IterNext {
            iter_slot,
            idx_slot,
            jump_if_done,
        } => format!(
            "ITER_NEXT iter={} idx={} -> {:04}",
            iter_slot, idx_slot, jump_if_done
        ),
        OpCode::Add => "ADD".to_string(),
        OpCode::Sub => "SUB".to_string(),
        OpCode::Mul => "MUL".to_string(),
        OpCode::Div => "DIV".to_string(),
        OpCode::FloorDiv => "FLOOR_DIV".to_string(),
        OpCode::Mod => "MOD".to_string(),
        OpCode::Neg => "NEG".to_string(),
        OpCode::Not => "NOT".to_string(),
        OpCode::Eq => "EQ".to_string(),
        OpCode::Ne => "NE".to_string(),
        OpCode::Lt => "LT".to_string(),
        OpCode::Le => "LE".to_string(),
        OpCode::Gt => "GT".to_string(),
        OpCode::Ge => "GE".to_string(),
        OpCode::Jump(dst) => format!("JUMP -> {:04}", dst),
        OpCode::JumpIfFalse(dst) => format!("JUMP_IF_FALSE -> {:04}", dst),
        OpCode::JumpIfFalseKeep(dst) => format!("JUMP_IF_FALSE_KEEP -> {:04}", dst),
        OpCode::JumpIfTrueKeep(dst) => format!("JUMP_IF_TRUE_KEEP -> {:04}", dst),
        OpCode::Pop => "POP".to_string(),
        OpCode::Call(argc) => format!("CALL {}", argc),
        OpCode::Return => "RETURN".to_string(),
    }
}

fn const_str(chunk: &Chunk, idx: u16) -> String {
    chunk
        .constants
        .get(idx as usize)
        .map(|c| format!("{}", c))
        .unwrap_or_else(|| "?".to_string())
}

impl fmt::Display for ConstValue {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            ConstValue::Int(n) => write!(f, "{}", n),
            ConstValue::Float(v) => write!(f, "{}", v),
            ConstValue::Bool(b) => write!(f, "{}", b),
            ConstValue::Str(s) => write!(f, "{:?}", s),
            ConstValue::None => write!(f, "none"),
            ConstValue::Function(func) => write!(f, "<fn {}>", func.name),
        }
    }
}

#[derive(Debug, Clone, PartialEq)]
pub struct CompiledFunction {
    pub name: String,
    pub params: Vec<String>,
    pub local_count: u16,
    pub chunk: Chunk,
}

#[derive(Debug, Clone)]
pub struct CompiledBlock {
    pub version: String,
    pub block_index: usize,
    pub start_line: usize,
    pub entry: CompiledFunction,
}
