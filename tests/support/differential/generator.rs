// Random program generator for the differential tests.
//
// It only builds programs the whole pipeline accepts: declared variables,
// int-only arithmetic, comparisons in conditions, loops that always advance a
// counter, and `print` of an int variable. Programs that print a value above
// 99 are discarded because the emitted two-digit routine only defines 00..99.

use super::reference::{Expression, Interpreter, PRINT_LIMIT, Program, ReferenceError, Statement};

const INT_VARIABLES: [&str; 3] = ["a", "b", "c"];
const BOOL_VARIABLES: [&str; 2] = ["p", "q"];
const COMPARISONS: [&str; 3] = ["==", ">", "<"];

/// A tiny deterministic generator: the same seed always produces the same
/// programs, without pulling a random-number crate into the project.
pub struct Rng(u64);

impl Rng {
    pub fn new(seed: u64) -> Self {
        Rng(if seed == 0 {
            0x9E37_79B9_7F4A_7C15
        } else {
            seed
        })
    }

    fn next_u64(&mut self) -> u64 {
        let mut value = self.0;
        value ^= value >> 12;
        value ^= value << 25;
        value ^= value >> 27;
        self.0 = value;
        value.wrapping_mul(0x2545_F491_4F6C_DD1D)
    }

    fn random(&mut self) -> f64 {
        (self.next_u64() >> 11) as f64 / ((1u64 << 53) as f64)
    }

    fn randint(&mut self, minimum: u16, maximum: u16) -> u16 {
        let span = u32::from(maximum - minimum) + 1;
        minimum + (self.next_u64() % u64::from(span)) as u16
    }

    fn choice<'a, T>(&mut self, items: &'a [T]) -> &'a T {
        &items[(self.next_u64() % items.len() as u64) as usize]
    }
}

pub struct ProgramGenerator {
    random: Rng,
    int_names: Vec<String>,
    bool_names: Vec<String>,
    counters: Vec<(String, u16)>,
}

impl ProgramGenerator {
    pub fn new(seed: u64) -> Self {
        let mut random = Rng::new(seed);
        let int_count = random.randint(2, 3) as usize;
        let bool_count = random.randint(1, 2) as usize;

        ProgramGenerator {
            int_names: INT_VARIABLES[..int_count]
                .iter()
                .map(|name| name.to_string())
                .collect(),
            bool_names: BOOL_VARIABLES[..bool_count]
                .iter()
                .map(|name| name.to_string())
                .collect(),
            counters: Vec::new(),
            random,
        }
    }

    // ---------- program ----------

    pub fn program(&mut self) -> Program {
        let statement_count = self.random.randint(3, 6) as usize;
        let statements = self.block(0, statement_count);

        let mut int_variables: Vec<(String, u16)> = self
            .int_names
            .iter()
            .map(|name| (name.clone(), self.random.randint(0, 9)))
            .collect();
        int_variables.extend(self.counters.iter().cloned());

        let bool_variables: Vec<(String, bool)> = self
            .bool_names
            .iter()
            .map(|name| {
                let value = self.random.random() < 0.5;
                (name.clone(), value)
            })
            .collect();

        Program {
            int_variables,
            bool_variables,
            statements,
        }
    }

    fn block(&mut self, depth: u8, count: usize) -> Vec<Statement> {
        (0..count).map(|_| self.statement(depth)).collect()
    }

    fn statement(&mut self, depth: u8) -> Statement {
        if depth >= 2 {
            return self.simple_statement();
        }

        let roll = self.random.random();

        if roll < 0.50 {
            self.simple_statement()
        } else if roll < 0.70 {
            self.conditional(depth)
        } else if roll < 0.85 {
            self.loop_statement(depth)
        } else {
            let name = self.random.choice(&self.int_names).clone();
            Statement::Print { name }
        }
    }

    fn simple_statement(&mut self) -> Statement {
        if self.random.random() < 0.75 {
            let name = self.random.choice(&self.int_names).clone();
            Statement::Assignment {
                name,
                expression: self.sum(),
            }
        } else {
            let name = self.random.choice(&self.bool_names).clone();
            Statement::Assignment {
                name,
                expression: self.condition(),
            }
        }
    }

    fn conditional(&mut self, depth: u8) -> Statement {
        let condition = self.condition();
        let statement_count = self.random.randint(0, 2) as usize;
        let body = self.block(depth + 1, statement_count);

        Statement::Conditional { condition, body }
    }

    fn loop_statement(&mut self, depth: u8) -> Statement {
        let counter = format!("i{}", self.counters.len() + 1);
        self.counters.push((counter.clone(), 0));

        let statement_count = self.random.randint(0, 2) as usize;
        let mut body = self.block(depth + 1, statement_count);
        body.push(Statement::Assignment {
            name: counter.clone(),
            expression: Expression::Binary {
                operator: "@".to_string(),
                left: Box::new(Expression::Variable(counter.clone())),
                right: Box::new(Expression::Constant(1)),
            },
        });

        Statement::Loop {
            counter,
            limit: self.random.randint(1, 4),
            body,
        }
    }

    // ---------- expressions ----------

    fn condition(&mut self) -> Expression {
        if self.random.random() < 0.30 {
            let name = self.random.choice(&self.bool_names).clone();
            return Expression::Variable(name);
        }

        let operator = self.random.choice(&COMPARISONS).to_string();
        let left = self.sum();
        let right = self.sum();

        Expression::Comparison {
            operator,
            left: Box::new(left),
            right: Box::new(right),
        }
    }

    fn sum(&mut self) -> Expression {
        let mut node = self.term();

        for _ in 0..self.random.randint(0, 2) {
            let operator = if self.random.random() < 0.5 { "@" } else { "#" };
            let right = self.term();
            node = Expression::Binary {
                operator: operator.to_string(),
                left: Box::new(node),
                right: Box::new(right),
            };
        }

        node
    }

    fn term(&mut self) -> Expression {
        let mut node = self.factor();

        for _ in 0..self.random.randint(0, 2) {
            if self.random.random() < 0.5 {
                let right = self.factor();
                node = Expression::Binary {
                    operator: "&".to_string(),
                    left: Box::new(node),
                    right: Box::new(right),
                };
            } else {
                // A constant divisor keeps the program free of division by zero.
                node = Expression::Binary {
                    operator: "|".to_string(),
                    left: Box::new(node),
                    right: Box::new(Expression::Constant(self.random.randint(1, 9))),
                };
            }
        }

        node
    }

    fn factor(&mut self) -> Expression {
        if self.random.random() < 0.50 {
            Expression::Constant(self.random.randint(0, 9))
        } else {
            Expression::Variable(self.random.choice(&self.int_names).clone())
        }
    }
}

/// Generate `count` programs that the reference model accepts.
pub fn generate_programs(count: usize, seed: u64) -> Result<Vec<Program>, ReferenceError> {
    let mut programs = Vec::new();
    let mut attempts = 0;

    while programs.len() < count && attempts < count * 10 {
        attempts += 1;

        let generator_seed = seed ^ (attempts as u64).wrapping_mul(0x9E37_79B9_7F4A_7C15);
        let program = ProgramGenerator::new(generator_seed).program();

        let mut interpreter = Interpreter::new(&program);
        let result = match interpreter.run() {
            Ok(result) => result,
            Err(_) => continue,
        };

        if result.printed.iter().any(|value| *value > PRINT_LIMIT) {
            continue;
        }

        programs.push(program);
    }

    if programs.len() < count {
        return Err(ReferenceError(format!(
            "could not generate {count} valid programs (got {})",
            programs.len()
        )));
    }

    Ok(programs)
}
