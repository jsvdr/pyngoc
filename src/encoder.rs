// Encoder: one 16-bit x86 instruction -> its bytes (little endian).
// Operand: Reg("AX") · Mem(0x0000) · MemBase("BX", 2) · Imm(5)
// Format:  [opcode] [ModR/M] [displacement] [immediate]

/// Every shape an operand can have in the tables below.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Operand {
    Reg(&'static str),
    Mem(u16),
    MemBase(&'static str, i16),
    Imm(i32),
}

/// An operation that this table cannot encode.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct EncoderError(pub String);

impl std::fmt::Display for EncoderError {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        formatter.write_str(&self.0)
    }
}

impl std::error::Error for EncoderError {}

fn register(name: &str) -> Option<u8> {
    match name {
        "AX" => Some(0),
        "CX" => Some(1),
        "DX" => Some(2),
        "BX" => Some(3),
        "SP" => Some(4),
        "BP" => Some(5),
        "SI" => Some(6),
        "DI" => Some(7),
        "AL" => Some(0),
        "CL" => Some(1),
        "DL" => Some(2),
        "BL" => Some(3),
        "AH" => Some(4),
        "CH" => Some(5),
        "DH" => Some(6),
        "BH" => Some(7),
        _ => None,
    }
}

fn is_reg8(name: &str) -> bool {
    matches!(name, "AL" | "CL" | "DL" | "BL" | "AH" | "CH" | "DH" | "BH")
}

fn memory_base(name: &str) -> Option<u8> {
    match name {
        "BX" => Some(7),
        "BP" => Some(6),
        "SI" => Some(4),
        "DI" => Some(5),
        _ => None,
    }
}

fn alu_base(mnemonic: &str) -> Option<u8> {
    match mnemonic {
        "ADD" => Some(0x00),
        "SUB" => Some(0x28),
        "CMP" => Some(0x38),
        _ => None,
    }
}

fn group_f7(mnemonic: &str) -> Option<u8> {
    match mnemonic {
        "MUL" => Some(4),
        "DIV" => Some(6),
        _ => None,
    }
}

fn one_byte(mnemonic: &str) -> Option<u8> {
    match mnemonic {
        "HLT" => Some(0xF4),
        "RET" => Some(0xC3),
        _ => None,
    }
}

fn jump_opcode(mnemonic: &str) -> Option<u8> {
    match mnemonic {
        "JE" => Some(0x84),
        "JNE" => Some(0x85),
        "JB" => Some(0x82),
        "JAE" => Some(0x83),
        "JBE" => Some(0x86),
        "JA" => Some(0x87),
        _ => None,
    }
}

fn reg_code(operand: &Operand) -> Result<u8, EncoderError> {
    match operand {
        Operand::Reg(name) => {
            register(name).ok_or_else(|| EncoderError(format!("Cannot encode register {name}.")))
        }
        _ => Err(EncoderError("Expected a register operand.".to_string())),
    }
}

fn immediate(operand: &Operand) -> Result<i64, EncoderError> {
    match operand {
        Operand::Imm(value) => Ok(i64::from(*value)),
        _ => Err(EncoderError("Expected an immediate operand.".to_string())),
    }
}

pub fn bytes_of(value: i64, count: usize) -> Result<Vec<u8>, EncoderError> {
    let limit = 1i64 << (8 * count);

    // Signed or unsigned: the callers use both a small signed displacement
    // and an unsigned 16-bit address.
    if value < -(limit / 2) || value >= limit {
        return Err(EncoderError(format!(
            "Value {value} does not fit in {count} byte(s)."
        )));
    }

    Ok((0..count)
        .map(|index| (((value + limit) >> (8 * index)) & 0xFF) as u8)
        .collect())
}

fn modrm(mod_bits: u8, reg: u8, rm: u8) -> Vec<u8> {
    vec![(mod_bits << 6) | (reg << 3) | rm]
}

fn memory_operand(reg: u8, operand: &Operand) -> Result<Vec<u8>, EncoderError> {
    match operand {
        // [address]: mod 00, r/m 110
        Operand::Mem(address) => {
            let mut bytes = modrm(0b00, reg, 0b110);
            bytes.extend(bytes_of(i64::from(*address), 2)?);
            Ok(bytes)
        }
        Operand::MemBase(base, displacement) => {
            let rm = memory_base(base)
                .ok_or_else(|| EncoderError(format!("Cannot encode memory base {base}.")))?;
            let displacement = i64::from(*displacement);

            if (-128..=127).contains(&displacement) {
                let mut bytes = modrm(0b01, reg, rm);
                bytes.extend(bytes_of(displacement, 1)?);
                Ok(bytes)
            } else {
                let mut bytes = modrm(0b10, reg, rm);
                bytes.extend(bytes_of(displacement, 2)?);
                Ok(bytes)
            }
        }
        _ => Err(EncoderError("Expected a memory operand.".to_string())),
    }
}

fn modrm_operand(operand: &Operand, reg: u8) -> Result<Vec<u8>, EncoderError> {
    match operand {
        Operand::Reg(name) => {
            let rm = register(name)
                .ok_or_else(|| EncoderError(format!("Cannot encode register {name}.")))?;
            Ok(modrm(0b11, reg, rm))
        }
        _ => memory_operand(reg, operand),
    }
}

/// w = 0 if any operand is 8-bit, w = 1 if it is 16-bit.
fn width(operands: &[Operand]) -> u8 {
    if operands
        .iter()
        .any(|operand| matches!(operand, Operand::Reg(name) if is_reg8(name)))
    {
        0
    } else {
        1
    }
}

fn mov(destination: &Operand, source: &Operand) -> Result<Vec<u8>, EncoderError> {
    let w = width(&[destination.clone(), source.clone()]);

    if let Operand::Reg(destination_register) = destination {
        let destination_register = *destination_register;
        let destination_code = register(destination_register).ok_or_else(|| {
            EncoderError(format!("Cannot encode register {destination_register}."))
        })?;

        if let Operand::Imm(value) = source {
            // B0/B8 + register
            let mut bytes = vec![0xB0 + 8 * w + destination_code];
            bytes.extend(bytes_of(i64::from(*value), usize::from(1 + w))?);
            return Ok(bytes);
        }

        if let Operand::Reg(source_register) = source {
            let source_code = register(source_register).ok_or_else(|| {
                EncoderError(format!("Cannot encode register {source_register}."))
            })?;
            // 88/89: source in reg, destination in r/m
            let mut bytes = vec![0x88 + w];
            bytes.extend(modrm(0b11, source_code, destination_code));
            return Ok(bytes);
        }

        if destination_register == "AX" {
            if let Operand::Mem(address) = source {
                // A1: AX <- [address]
                let mut bytes = vec![0xA1];
                bytes.extend(bytes_of(i64::from(*address), 2)?);
                return Ok(bytes);
            }
        }

        // 8A/8B
        let mut bytes = vec![0x8A + w];
        bytes.extend(memory_operand(destination_code, source)?);
        return Ok(bytes);
    }

    if let Operand::Imm(value) = source {
        // C6/C7 /0
        let mut bytes = vec![0xC6 + w];
        bytes.extend(memory_operand(0, destination)?);
        bytes.extend(bytes_of(i64::from(*value), usize::from(1 + w))?);
        return Ok(bytes);
    }

    if let Operand::Reg(source_register) = source {
        if *source_register == "AX" {
            if let Operand::Mem(address) = destination {
                // A3: [address] <- AX
                let mut bytes = vec![0xA3];
                bytes.extend(bytes_of(i64::from(*address), 2)?);
                return Ok(bytes);
            }
        }

        let source_code = register(source_register)
            .ok_or_else(|| EncoderError(format!("Cannot encode register {source_register}.")))?;
        // 88/89
        let mut bytes = vec![0x88 + w];
        bytes.extend(memory_operand(source_code, destination)?);
        return Ok(bytes);
    }

    Err(EncoderError("Cannot encode MOV.".to_string()))
}

fn alu(
    mnemonic: &str,
    destination: &Operand,
    source: &Operand,
    force: Option<&str>,
) -> Result<Vec<u8>, EncoderError> {
    let base = alu_base(mnemonic)
        .ok_or_else(|| EncoderError(format!("Cannot encode instruction {mnemonic}.")))?;
    let w = width(&[destination.clone(), source.clone()]);

    if let Operand::Imm(value) = source {
        if let Operand::Reg(name) = destination {
            if register(name) == Some(0) {
                // AL / AX: short form
                let mut bytes = vec![base + 4 + w];
                bytes.extend(bytes_of(i64::from(*value), usize::from(1 + w))?);
                return Ok(bytes);
            }
        }

        if force == Some("imm8") {
            // 83: one-byte signed immediate
            let mut bytes = vec![0x83];
            bytes.extend(modrm_operand(destination, base >> 3)?);
            bytes.extend(bytes_of(i64::from(*value), 1)?);
            return Ok(bytes);
        }

        let mut bytes = vec![0x80 + w];
        bytes.extend(modrm_operand(destination, base >> 3)?);
        bytes.extend(bytes_of(i64::from(*value), usize::from(1 + w))?);
        return Ok(bytes);
    }

    if matches!(source, Operand::Mem(_) | Operand::MemBase(_, _)) {
        // reg, mem
        let destination_code = reg_code(destination)?;
        let mut bytes = vec![base + 2 + w];
        bytes.extend(memory_operand(destination_code, source)?);
        return Ok(bytes);
    }

    // r/m, reg
    let source_code = reg_code(source)?;
    let mut bytes = vec![base + w];
    bytes.extend(modrm_operand(destination, source_code)?);
    Ok(bytes)
}

pub fn encode(
    mnemonic: &str,
    operands: &[Operand],
    force: Option<&str>,
) -> Result<Vec<u8>, EncoderError> {
    let operand = |index: usize| -> Result<&Operand, EncoderError> {
        operands
            .get(index)
            .ok_or_else(|| EncoderError(format!("Missing operand for {mnemonic}.")))
    };

    if mnemonic == "MOV" {
        return mov(operand(0)?, operand(1)?);
    }

    if alu_base(mnemonic).is_some() {
        return alu(mnemonic, operand(0)?, operand(1)?, force);
    }

    if let Some(group) = group_f7(mnemonic) {
        let mut bytes = vec![0xF6 + width(&[operand(0)?.clone()])];
        bytes.extend(modrm_operand(operand(0)?, group)?);
        return Ok(bytes);
    }

    if mnemonic == "PUSH" || mnemonic == "POP" {
        let start = if mnemonic == "PUSH" { 0x50 } else { 0x58 };
        return Ok(vec![start + reg_code(operand(0)?)?]);
    }

    if mnemonic == "INT" {
        let mut bytes = vec![0xCD];
        bytes.extend(bytes_of(immediate(operand(0)?)?, 1)?);
        return Ok(bytes);
    }

    if let Some(opcode) = one_byte(mnemonic) {
        return Ok(vec![opcode]);
    }

    Err(EncoderError(format!(
        "Cannot encode instruction {mnemonic}."
    )))
}

/// Always near: CALL = E8 · JMP = E9 · Jcc = 0F + opcode, and rel16.
pub fn encode_jump(
    mnemonic: &str,
    destination: u16,
    position: u16,
) -> Result<Vec<u8>, EncoderError> {
    let opcode: Vec<u8> = if mnemonic == "CALL" {
        vec![0xE8]
    } else if mnemonic == "JMP" {
        vec![0xE9]
    } else {
        let condition = jump_opcode(mnemonic)
            .ok_or_else(|| EncoderError(format!("Cannot encode jump {mnemonic}.")))?;
        vec![0x0F, condition]
    };

    let relative = i64::from(destination) - (i64::from(position) + opcode.len() as i64 + 2);
    let mut bytes = opcode;
    bytes.extend(bytes_of(relative, 2)?);
    Ok(bytes)
}

pub fn jump_size(mnemonic: &str) -> usize {
    if mnemonic == "CALL" || mnemonic == "JMP" {
        3
    } else {
        4
    }
}
