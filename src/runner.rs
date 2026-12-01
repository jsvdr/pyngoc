// The `pyngo run` command: execute the object code that `pyngo build --json`
// and `POST /object` produce.
//
// The machine is `src/emulator.rs`; this module only reads the JSON, turns the
// DATA rows into variables and handles the command line. The server never runs
// user programs: this is a local, explicit command.

use std::io::{Read, Write};

use serde::Deserialize;

use crate::codegen::PanelRow;
use crate::emulator::Emulator;

const DEFAULT_STEPS: u64 = 200_000;

#[derive(Deserialize)]
struct ObjectRow {
    #[serde(default)]
    address: String,
    #[serde(default)]
    content: String,
    #[serde(default)]
    hex: String,
    #[serde(default)]
    text: String,
}

#[derive(Deserialize)]
struct Document {
    #[serde(default)]
    ok: bool,
    #[serde(default)]
    data: Vec<ObjectRow>,
    #[serde(default)]
    code: Vec<ObjectRow>,
    #[serde(default)]
    errors: Vec<String>,
}

impl ObjectRow {
    fn into_panel_row(self) -> PanelRow {
        PanelRow {
            address: self.address,
            content: self.content,
            hex: self.hex,
            text: self.text,
        }
    }
}

// The DATA panel is laid out in declaration order, so an offset is the sum of
// the previous row sizes. A byte is one digit pair, spaces or not.
struct Variable {
    name: String,
    address: u16,
    wide: bool,
}

fn variables(data: &[PanelRow]) -> Vec<Variable> {
    let mut variables = Vec::with_capacity(data.len());
    let mut address: u16 = 0;

    for row in data {
        let digits: String = row
            .hex
            .chars()
            .filter(|character| !character.is_whitespace())
            .collect();
        let size = (digits.len() / 2) as u16;
        let name = row.text.split(':').next().unwrap_or("").trim().to_string();

        variables.push(Variable {
            name,
            address,
            wide: size >= 2,
        });

        address = address.wrapping_add(size);
    }

    variables
}

fn parse_program(input: &[u8]) -> Result<(Vec<PanelRow>, Vec<PanelRow>), String> {
    let document: Document = serde_json::from_slice(input)
        .map_err(|error| format!("not a pyngo object file: {error}"))?;

    if !document.ok {
        if !document.errors.is_empty() {
            return Err(format!(
                "the compiler rejected the program: {}",
                document.errors.join("; ")
            ));
        }

        return Err("the object file is not ok".to_string());
    }

    if document.code.is_empty() {
        return Err("the CODE panel is empty".to_string());
    }

    let data = document
        .data
        .into_iter()
        .map(ObjectRow::into_panel_row)
        .collect();
    let code = document
        .code
        .into_iter()
        .map(ObjectRow::into_panel_row)
        .collect();

    Ok((data, code))
}

struct Options {
    file: Option<String>,
    show_variables: bool,
    quiet: bool,
    steps: u64,
}

fn step_count(value: &str) -> Result<u64, String> {
    value
        .parse()
        .map_err(|_| format!("invalid step count '{value}'"))
}

fn parse_arguments(arguments: &[String]) -> Result<Options, String> {
    let mut options = Options {
        file: None,
        show_variables: false,
        quiet: false,
        steps: DEFAULT_STEPS,
    };
    let mut index = 0;

    while index < arguments.len() {
        let argument = &arguments[index];

        match argument.as_str() {
            "--vars" | "-vars" => options.show_variables = true,
            "--quiet" | "-quiet" => options.quiet = true,
            "--steps" | "-steps" => {
                index += 1;
                let value = arguments
                    .get(index)
                    .ok_or_else(|| "--steps needs a number".to_string())?;
                options.steps = step_count(value)?;
            }
            _ if argument.starts_with("--steps=") => {
                options.steps = step_count(&argument["--steps=".len()..])?;
            }
            _ if argument.starts_with('-') && argument != "-" => {
                return Err(format!("unknown option '{argument}'"));
            }
            _ => {
                if options.file.is_some() {
                    return Err("only one program file is accepted".to_string());
                }

                options.file = Some(argument.clone());
            }
        }

        index += 1;
    }

    if options.steps == 0 {
        return Err("--steps must be greater than zero".to_string());
    }

    Ok(options)
}

fn read_input(file: Option<&str>) -> Result<Vec<u8>, String> {
    match file {
        None | Some("-") => {
            let mut input = Vec::new();
            std::io::stdin()
                .read_to_end(&mut input)
                .map_err(|error| format!("cannot read stdin: {error}"))?;
            Ok(input)
        }
        Some(path) => std::fs::read(path).map_err(|error| format!("{path}: {error}")),
    }
}

fn execute(arguments: &[String]) -> Result<(), (i32, String)> {
    let options = parse_arguments(arguments).map_err(|error| (2, error))?;
    let input = read_input(options.file.as_deref()).map_err(|error| (2, error))?;
    let (data, code) = parse_program(&input).map_err(|error| (2, error))?;

    let mut emulator = Emulator::new(&data, &code).map_err(|error| (2, error.to_string()))?;
    emulator.set_max_steps(options.steps);

    let output = emulator
        .run()
        .map_err(|error| (1, format!("runtime error: {error}")))?;

    if !options.quiet {
        print!("{output}");
        let _ = std::io::stdout().flush();
    }

    if options.show_variables {
        // Printed digits have no trailing newline; keep both streams readable.
        if !output.is_empty() && !output.ends_with('\n') {
            eprintln!();
        }

        for variable in variables(&data) {
            let value = emulator.read_variable(variable.address, variable.wide);
            eprintln!("{} = {value}", variable.name);
        }
    }

    Ok(())
}

pub fn run(arguments: &[String]) -> i32 {
    match execute(arguments) {
        Ok(()) => 0,
        Err((code, message)) => {
            eprintln!("pyngo run: {message}");
            code
        }
    }
}
