// Reference model for the differential tests.
//
// A generated program is stored as a small tree. This module renders it to
// source text and interprets it with the rules of the language: 16-bit
// unsigned integers, int-only operators, unsigned comparisons and a `print`
// that writes the two-digit form (00..99).
//
// Nothing here imports the compiler: it is an independent description of what
// a program must do, so a wrong byte in the object code shows up as a mismatch.

use std::collections::BTreeMap;

pub const MAX_INT: u16 = 0xFFFF;
pub const PRINT_LIMIT: u16 = 99;
const STEP_BUDGET: u32 = 200_000;

const SUM_OPERATORS: [&str; 2] = ["@", "#"];
const TERM_OPERATORS: [&str; 2] = ["&", "|"];

/// The program does something the reference model does not define.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ReferenceError(pub String);

impl std::fmt::Display for ReferenceError {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        formatter.write_str(&self.0)
    }
}

impl std::error::Error for ReferenceError {}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Value {
    Int(u16),
    Bool(bool),
}

// ---------- expressions ----------

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Expression {
    Constant(u16),
    Variable(String),
    Binary {
        operator: String,
        left: Box<Expression>,
        right: Box<Expression>,
    },
    Comparison {
        operator: String,
        left: Box<Expression>,
        right: Box<Expression>,
    },
}

// ---------- statements ----------

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Statement {
    Assignment {
        name: String,
        expression: Expression,
    },
    Conditional {
        condition: Expression,
        body: Vec<Statement>,
    },
    /// `while (counter < limit) { body; counter = counter @ 1; }`
    Loop {
        counter: String,
        limit: u16,
        body: Vec<Statement>,
    },
    Print {
        name: String,
    },
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Program {
    pub int_variables: Vec<(String, u16)>,
    pub bool_variables: Vec<(String, bool)>,
    pub statements: Vec<Statement>,
}

// ---------- rendering ----------
//
// The renderer mirrors the grammar: a comparison may only appear at the top of
// an expression, a SUM holds TERMs and a TERM holds single factors. Because
// every chain is built left-nested, the text needs no parentheses.

fn render_factor(node: &Expression) -> Result<String, ReferenceError> {
    match node {
        Expression::Constant(value) => Ok(value.to_string()),
        Expression::Variable(name) => Ok(name.clone()),
        _ => Err(ReferenceError(
            "only a constant or a variable can be a factor".to_string(),
        )),
    }
}

fn render_term_checked(node: &Expression) -> Result<String, ReferenceError> {
    if let Expression::Binary {
        operator,
        left,
        right,
    } = node
    {
        if TERM_OPERATORS.contains(&operator.as_str()) {
            return Ok(format!(
                "{} {operator} {}",
                render_term_checked(left)?,
                render_term_checked(right)?
            ));
        }
    }

    render_factor(node)
}

fn render_sum_checked(node: &Expression) -> Result<String, ReferenceError> {
    if let Expression::Binary {
        operator,
        left,
        right,
    } = node
    {
        if SUM_OPERATORS.contains(&operator.as_str()) {
            return Ok(format!(
                "{} {operator} {}",
                render_sum_checked(left)?,
                render_sum_checked(right)?
            ));
        }
    }

    render_term_checked(node)
}

pub fn render_expression_checked(node: &Expression) -> Result<String, ReferenceError> {
    match node {
        Expression::Comparison {
            operator,
            left,
            right,
        } => Ok(format!(
            "{} {operator} {}",
            render_sum_checked(left)?,
            render_sum_checked(right)?
        )),
        _ => render_sum_checked(node),
    }
}

fn render_statement(statement: &Statement, depth: usize) -> Result<Vec<String>, ReferenceError> {
    let indent = "    ".repeat(depth);

    Ok(match statement {
        Statement::Assignment { name, expression } => {
            vec![format!(
                "{indent}{name} = {};",
                render_expression_checked(expression)?
            )]
        }
        Statement::Conditional { condition, body } => {
            let mut lines = vec![format!(
                "{indent}if ({}) {{",
                render_expression_checked(condition)?
            )];
            for child in body {
                lines.extend(render_statement(child, depth + 1)?);
            }
            lines.push(format!("{indent}}};"));
            lines
        }
        Statement::Loop {
            counter,
            limit,
            body,
        } => {
            let mut lines = vec![format!("{indent}while ({counter} < {limit}) {{")];
            for child in body {
                lines.extend(render_statement(child, depth + 1)?);
            }
            lines.push(format!("{indent}}};"));
            lines
        }
        Statement::Print { name } => vec![format!("{indent}print ( {name} );")],
    })
}

pub fn render_source(program: &Program) -> Result<String, ReferenceError> {
    let mut lines = vec!["{".to_string()];

    for (name, value) in &program.int_variables {
        lines.push(format!("    int {name} = {value};"));
    }
    for (name, value) in &program.bool_variables {
        lines.push(format!(
            "    bool {name} = {};",
            if *value { "true" } else { "false" }
        ));
    }
    for statement in &program.statements {
        lines.extend(render_statement(statement, 1)?);
    }

    lines.push("}".to_string());
    Ok(format!("{}\n", lines.join("\n")))
}

// ---------- interpretation ----------

pub fn evaluate(
    node: &Expression,
    variables: &BTreeMap<String, Value>,
) -> Result<Value, ReferenceError> {
    match node {
        Expression::Constant(value) => Ok(Value::Int(*value)),
        Expression::Variable(name) => variables
            .get(name)
            .cloned()
            .ok_or_else(|| ReferenceError(format!("unknown variable '{name}'"))),
        Expression::Comparison {
            operator,
            left,
            right,
        } => {
            let left = evaluate(left, variables)?;
            let right = evaluate(right, variables)?;

            if matches!(left, Value::Bool(_)) != matches!(right, Value::Bool(_)) {
                return Err(ReferenceError(
                    "both sides of a comparison must have the same type".to_string(),
                ));
            }

            if operator == "==" {
                return Ok(Value::Bool(left == right));
            }

            let (Value::Int(left), Value::Int(right)) = (left, right) else {
                return Err(ReferenceError(
                    "'>' and '<' require int operands".to_string(),
                ));
            };

            match operator.as_str() {
                ">" => Ok(Value::Bool(left > right)),
                "<" => Ok(Value::Bool(left < right)),
                _ => Err(ReferenceError(format!("unknown comparison '{operator}'"))),
            }
        }
        Expression::Binary {
            operator,
            left,
            right,
        } => {
            let left = evaluate(left, variables)?;
            let right = evaluate(right, variables)?;

            let (Value::Int(left), Value::Int(right)) = (left, right) else {
                return Err(ReferenceError(format!(
                    "operator '{operator}' requires int operands"
                )));
            };

            let result = match operator.as_str() {
                "@" => left.wrapping_add(right),
                "#" => left.wrapping_sub(right),
                "&" => left.wrapping_mul(right),
                "|" => {
                    if right == 0 {
                        return Err(ReferenceError("division by zero".to_string()));
                    }
                    left / right
                }
                _ => {
                    return Err(ReferenceError(format!("unknown operator '{operator}'")));
                }
            };

            Ok(Value::Int(result & MAX_INT))
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ReferenceResult {
    pub output: String,
    pub printed: Vec<u16>,
    pub variables: BTreeMap<String, Value>,
}

pub struct Interpreter<'a> {
    program: &'a Program,
    variables: BTreeMap<String, Value>,
    printed: Vec<u16>,
    steps: u32,
}

impl<'a> Interpreter<'a> {
    pub fn new(program: &'a Program) -> Self {
        let mut variables = BTreeMap::new();

        for (name, value) in &program.int_variables {
            variables.insert(name.clone(), Value::Int(*value));
        }
        for (name, value) in &program.bool_variables {
            variables.insert(name.clone(), Value::Bool(*value));
        }

        Interpreter {
            program,
            variables,
            printed: Vec::new(),
            steps: 0,
        }
    }

    pub fn run(&mut self) -> Result<ReferenceResult, ReferenceError> {
        self.block(&self.program.statements)?;

        let mut output = String::new();
        for value in &self.printed {
            output.push_str(&format!("{value:02}"));
        }

        Ok(ReferenceResult {
            output,
            printed: self.printed.clone(),
            variables: self.variables.clone(),
        })
    }

    fn block(&mut self, statements: &[Statement]) -> Result<(), ReferenceError> {
        for statement in statements {
            self.statement(statement)?;
        }
        Ok(())
    }

    fn statement(&mut self, statement: &Statement) -> Result<(), ReferenceError> {
        self.charge()?;

        match statement {
            Statement::Assignment { name, expression } => {
                let value = evaluate(expression, &self.variables)?;
                let current = self
                    .variables
                    .get(name)
                    .ok_or_else(|| ReferenceError(format!("unknown variable '{name}'")))?;

                if matches!(current, Value::Bool(_)) != matches!(value, Value::Bool(_)) {
                    return Err(ReferenceError(format!(
                        "type mismatch in the assignment to '{name}'"
                    )));
                }

                self.variables.insert(name.clone(), value);
            }
            Statement::Conditional { condition, body } => {
                if let Value::Bool(true) = evaluate(condition, &self.variables)? {
                    self.block(body)?;
                }
            }
            Statement::Loop {
                counter,
                limit,
                body,
            } => loop {
                let value = self
                    .variables
                    .get(counter)
                    .ok_or_else(|| ReferenceError(format!("unknown variable '{counter}'")))?;
                let Value::Int(value) = value else {
                    return Err(ReferenceError(format!(
                        "the loop counter '{counter}' must be int"
                    )));
                };

                if *value >= *limit {
                    break;
                }

                self.charge()?;
                self.block(body)?;
            },
            Statement::Print { name } => {
                let value = self
                    .variables
                    .get(name)
                    .ok_or_else(|| ReferenceError(format!("unknown variable '{name}'")))?;

                let Value::Int(value) = value else {
                    return Err(ReferenceError(
                        "print only accepts int variables".to_string(),
                    ));
                };

                if *value > PRINT_LIMIT {
                    return Err(ReferenceError(format!(
                        "{value} does not fit in the two-digit routine"
                    )));
                }

                self.printed.push(*value);
            }
        }

        Ok(())
    }

    fn charge(&mut self) -> Result<(), ReferenceError> {
        self.steps += 1;
        if self.steps > STEP_BUDGET {
            return Err(ReferenceError(
                "step limit exceeded: the program probably does not terminate".to_string(),
            ));
        }
        Ok(())
    }
}
