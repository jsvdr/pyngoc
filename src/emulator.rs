use crate::codegen::PanelRow;

// A tiny 16-bit x86 emulator for the subset emitted by codegen.rs.
//
// It is not a general x86 emulator. It interprets exactly the instructions the
// compiler emits: MOV, ADD/SUB/CMP, MUL/DIV, Jcc/JMP/CALL/RET, PUSH/POP,
// INT 21h and HLT. Data and stack are separate 64 KB arrays, so a BP-relative
// read must use SS just like real mode.

const REG16: [&str; 8] = ["AX", "CX", "DX", "BX", "SP", "BP", "SI", "DI"];
const REG_INDEX: [usize; 8] = [0, 1, 2, 3, 4, 5, 6, 7];
const REG8_INDEX: [usize; 8] = [0, 1, 2, 3, 4, 5, 6, 7];

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct EmulatorError(pub String);

impl std::fmt::Display for EmulatorError {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        formatter.write_str(&self.0)
    }
}

impl std::error::Error for EmulatorError {}

#[derive(Default, Clone, Copy)]
struct Flags {
    carry: bool,
    zero: bool,
    sign: bool,
    overflow: bool,
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Segment {
    Data,
    Stack,
}

// An operand is either a register index or a memory address in a segment.
#[derive(Clone, Copy)]
enum Operand {
    Reg(usize),
    Mem(Segment, u16),
}

pub struct Emulator {
    data: Vec<u8>,
    stack: Vec<u8>,
    code: Vec<u8>,
    regs: [u16; 8],
    flags: Flags,
    ip: usize,
    halted: bool,
    output: String,
    steps: u64,
    max_steps: u64,
}

fn register_index(name: &str) -> Option<usize> {
    REG16.iter().position(|candidate| *candidate == name)
}

// "B8 07 00" and "B80700" mean the same thing: spaces are only for reading.
fn from_hex(text: &str) -> Result<Vec<u8>, EmulatorError> {
    let compact: String = text
        .chars()
        .filter(|character| !character.is_whitespace())
        .collect();

    if compact.len() % 2 != 0 {
        return Err(EmulatorError(format!(
            "The object-code string '{text}' has an odd number of hex digits."
        )));
    }

    compact
        .as_bytes()
        .chunks(2)
        .map(|pair| {
            let part = std::str::from_utf8(pair).expect("hex digits are ASCII");
            u8::from_str_radix(part, 16)
                .map_err(|_| EmulatorError(format!("Cannot decode object-code byte '{part}'.")))
        })
        .collect()
}

impl Emulator {
    pub fn new(data: &[PanelRow], code: &[PanelRow]) -> Result<Self, EmulatorError> {
        let mut data_segment = vec![0u8; 65536];
        let mut code_segment = Vec::new();
        let mut position = 0usize;

        for row in data {
            let payload = from_hex(&row.hex)?;
            if position + payload.len() > data_segment.len() {
                return Err(EmulatorError(
                    "The data segment does not fit in 64 KB.".to_string(),
                ));
            }
            data_segment[position..position + payload.len()].copy_from_slice(&payload);
            position += payload.len();
        }

        for row in code {
            code_segment.extend(from_hex(&row.hex)?);
        }

        let mut regs = [0u16; 8];
        regs[REG_INDEX[4]] = 0xFFFE; // SP

        Ok(Emulator {
            data: data_segment,
            stack: vec![0u8; 65536],
            code: code_segment,
            regs,
            flags: Flags::default(),
            ip: 0,
            halted: false,
            output: String::new(),
            steps: 0,
            max_steps: 200_000,
        })
    }

    pub fn run(&mut self) -> Result<String, EmulatorError> {
        while !self.halted {
            self.step()?;
        }
        Ok(self.output.clone())
    }

    /// The `pyngo run` command exposes this flag; tests keep the default.
    pub fn set_max_steps(&mut self, max_steps: u64) {
        self.max_steps = max_steps;
    }

    /// Number of instructions executed, for the golden tests.
    pub fn steps(&self) -> u64 {
        self.steps
    }

    /// Read a variable from the data segment once the program has halted.
    pub fn read_variable(&self, address: u16, wide: bool) -> u16 {
        self.read_operand(Operand::Mem(Segment::Data, address), wide)
    }

    // ---------- registers and memory ----------

    fn get16(&self, index: usize) -> u16 {
        self.regs[index]
    }

    fn set16(&mut self, index: usize, value: u16) {
        self.regs[index] = value;
    }

    fn get8(&self, index: usize) -> u16 {
        let base = index & 3;
        if index < 4 {
            self.regs[base] & 0xFF
        } else {
            (self.regs[base] >> 8) & 0xFF
        }
    }

    fn set8(&mut self, index: usize, value: u16) {
        let base = index & 3;
        let value = value & 0xFF;

        if index < 4 {
            self.regs[base] = (self.regs[base] & 0xFF00) | value;
        } else {
            self.regs[base] = (self.regs[base] & 0x00FF) | (value << 8);
        }
    }

    fn read_operand(&self, operand: Operand, wide: bool) -> u16 {
        match operand {
            Operand::Reg(index) => {
                if wide {
                    self.get16(index)
                } else {
                    self.get8(index)
                }
            }
            Operand::Mem(segment, address) => {
                let memory = match segment {
                    Segment::Data => &self.data,
                    Segment::Stack => &self.stack,
                };
                let address = address as usize;

                if wide {
                    u16::from(memory[address]) | (u16::from(memory[(address + 1) & 0xFFFF]) << 8)
                } else {
                    u16::from(memory[address])
                }
            }
        }
    }

    fn write_operand(&mut self, operand: Operand, value: u16, wide: bool) {
        match operand {
            Operand::Reg(index) => {
                if wide {
                    self.set16(index, value);
                } else {
                    self.set8(index, value);
                }
            }
            Operand::Mem(segment, address) => {
                let memory = match segment {
                    Segment::Data => &mut self.data,
                    Segment::Stack => &mut self.stack,
                };
                let address = address as usize;

                if wide {
                    memory[address] = (value & 0xFF) as u8;
                    memory[(address + 1) & 0xFFFF] = ((value >> 8) & 0xFF) as u8;
                } else {
                    memory[address] = (value & 0xFF) as u8;
                }
            }
        }
    }

    fn push16(&mut self, value: u16) {
        let sp = self.regs[REG_INDEX[4]].wrapping_sub(2);
        self.regs[REG_INDEX[4]] = sp;
        self.write_operand(Operand::Mem(Segment::Stack, sp), value, true);
    }

    fn pop16(&mut self) -> u16 {
        let sp = self.regs[REG_INDEX[4]];
        let value = self.read_operand(Operand::Mem(Segment::Stack, sp), true);
        self.regs[REG_INDEX[4]] = sp.wrapping_add(2);
        value
    }

    // ---------- instruction stream ----------

    fn fetch8(&mut self) -> Result<u8, EmulatorError> {
        if self.ip >= self.code.len() {
            return Err(EmulatorError(
                "The instruction pointer left the code segment.".to_string(),
            ));
        }

        let value = self.code[self.ip];
        self.ip += 1;
        Ok(value)
    }

    fn fetch16(&mut self) -> Result<u16, EmulatorError> {
        let low = u16::from(self.fetch8()?);
        let high = u16::from(self.fetch8()?);
        Ok(low | (high << 8))
    }

    fn fetch_s8(&mut self) -> Result<i32, EmulatorError> {
        let value = i32::from(self.fetch8()?);
        Ok(if value & 0x80 != 0 {
            value - 256
        } else {
            value
        })
    }

    fn fetch_s16(&mut self) -> Result<i32, EmulatorError> {
        let value = i32::from(self.fetch16()?);
        Ok(if value & 0x8000 != 0 {
            value - 65536
        } else {
            value
        })
    }

    fn decode_modrm(&mut self, _wide: bool) -> Result<(u8, Operand), EmulatorError> {
        let modrm = self.fetch8()?;
        let mod_bits = modrm >> 6;
        let reg = (modrm >> 3) & 7;
        let rm = modrm & 7;

        if mod_bits == 3 {
            return Ok((reg, Operand::Reg(usize::from(rm))));
        }

        if mod_bits == 0 && rm == 6 {
            return Ok((reg, Operand::Mem(Segment::Data, self.fetch16()?)));
        }

        let base_name = match rm {
            7 => "BX",
            6 => "BP",
            4 => "SI",
            5 => "DI",
            _ => {
                return Err(EmulatorError(format!(
                    "Unsupported ModR/M addressing with r/m {rm}."
                )));
            }
        };

        let segment = if base_name == "BP" {
            Segment::Stack
        } else {
            Segment::Data
        };
        let base = self.get16(register_index(base_name).expect("known base register"));

        let displacement = match mod_bits {
            0 => 0,
            1 => self.fetch_s8()?,
            2 => self.fetch_s16()?,
            _ => unreachable!(),
        };

        let address = ((i32::from(base) + displacement) & 0xFFFF) as u16;
        Ok((reg, Operand::Mem(segment, address)))
    }

    // ---------- flags and ALU ----------

    fn set_flags(&mut self, result: u16, carry: bool, wide: bool, overflow: bool) {
        let mask = if wide { 0x8000 } else { 0x80 };
        self.flags.carry = carry;
        self.flags.zero = result == 0;
        self.flags.sign = result & mask != 0;
        self.flags.overflow = overflow;
    }

    fn apply_alu(&mut self, operation: &str, destination: Operand, source: u16, wide: bool) {
        let mask: u16 = if wide { 0xFFFF } else { 0xFF };
        let left = self.read_operand(destination, wide);
        let sign_bit: u16 = if wide { 0x8000 } else { 0x80 };

        let (result, carry, overflow, store) = if operation == "ADD" {
            let raw = u32::from(left) + u32::from(source);
            let result = (raw & u32::from(mask)) as u16;
            let overflow = ((!(left ^ source) & (left ^ result)) & sign_bit) != 0;
            (result, raw > u32::from(mask), overflow, true)
        } else {
            let result = left.wrapping_sub(source) & mask;
            let carry = left < source;
            let overflow = (((left ^ source) & (left ^ result)) & sign_bit) != 0;
            (result, carry, overflow, operation == "SUB")
        };

        self.set_flags(result, carry, wide, overflow);

        if store {
            self.write_operand(destination, result, wide);
        }
    }

    fn jump_taken(&self, condition: u8) -> Result<bool, EmulatorError> {
        Ok(match condition {
            0x82 => self.flags.carry,
            0x83 => !self.flags.carry,
            0x84 => self.flags.zero,
            0x85 => !self.flags.zero,
            0x86 => self.flags.carry || self.flags.zero,
            0x87 => !self.flags.carry && !self.flags.zero,
            _ => {
                return Err(EmulatorError(format!(
                    "Unsupported jump condition 0F {condition:02X}."
                )));
            }
        })
    }

    // ---------- execution ----------

    pub fn step(&mut self) -> Result<(), EmulatorError> {
        self.steps += 1;
        if self.steps > self.max_steps {
            return Err(EmulatorError(
                "Step limit exceeded: the program probably does not terminate.".to_string(),
            ));
        }

        let opcode = self.fetch8()?;

        if (0xB0..=0xB7).contains(&opcode) {
            // MOV r8, imm8
            let value = u16::from(self.fetch8()?);
            self.set8(usize::from(opcode - 0xB0), value);
            return Ok(());
        }

        if (0xB8..=0xBF).contains(&opcode) {
            // MOV r16, imm16
            let value = self.fetch16()?;
            self.set16(usize::from(opcode - 0xB8), value);
            return Ok(());
        }

        match opcode {
            0xA1 => {
                // MOV AX, [disp16]
                let address = self.fetch16()?;
                let value = self.read_operand(Operand::Mem(Segment::Data, address), true);
                self.set16(0, value);
            }
            0xA3 => {
                // MOV [disp16], AX
                let address = self.fetch16()?;
                self.write_operand(Operand::Mem(Segment::Data, address), self.get16(0), true);
            }
            0x88 | 0x89 => {
                // MOV r/m, reg
                let wide = opcode == 0x89;
                let (reg, destination) = self.decode_modrm(wide)?;
                let value = self.read_operand(Operand::Reg(usize::from(reg)), wide);
                self.write_operand(destination, value, wide);
            }
            0x8A | 0x8B => {
                // MOV reg, r/m
                let wide = opcode == 0x8B;
                let (reg, source) = self.decode_modrm(wide)?;
                let value = self.read_operand(source, wide);
                self.write_operand(Operand::Reg(usize::from(reg)), value, wide);
            }
            0xC6 | 0xC7 => {
                // MOV r/m, imm
                let wide = opcode == 0xC7;
                let (_, destination) = self.decode_modrm(wide)?;
                let immediate = if wide {
                    self.fetch16()?
                } else {
                    u16::from(self.fetch8()?)
                };
                self.write_operand(destination, immediate, wide);
            }
            0x01 | 0x03 | 0x29 | 0x2B | 0x39 | 0x3B => {
                let operation = match opcode {
                    0x01 | 0x03 => "ADD",
                    0x29 | 0x2B => "SUB",
                    _ => "CMP",
                };
                let (reg, rm) = self.decode_modrm(true)?;

                if matches!(opcode, 0x01 | 0x29 | 0x39) {
                    // r/m, reg
                    let source = self.get16(usize::from(reg));
                    self.apply_alu(operation, rm, source, true);
                } else {
                    // reg, r/m
                    let source = self.read_operand(rm, true);
                    self.apply_alu(operation, Operand::Reg(usize::from(reg)), source, true);
                }
            }
            0x05 | 0x0D | 0x2D | 0x3D => {
                let operation = match opcode {
                    0x05 => "ADD",
                    0x0D | 0x2D => "SUB",
                    _ => "CMP",
                };
                // 0x0D is OR in real x86 and is not emitted; keep the table explicit.
                let immediate = self.fetch16()?;
                self.apply_alu(operation, Operand::Reg(0), immediate, true);
            }
            0x80 | 0x81 | 0x83 => {
                let wide = opcode != 0x80;
                let (group, destination) = self.decode_modrm(wide)?;
                let immediate = if opcode == 0x83 {
                    self.fetch_s8()? as u16
                } else if wide {
                    self.fetch16()?
                } else {
                    u16::from(self.fetch8()?)
                };
                let operation = match group {
                    0 => "ADD",
                    5 => "SUB",
                    7 => "CMP",
                    _ => {
                        return Err(EmulatorError(format!(
                            "Unsupported 80/81/83 group {group}."
                        )));
                    }
                };
                self.apply_alu(operation, destination, immediate, wide);
            }
            0xF6 | 0xF7 => {
                let wide = opcode == 0xF7;
                let (group, operand) = self.decode_modrm(wide)?;
                let source = self.read_operand(operand, wide);

                if group == 4 {
                    self.multiply(source, wide);
                } else if group == 6 {
                    self.divide(source, wide)?;
                } else {
                    return Err(EmulatorError(format!("Unsupported F6/F7 group {group}.")));
                }
            }
            0x50..=0x57 => {
                // PUSH reg
                let value = self.get16(usize::from(opcode - 0x50));
                self.push16(value);
            }
            0x58..=0x5F => {
                // POP reg
                let value = self.pop16();
                self.set16(usize::from(opcode - 0x58), value);
            }
            0xE8 => {
                // CALL rel16
                let relative = self.fetch_s16()?;
                self.push16(self.ip as u16);
                self.ip = ((self.ip as i32 + relative) & 0xFFFF) as usize;
            }
            0xE9 => {
                // JMP rel16
                let relative = self.fetch_s16()?;
                self.ip = ((self.ip as i32 + relative) & 0xFFFF) as usize;
            }
            0x0F => {
                let condition = self.fetch8()?;
                let relative = self.fetch_s16()?;
                if self.jump_taken(condition)? {
                    self.ip = ((self.ip as i32 + relative) & 0xFFFF) as usize;
                }
            }
            0xCD => {
                // INT imm8
                let interrupt = self.fetch8()?;
                if interrupt == 0x21 && self.get8(REG8_INDEX[4]) == 0x02 {
                    self.output.push(char::from(self.get8(REG8_INDEX[2]) as u8));
                } else {
                    return Err(EmulatorError(format!(
                        "Unsupported interrupt INT {interrupt:02X}."
                    )));
                }
            }
            0xF4 => {
                self.halted = true;
            }
            0xC3 => {
                // RET
                self.ip = usize::from(self.pop16());
            }
            0x90 => {
                // NOP
            }
            _ => {
                return Err(EmulatorError(format!(
                    "Unsupported opcode {opcode:02X} at IP {:04X}.",
                    self.ip - 1
                )));
            }
        }

        Ok(())
    }

    fn multiply(&mut self, source: u16, wide: bool) {
        let ax = REG_INDEX[0];
        let dx = REG_INDEX[2];

        if wide {
            let result = u32::from(self.get16(ax)) * u32::from(source);
            self.set16(dx, (result >> 16) as u16);
            self.set16(ax, result as u16);
            self.flags.carry = (result >> 16) != 0;
            self.flags.zero = result == 0;
        } else {
            let result = u32::from(self.get8(REG8_INDEX[0])) * u32::from(source);
            self.set16(ax, result as u16);
            self.flags.carry = (result >> 8) != 0;
            self.flags.zero = result == 0;
        }

        self.flags.overflow = self.flags.carry;
        self.flags.sign = false;
    }

    fn divide(&mut self, source: u16, wide: bool) -> Result<(), EmulatorError> {
        if source == 0 {
            return Err(EmulatorError("Division by zero.".to_string()));
        }

        let ax = REG_INDEX[0];
        let dx = REG_INDEX[2];

        if wide {
            let dividend = (u32::from(self.get16(dx)) << 16) | u32::from(self.get16(ax));
            let quotient = dividend / u32::from(source);
            let remainder = dividend % u32::from(source);

            if quotient > 0xFFFF {
                return Err(EmulatorError("DIV overflow.".to_string()));
            }

            self.set16(ax, quotient as u16);
            self.set16(dx, remainder as u16);
        } else {
            let dividend = u32::from(self.get16(ax));
            let quotient = dividend / u32::from(source);
            let remainder = dividend % u32::from(source);

            if quotient > 0xFF {
                return Err(EmulatorError("DIV overflow.".to_string()));
            }

            self.set8(REG8_INDEX[0], quotient as u16);
            self.set8(REG8_INDEX[4], remainder as u16);
        }

        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::codegen::panel_row;

    fn code_row(bytes: &[u8]) -> PanelRow {
        panel_row(0, bytes, "")
    }

    fn machine(bytes: &[u8]) -> Emulator {
        Emulator::new(&[], &[code_row(bytes)]).expect("emulator")
    }

    #[test]
    fn mov_and_add_leave_the_result_in_ax() {
        let mut emulator = machine(&[
            0xB8, 0x07, 0x00, // MOV AX, 7
            0x05, 0x23, 0x00, // ADD AX, 35
            0xA3, 0x00, 0x00, // MOV [0], AX
            0xF4, // HLT
        ]);

        emulator.run().expect("run");

        assert_eq!(emulator.read_variable(0, true), 42);
        assert_eq!(emulator.steps(), 4);
    }

    #[test]
    fn push_and_pop_round_trip() {
        let mut emulator = machine(&[
            0xB8, 0x2A, 0x00, // MOV AX, 42
            0x50, // PUSH AX
            0x58, // POP AX
            0xA3, 0x00, 0x00, // MOV [0], AX
            0xF4, // HLT
        ]);

        emulator.run().expect("run");

        assert_eq!(emulator.read_variable(0, true), 42);
    }

    #[test]
    fn bp_relative_read_uses_the_stack_segment() {
        let mut emulator = machine(&[
            0xB8, 0x34, 0x12, // MOV AX, 1234H
            0x50, // PUSH AX: the argument
            0xE8, 0x00, 0x00, // CALL +0: pushes the return address
            0x89, 0xE5, // MOV BP, SP
            0x8B, 0x46, 0x02, // MOV AX, [BP+2]: the argument
            0xA3, 0x00, 0x00, // MOV [0], AX
            0xF4, // HLT
        ]);

        emulator.run().expect("run");

        assert_eq!(emulator.read_variable(0, true), 0x1234);
    }

    #[test]
    fn print_uses_int_21h() {
        let mut emulator = machine(&[
            0xB2, b'A', // MOV DL, 'A'
            0xB4, 0x02, // MOV AH, 02H
            0xCD, 0x21, // INT 21H
            0xF4, // HLT
        ]);

        assert_eq!(emulator.run().expect("run"), "A");
    }

    #[test]
    fn the_step_limit_stops_an_endless_program() {
        let mut emulator = machine(&[0xE9, 0xFD, 0xFF]); // JMP to itself
        emulator.set_max_steps(10);

        let error = emulator.run().expect_err("step limit");

        assert!(error.0.contains("Step limit"));
    }

    #[test]
    fn division_by_zero_is_an_error() {
        let mut emulator = machine(&[0xF7, 0xF3]); // DIV BX, BX = 0

        let error = emulator.run().expect_err("division by zero");

        assert!(error.0.contains("Division by zero"));
    }

    #[test]
    fn an_unsupported_opcode_is_an_error() {
        let mut emulator = machine(&[0xCC]); // INT3 is not emitted

        let error = emulator.run().expect_err("unsupported opcode");

        assert!(error.0.contains("Unsupported opcode CC"));
    }

    #[test]
    fn compact_hex_is_accepted() {
        let row = PanelRow {
            address: String::new(),
            content: String::new(),
            hex: "B80700F4".to_string(),
            text: String::new(),
        };

        let mut emulator = Emulator::new(&[], &[row]).expect("compact hex");
        emulator.run().expect("run");

        assert_eq!(emulator.steps(), 2);
    }

    #[test]
    fn odd_hex_is_rejected() {
        let row = PanelRow {
            address: String::new(),
            content: String::new(),
            hex: "ABC".to_string(),
            text: String::new(),
        };

        let error = match Emulator::new(&[], &[row]) {
            Ok(_) => panic!("odd hex was accepted"),
            Err(error) => error,
        };

        assert!(error.0.contains("odd number"));
    }
}
