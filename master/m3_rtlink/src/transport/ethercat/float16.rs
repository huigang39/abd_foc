pub fn decode(value: u16) -> f32 {
    let sign = u32::from(value & 0x8000) << 16;
    let mut exponent = u32::from((value >> 10) & 31);
    let mut fraction = u32::from(value & 1023);
    let bits = if exponent == 0 {
        if fraction == 0 {
            sign
        } else {
            exponent = 113;
            while fraction & 1024 == 0 {
                fraction <<= 1;
                exponent -= 1;
            }
            sign | exponent << 23 | (fraction & 1023) << 13
        }
    } else {
        sign | (if exponent == 31 { 255 } else { exponent + 112 }) << 23 | fraction << 13
    };
    f32::from_bits(bits)
}

pub fn encode(value: f32) -> u16 {
    let bits = value.to_bits();
    let sign = (bits >> 16) & 0x8000;
    let exponent = (bits >> 23) & 255;
    let fraction = bits & 0x7fffff;
    let magnitude = if exponent == 255 {
        0x7c00
            | if fraction != 0 {
                0x200 | fraction >> 13
            } else {
                0
            }
    } else if exponent >= 143 {
        0x7c00
    } else if exponent < 102 {
        0
    } else if exponent < 113 {
        let shift = 126 - exponent;
        let significand = fraction | 0x800000;
        (significand + ((1 << (shift - 1)) - 1) + ((significand >> shift) & 1)) >> shift
    } else {
        ((exponent - 112) << 10) + ((fraction + 0xfff + ((fraction >> 13) & 1)) >> 13)
    };
    (sign | magnitude) as u16
}
