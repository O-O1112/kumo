use std::collections::HashMap;

use crate::ast::{
    BinaryOp, Expr, ExprKind, FStringPart, KumoBlock, Program, Stmt, StmtKind, UnaryOp,
};
use crate::bytecode::{Chunk, CompiledBlock, CompiledFunction, ConstValue, OpCode};
use crate::error::{ErrorStage, KumoError};

pub fn compile(program: &Program) -> Result<Vec<CompiledBlock>, KumoError> {
    let mut compiled = Vec::with_capacity(program.blocks.len());
    for (idx, block) in program.blocks.iter().enumerate() {
        compiled.push(compile_block(block, idx)?);
    }
    Ok(compiled)
}

fn compile_block(block: &KumoBlock, block_index: usize) -> Result<CompiledBlock, KumoError> {
    let mut compiler = BlockCompiler::new(block_index, false);
    for stmt in &block.body {
        compiler.compile_stmt(stmt)?;
    }
    let none_idx = compiler.chunk.add_const(ConstValue::None);
    compiler
        .chunk
        .emit(OpCode::Const(none_idx), block.start_line);
    compiler.chunk.emit(OpCode::Return, block.start_line);

    Ok(CompiledBlock {
        version: block.version.clone(),
        block_index,
        start_line: block.start_line,
        entry: CompiledFunction {
            name: format!("<block #{}>", block_index + 1),
            params: Vec::new(),
            local_count: compiler.next_slot,
            chunk: compiler.chunk,
        },
    })
}

struct LoopContext {
    continue_target: usize,
    break_jumps: Vec<usize>,
}

struct BlockCompiler {
    block_index: usize,
    is_function: bool,
    chunk: Chunk,
    locals: HashMap<String, u16>,
    next_slot: u16,
    loops: Vec<LoopContext>,
}

impl BlockCompiler {
    fn new(block_index: usize, is_function: bool) -> Self {
        Self {
            block_index,
            is_function,
            chunk: Chunk::new(),
            locals: HashMap::new(),
            next_slot: 0,
            loops: Vec::new(),
        }
    }

    fn alloc_hidden_slot(&mut self) -> Result<u16, KumoError> {
        let slot = self.next_slot;
        self.next_slot = self.next_slot.checked_add(1).ok_or_else(|| {
            KumoError::new(
                "KM301",
                ErrorStage::Compiler,
                Some(self.block_index),
                1,
                1,
                "Too many local variables in a single scope.",
            )
        })?;
        Ok(slot)
    }

    fn get_or_alloc_local(&mut self, name: &str) -> Result<u16, KumoError> {
        if let Some(&slot) = self.locals.get(name) {
            return Ok(slot);
        }
        let slot = self.alloc_hidden_slot()?;
        self.locals.insert(name.to_string(), slot);
        Ok(slot)
    }

    fn store_var(&mut self, name: &str, line: usize) -> Result<(), KumoError> {
        if self.is_function {
            let slot = self.get_or_alloc_local(name)?;
            self.chunk.emit(OpCode::StoreLocal(slot), line);
        } else {
            let name_idx = self.chunk.add_const(ConstValue::Str(name.to_string()));
            self.chunk.emit(OpCode::StoreGlobal(name_idx), line);
        }
        Ok(())
    }

    fn load_var(&mut self, name: &str, line: usize) {
        if self.is_function {
            if let Some(&slot) = self.locals.get(name) {
                self.chunk.emit(OpCode::LoadLocal(slot), line);
                return;
            }
        }
        let name_idx = self.chunk.add_const(ConstValue::Str(name.to_string()));
        self.chunk.emit(OpCode::LoadGlobal(name_idx), line);
    }

    fn compile_stmt(&mut self, stmt: &Stmt) -> Result<(), KumoError> {
        let line = stmt.line;
        match &stmt.kind {
            StmtKind::Assign { name, value } => {
                self.compile_expr(value)?;
                self.store_var(name, line)?;
            }
            StmtKind::IndexAssign {
                target,
                index,
                value,
            } => {
                self.compile_expr(target)?;
                self.compile_expr(index)?;
                self.compile_expr(value)?;
                self.chunk.emit(OpCode::IndexSet, line);
            }
            StmtKind::CompoundAssign { name, op, value } => {
                self.load_var(name, line);
                self.compile_expr(value)?;
                self.emit_binary_op(*op, line);
                self.store_var(name, line)?;
            }
            StmtKind::Expr(expr) => {
                self.compile_expr(expr)?;
                self.chunk.emit(OpCode::Pop, line);
            }
            StmtKind::If {
                branches,
                else_body,
            } => {
                let mut end_jumps = Vec::new();
                for (cond, body) in branches {
                    self.compile_expr(cond)?;
                    let jf = self.chunk.emit(OpCode::JumpIfFalse(0), cond.line);
                    for s in body {
                        self.compile_stmt(s)?;
                    }
                    let j_end = self.chunk.emit(OpCode::Jump(0), line);
                    end_jumps.push(j_end);
                    let next_branch = self.chunk.code.len();
                    self.chunk.patch_jump(jf, next_branch);
                }
                if let Some(eb) = else_body {
                    for s in eb {
                        self.compile_stmt(s)?;
                    }
                }
                let end_ip = self.chunk.code.len();
                for j in end_jumps {
                    self.chunk.patch_jump(j, end_ip);
                }
            }
            StmtKind::While { cond, body } => {
                let loop_start = self.chunk.code.len();
                self.compile_expr(cond)?;
                let exit_jump = self.chunk.emit(OpCode::JumpIfFalse(0), cond.line);
                self.loops.push(LoopContext {
                    continue_target: loop_start,
                    break_jumps: Vec::new(),
                });
                for s in body {
                    self.compile_stmt(s)?;
                }
                self.chunk.emit(OpCode::Jump(loop_start), line);
                let loop_end = self.chunk.code.len();
                self.chunk.patch_jump(exit_jump, loop_end);
                if let Some(ctx) = self.loops.pop() {
                    for bj in ctx.break_jumps {
                        self.chunk.patch_jump(bj, loop_end);
                    }
                }
            }
            StmtKind::For { var, iter, body } => {
                let iter_slot = self.alloc_hidden_slot()?;
                let idx_slot = self.alloc_hidden_slot()?;

                self.compile_expr(iter)?;
                self.chunk.emit(OpCode::StoreLocal(iter_slot), line);
                let zero = self.chunk.add_const(ConstValue::Int(0));
                self.chunk.emit(OpCode::Const(zero), line);
                self.chunk.emit(OpCode::StoreLocal(idx_slot), line);

                let loop_start = self.chunk.code.len();
                let iter_jump = self.chunk.emit(
                    OpCode::IterNext {
                        iter_slot,
                        idx_slot,
                        jump_if_done: 0,
                    },
                    line,
                );
                self.store_var(var, line)?;

                self.loops.push(LoopContext {
                    continue_target: loop_start,
                    break_jumps: Vec::new(),
                });
                for s in body {
                    self.compile_stmt(s)?;
                }
                self.chunk.emit(OpCode::Jump(loop_start), line);
                let loop_end = self.chunk.code.len();
                self.chunk.patch_jump(iter_jump, loop_end);
                if let Some(ctx) = self.loops.pop() {
                    for bj in ctx.break_jumps {
                        self.chunk.patch_jump(bj, loop_end);
                    }
                }
            }
            StmtKind::Break => {
                let target = self.loops.last().ok_or_else(|| {
                    KumoError::new(
                        "KM302",
                        ErrorStage::Compiler,
                        Some(self.block_index),
                        line,
                        stmt.column,
                        "'break' can only be used inside a loop.",
                    )
                })?;
                let _ = target;
                let j = self.chunk.emit(OpCode::Jump(0), line);
                if let Some(ctx) = self.loops.last_mut() {
                    ctx.break_jumps.push(j);
                }
            }
            StmtKind::Continue => {
                let target = self
                    .loops
                    .last()
                    .map(|c| c.continue_target)
                    .ok_or_else(|| {
                        KumoError::new(
                            "KM302",
                            ErrorStage::Compiler,
                            Some(self.block_index),
                            line,
                            stmt.column,
                            "'continue' can only be used inside a loop.",
                        )
                    })?;
                self.chunk.emit(OpCode::Jump(target), line);
            }
            StmtKind::FnDef { name, params, body } => {
                if self.is_function {
                    return Err(KumoError::new(
                        "KM303",
                        ErrorStage::Compiler,
                        Some(self.block_index),
                        line,
                        stmt.column,
                        "Nested 'fn' definitions inside another function are not supported in v001.",
                    ));
                }
                let mut fn_compiler = BlockCompiler::new(self.block_index, true);
                for p in params {
                    fn_compiler.get_or_alloc_local(p)?;
                }
                for s in body {
                    fn_compiler.compile_stmt(s)?;
                }
                let none_idx = fn_compiler.chunk.add_const(ConstValue::None);
                fn_compiler.chunk.emit(OpCode::Const(none_idx), line);
                fn_compiler.chunk.emit(OpCode::Return, line);

                let compiled_fn = CompiledFunction {
                    name: name.clone(),
                    params: params.clone(),
                    local_count: fn_compiler.next_slot,
                    chunk: fn_compiler.chunk,
                };
                let fn_const = self.chunk.add_const(ConstValue::Function(compiled_fn));
                self.chunk.emit(OpCode::Const(fn_const), line);
                self.store_var(name, line)?;
            }
            StmtKind::Return(opt_expr) => {
                if !self.is_function {
                    return Err(KumoError::new(
                        "KM304",
                        ErrorStage::Compiler,
                        Some(self.block_index),
                        line,
                        stmt.column,
                        "'return' can only be used inside a 'fn' body.",
                    ));
                }
                if let Some(expr) = opt_expr {
                    self.compile_expr(expr)?;
                } else {
                    let none_idx = self.chunk.add_const(ConstValue::None);
                    self.chunk.emit(OpCode::Const(none_idx), line);
                }
                self.chunk.emit(OpCode::Return, line);
            }
        }
        Ok(())
    }

    fn compile_expr(&mut self, expr: &Expr) -> Result<(), KumoError> {
        let line = expr.line;
        match &expr.kind {
            ExprKind::Int(n) => {
                let idx = self.chunk.add_const(ConstValue::Int(*n));
                self.chunk.emit(OpCode::Const(idx), line);
            }
            ExprKind::Float(f) => {
                let idx = self.chunk.add_const(ConstValue::Float(*f));
                self.chunk.emit(OpCode::Const(idx), line);
            }
            ExprKind::Bool(b) => {
                let idx = self.chunk.add_const(ConstValue::Bool(*b));
                self.chunk.emit(OpCode::Const(idx), line);
            }
            ExprKind::Str(s) => {
                let idx = self.chunk.add_const(ConstValue::Str(s.clone()));
                self.chunk.emit(OpCode::Const(idx), line);
            }
            ExprKind::FString(parts) => {
                if parts.len() > u16::MAX as usize {
                    return Err(KumoError::new(
                        "KM305",
                        ErrorStage::Compiler,
                        Some(self.block_index),
                        line,
                        expr.column,
                        "f-string exceeds maximum interpolation parts.",
                    ));
                }
                for part in parts {
                    match part {
                        FStringPart::Literal(lit) => {
                            let idx = self.chunk.add_const(ConstValue::Str(lit.clone()));
                            self.chunk.emit(OpCode::Const(idx), line);
                        }
                        FStringPart::Expr(inner) => {
                            self.compile_expr(inner)?;
                        }
                    }
                }
                self.chunk.emit(OpCode::Concat(parts.len() as u16), line);
            }
            ExprKind::None => {
                let idx = self.chunk.add_const(ConstValue::None);
                self.chunk.emit(OpCode::Const(idx), line);
            }
            ExprKind::Var(name) => {
                self.load_var(name, line);
            }
            ExprKind::List(items) => {
                if items.len() > u16::MAX as usize {
                    return Err(KumoError::new(
                        "KM305",
                        ErrorStage::Compiler,
                        Some(self.block_index),
                        line,
                        expr.column,
                        "List literal exceeds maximum element count.",
                    ));
                }
                for item in items {
                    self.compile_expr(item)?;
                }
                self.chunk.emit(OpCode::BuildList(items.len() as u16), line);
            }
            ExprKind::Map(entries) => {
                if entries.len() > u16::MAX as usize {
                    return Err(KumoError::new(
                        "KM305",
                        ErrorStage::Compiler,
                        Some(self.block_index),
                        line,
                        expr.column,
                        "Map literal exceeds maximum entry count.",
                    ));
                }
                for (k, v) in entries {
                    self.compile_expr(k)?;
                    self.compile_expr(v)?;
                }
                self.chunk
                    .emit(OpCode::BuildMap(entries.len() as u16), line);
            }
            ExprKind::Index { target, index } => {
                self.compile_expr(target)?;
                self.compile_expr(index)?;
                self.chunk.emit(OpCode::IndexGet, line);
            }
            ExprKind::Unary { op, expr: inner } => {
                self.compile_expr(inner)?;
                match op {
                    UnaryOp::Neg => self.chunk.emit(OpCode::Neg, line),
                    UnaryOp::Not => self.chunk.emit(OpCode::Not, line),
                };
            }
            ExprKind::Binary { op, left, right } => match op {
                BinaryOp::And => {
                    self.compile_expr(left)?;
                    let jf = self.chunk.emit(OpCode::JumpIfFalseKeep(0), line);
                    self.chunk.emit(OpCode::Pop, line);
                    self.compile_expr(right)?;
                    let end = self.chunk.code.len();
                    self.chunk.patch_jump(jf, end);
                }
                BinaryOp::Or => {
                    self.compile_expr(left)?;
                    let jt = self.chunk.emit(OpCode::JumpIfTrueKeep(0), line);
                    self.chunk.emit(OpCode::Pop, line);
                    self.compile_expr(right)?;
                    let end = self.chunk.code.len();
                    self.chunk.patch_jump(jt, end);
                }
                _ => {
                    self.compile_expr(left)?;
                    self.compile_expr(right)?;
                    self.emit_binary_op(*op, line);
                }
            },
            ExprKind::Call { callee, args } => {
                if args.len() > u8::MAX as usize {
                    return Err(KumoError::new(
                        "KM306",
                        ErrorStage::Compiler,
                        Some(self.block_index),
                        line,
                        expr.column,
                        "Function call exceeds maximum 255 arguments.",
                    ));
                }
                self.compile_expr(callee)?;
                for arg in args {
                    self.compile_expr(arg)?;
                }
                self.chunk.emit(OpCode::Call(args.len() as u8), line);
            }
        }
        Ok(())
    }

    fn emit_binary_op(&mut self, op: BinaryOp, line: usize) {
        let code = match op {
            BinaryOp::Add => OpCode::Add,
            BinaryOp::Sub => OpCode::Sub,
            BinaryOp::Mul => OpCode::Mul,
            BinaryOp::Div => OpCode::Div,
            BinaryOp::FloorDiv => OpCode::FloorDiv,
            BinaryOp::Mod => OpCode::Mod,
            BinaryOp::Eq => OpCode::Eq,
            BinaryOp::Ne => OpCode::Ne,
            BinaryOp::Lt => OpCode::Lt,
            BinaryOp::Le => OpCode::Le,
            BinaryOp::Gt => OpCode::Gt,
            BinaryOp::Ge => OpCode::Ge,
            BinaryOp::And | BinaryOp::Or => unreachable!("Handled by short-circuit branch"),
        };
        self.chunk.emit(code, line);
    }
}
