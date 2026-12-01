use std::path::PathBuf;

use crate::app::check_semantic;
use crate::codegen::{PanelRow, generate_object_code};
use crate::ir::{IRError, IrRow, generate_ir};
use crate::{VERSION, app};

// Command-line interface for Pyngo.

fn read_source(path: &PathBuf) -> Result<String, std::io::Error> {
    std::fs::read_to_string(path)
}

fn print_errors(errors: &[String]) {
    for error in errors {
        eprintln!("{error}");
    }
}

fn print_ir(rows: &[IrRow]) {
    println!("IR");
    println!("{:<12}{:<10}ATTRIBUTE", "NAME", "OPERATOR");
    for (name, operator, attribute) in rows {
        println!("{name:<12}{operator:<10}{attribute}");
    }
}

fn print_object_code(data: &[PanelRow], code: &[PanelRow]) {
    println!("OBJECT CODE");
    println!("DATA");
    println!("{:<20}{:<8}TEXT", "ADDRESS", "HEX");
    for row in data {
        println!("{:<20}{:<8}{}", row.address, row.hex, row.text);
    }

    println!("CODE");
    println!("{:<20}{:<20}TEXT", "ADDRESS", "HEX");
    for row in code {
        println!("{:<20}{:<20}{}", row.address, row.hex, row.text);
    }
}

fn build(path: &PathBuf, as_json: bool) -> i32 {
    let source = match read_source(path) {
        Ok(source) => source,
        Err(error) => {
            eprintln!("{error}");
            return 1;
        }
    };

    let (is_valid, errors, tokens, symbol_table) = check_semantic(&source);
    if !is_valid {
        return report_errors(&errors, as_json);
    }

    let ir_rows = match generate_ir(&symbol_table, &tokens) {
        Ok(rows) => rows,
        Err(IRError(error)) => return report_errors(&[error], as_json),
    };

    let generated = generate_object_code(&tokens, &symbol_table);
    if !generated.ok {
        return report_errors(&generated.errors, as_json);
    }

    if as_json {
        let payload = serde_json::json!({
            "ok": true,
            "data": generated.data,
            "code": generated.code,
            "errors": [],
        });
        println!("{}", serde_json::to_string(&payload).expect("JSON output"));
        return 0;
    }

    println!("Syntax OK");
    println!("Semantic OK");
    print_ir(&ir_rows);
    print_object_code(&generated.data, &generated.code);
    0
}

// In JSON mode the caller (pyngo run, a script) reads one object, never prose.
fn report_errors(errors: &[String], as_json: bool) -> i32 {
    if as_json {
        let payload = serde_json::json!({
            "ok": false,
            "data": [],
            "code": [],
            "errors": errors,
        });
        println!("{}", serde_json::to_string(&payload).expect("JSON output"));
    } else {
        print_errors(errors);
    }

    1
}

fn check(path: &PathBuf) -> i32 {
    let source = match read_source(path) {
        Ok(source) => source,
        Err(error) => {
            eprintln!("{error}");
            return 1;
        }
    };

    let (is_valid, errors, _, _) = check_semantic(&source);
    if !is_valid {
        print_errors(&errors);
        return 1;
    }

    println!("Syntax OK");
    println!("Semantic OK");
    0
}

fn serve(host: String, port: u16, _debug: bool) -> i32 {
    let runtime = match tokio::runtime::Runtime::new() {
        Ok(runtime) => runtime,
        Err(error) => {
            eprintln!("{error}");
            return 1;
        }
    };

    match runtime.block_on(app::serve(&host, port)) {
        Ok(()) => 0,
        Err(error) => {
            eprintln!("{error}");
            1
        }
    }
}

// Used by the Docker HEALTHCHECK: no curl in the image, the binary asks itself.
fn healthcheck(host: &str, port: u16) -> i32 {
    use std::io::{Read, Write};
    use std::net::TcpStream;
    use std::time::Duration;

    // A server bound to 0.0.0.0 (the container default) is reached on loopback.
    let host = if host == "0.0.0.0" || host.is_empty() {
        "127.0.0.1"
    } else {
        host
    };
    let address = format!("{host}:{port}");
    let mut stream = match TcpStream::connect(&address) {
        Ok(stream) => stream,
        Err(error) => {
            eprintln!("cannot connect to {address}: {error}");
            return 1;
        }
    };

    let timeout = Some(Duration::from_secs(3));
    let _ = stream.set_read_timeout(timeout);
    let _ = stream.set_write_timeout(timeout);

    let request = format!("GET /healthz HTTP/1.1\r\nHost: {address}\r\nConnection: close\r\n\r\n");

    if stream.write_all(request.as_bytes()).is_err() {
        eprintln!("cannot send the healthcheck request to {address}");
        return 1;
    }

    let mut response = String::new();
    if stream.read_to_string(&mut response).is_err() {
        eprintln!("cannot read the healthcheck response from {address}");
        return 1;
    }

    if response.contains("200") && response.contains("\"status\":\"ok\"") {
        0
    } else {
        eprintln!("unexpected healthcheck response from {address}");
        1
    }
}

fn usage() {
    eprintln!("usage: pyngo <build|check|run|serve|healthcheck> [options]");
}

fn environment_port() -> u16 {
    std::env::var("PORT")
        .ok()
        .and_then(|port| port.parse().ok())
        .unwrap_or(5000)
}

fn environment_host() -> String {
    std::env::var("HOST").unwrap_or_else(|_| "127.0.0.1".to_string())
}

pub fn run(args: Vec<String>) -> i32 {
    if args.iter().any(|argument| argument == "--version") {
        println!("pyngo {VERSION}");
        return 0;
    }

    let command = match args.first() {
        Some(command) => command.as_str(),
        None => {
            usage();
            return 2;
        }
    };

    let rest = &args[1..];

    match command {
        "build" => {
            let as_json = rest.iter().any(|argument| argument == "--json");
            let file = rest.iter().find(|argument| !argument.starts_with('-'));

            match file {
                Some(file) => build(&PathBuf::from(file), as_json),
                None => {
                    usage();
                    2
                }
            }
        }
        "check" => match rest.iter().find(|argument| !argument.starts_with('-')) {
            Some(file) => check(&PathBuf::from(file)),
            None => {
                usage();
                2
            }
        },
        "run" => crate::runner::run(rest),
        "serve" => {
            let mut host = environment_host();
            let mut port = environment_port();
            let mut debug = std::env::var("PYNGO_DEBUG").as_deref() == Ok("1");
            let mut index = 0;

            while index < rest.len() {
                let argument = &rest[index];

                if argument == "--debug" {
                    debug = true;
                } else if argument == "--host" {
                    index += 1;
                    if let Some(value) = rest.get(index) {
                        host = value.clone();
                    }
                } else if let Some(value) = argument.strip_prefix("--host=") {
                    host = value.to_string();
                } else if argument == "--port" {
                    index += 1;
                    if let Some(value) = rest.get(index) {
                        port = value.parse().unwrap_or(port);
                    }
                } else if let Some(value) = argument.strip_prefix("--port=") {
                    port = value.parse().unwrap_or(port);
                }

                index += 1;
            }

            serve(host, port, debug)
        }
        "healthcheck" => {
            let mut host = environment_host();
            let mut port = environment_port();
            let mut index = 0;

            while index < rest.len() {
                let argument = &rest[index];

                if argument == "--host" {
                    index += 1;
                    if let Some(value) = rest.get(index) {
                        host = value.clone();
                    }
                } else if let Some(value) = argument.strip_prefix("--host=") {
                    host = value.to_string();
                } else if argument == "--port" {
                    index += 1;
                    if let Some(value) = rest.get(index) {
                        port = value.parse().unwrap_or(port);
                    }
                } else if let Some(value) = argument.strip_prefix("--port=") {
                    port = value.parse().unwrap_or(port);
                }

                index += 1;
            }

            healthcheck(&host, port)
        }
        _ => {
            eprintln!("unknown command: {command}");
            usage();
            2
        }
    }
}
