pub mod ast;
pub mod bytecode;
pub mod compiler;
pub mod error;
pub mod lexer;
pub mod parser;
pub mod token;
pub mod vm;

use crate::bytecode::CompiledBlock;
use crate::error::KumoError;
use crate::vm::{Value, Vm, VmIo};

pub const KUMO_VERSION: &str = "0.1.0 (spec v001)";

pub fn check_source(source: &str) -> Result<Vec<CompiledBlock>, KumoError> {
    let tokens = lexer::lex(source).map_err(|e| e.attach_source(source))?;
    let ast = parser::parse(&tokens).map_err(|e| e.attach_source(source))?;
    compiler::compile(&ast).map_err(|e| e.attach_source(source))
}

pub fn disassemble_source(source: &str) -> Result<String, KumoError> {
    let blocks = check_source(source)?;
    let mut out = String::new();
    for (idx, block) in blocks.iter().enumerate() {
        if idx > 0 {
            out.push('\n');
        }
        out.push_str(&block.entry.chunk.disassemble(&format!(
            "block #{} [kumo {} @ line {}]",
            idx + 1,
            block.version,
            block.start_line
        )));
    }
    Ok(out)
}

pub fn run_source(source: &str, io: &mut VmIo<'_>) -> Result<Vec<Value>, KumoError> {
    let blocks = check_source(source)?;
    let mut results = Vec::with_capacity(blocks.len());
    for block in &blocks {
        // Each [kumo v001] ... [kumo] block executes in a fresh, isolated VM context.
        let mut machine = Vm::new(block.block_index, io);
        let value = machine
            .execute_block(block)
            .map_err(|e| e.attach_source(source))?;
        results.push(value);
    }
    Ok(results)
}
