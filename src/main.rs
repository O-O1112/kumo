use std::env;
use std::fs;
use std::io::{self, Write};
use std::process;

use kumo::vm::VmIo;
use kumo::{check_source, disassemble_source, run_source, KUMO_VERSION};

fn print_usage() {
    println!("Kumo Programming Language — {}", KUMO_VERSION);
    println!();
    println!("Usage:");
    println!("  kumo run <file.kumo|file.km>    Run a Kumo script");
    println!("  kumo check <file.kumo|file.km>  Check block tags, indentation, and syntax");
    println!("  kumo dis <file.kumo|file.km>    Disassemble compiled bytecode");
    println!("  kumo repl                       Start an interactive Kumo REPL (v001)");
    println!("  kumo --version | --help         Show version or help");
}

fn read_source_file(path: &str) -> String {
    match fs::read_to_string(path) {
        Ok(content) => content,
        Err(err) => {
            eprintln!("kumo: failed to read '{}': {}", path, err);
            process::exit(1);
        }
    }
}

fn run_repl() {
    println!("Kumo REPL {} — type 'exit' to quit.", KUMO_VERSION);
    println!("Hint: lines are auto-wrapped in an isolated [kumo v001] block; end multi-line blocks with an empty line.");
    let stdin = io::stdin();
    let mut buffer = String::new();

    loop {
        let prompt = if buffer.is_empty() {
            "kumo> "
        } else {
            "... > "
        };
        print!("{}", prompt);
        let _ = io::stdout().flush();

        let mut line = String::new();
        match stdin.read_line(&mut line) {
            Ok(0) => break,
            Ok(_) => {}
            Err(err) => {
                eprintln!("read error: {}", err);
                break;
            }
        }

        let trimmed = line.trim();
        if buffer.is_empty() && (trimmed == "exit" || trimmed == "quit") {
            break;
        }

        if buffer.is_empty() && trimmed.is_empty() {
            continue;
        }

        if trimmed.ends_with(':') || !buffer.is_empty() {
            if trimmed.is_empty() {
                let wrapped = format!("[kumo v001]\n{}\n[kumo]\n", buffer);
                buffer.clear();
                let mut io_host = VmIo::stdio();
                if let Err(err) = run_source(&wrapped, &mut io_host) {
                    eprintln!("{}", err);
                }
            } else {
                buffer.push_str(&line);
            }
            continue;
        }

        let wrapped = format!("[kumo v001]\n{}\n[kumo]\n", line);
        let mut io_host = VmIo::stdio();
        if let Err(err) = run_source(&wrapped, &mut io_host) {
            eprintln!("{}", err);
        }
    }
}

fn main() {
    let args: Vec<String> = env::args().collect();
    if args.len() < 2 {
        print_usage();
        return;
    }

    match args[1].as_str() {
        "--version" | "-v" | "version" => {
            println!("kumo {}", KUMO_VERSION);
        }
        "--help" | "-h" | "help" => {
            print_usage();
        }
        "repl" => {
            run_repl();
        }
        "check" => {
            let Some(path) = args.get(2) else {
                eprintln!("usage: kumo check <file>");
                process::exit(2);
            };
            let source = read_source_file(path);
            match check_source(&source) {
                Ok(blocks) => {
                    println!(
                        "[kumo check] OK: {} block(s) validated in '{}'.",
                        blocks.len(),
                        path
                    );
                }
                Err(err) => {
                    eprintln!("{}", err);
                    process::exit(1);
                }
            }
        }
        "dis" => {
            let Some(path) = args.get(2) else {
                eprintln!("usage: kumo dis <file>");
                process::exit(2);
            };
            let source = read_source_file(path);
            match disassemble_source(&source) {
                Ok(text) => print!("{}", text),
                Err(err) => {
                    eprintln!("{}", err);
                    process::exit(1);
                }
            }
        }
        "run" => {
            let Some(path) = args.get(2) else {
                eprintln!("usage: kumo run <file>");
                process::exit(2);
            };
            let source = read_source_file(path);
            let mut io_host = VmIo::stdio();
            if let Err(err) = run_source(&source, &mut io_host) {
                eprintln!("{}", err);
                process::exit(1);
            }
        }
        path if path.ends_with(".kumo") || path.ends_with(".km") => {
            let source = read_source_file(path);
            let mut io_host = VmIo::stdio();
            if let Err(err) = run_source(&source, &mut io_host) {
                eprintln!("{}", err);
                process::exit(1);
            }
        }
        other => {
            eprintln!("kumo: unknown command '{}'\n", other);
            print_usage();
            process::exit(2);
        }
    }
}
