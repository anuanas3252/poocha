use poocha_core::terminal::Terminal;

const SEEDS: [u64; 64] = [
    0x0000_0000_0000_0001,
    0x9E37_79B9_7F4A_7C15,
    0xD1B5_4A32_D192_ED03,
    0x2545_F491_4F6C_DD1D,
    0x0123_4567_89AB_CDEF,
    0xFEDC_BA98_7654_3210,
    0x0000_0000_0000_0007,
    0x0000_0000_0000_000B,
    0x0000_0000_0000_000D,
    0x0000_0000_0000_0011,
    0x0000_0000_0000_0013,
    0x0000_0000_0000_0017,
    0x0000_0000_0000_001D,
    0x0000_0000_0000_001F,
    0x0000_0000_0000_0025,
    0x0000_0000_0000_0029,
    0x0000_0000_0000_002B,
    0x0000_0000_0000_002F,
    0x0000_0000_0000_0035,
    0x0000_0000_0000_003B,
    0x0000_0000_0000_003D,
    0x0000_0000_0000_0043,
    0x0000_0000_0000_0047,
    0x0000_0000_0000_0049,
    0x0000_0000_0000_004F,
    0x0000_0000_0000_0053,
    0x0000_0000_0000_0059,
    0x0000_0000_0000_0061,
    0x0000_0000_0000_0065,
    0x0000_0000_0000_0067,
    0x0000_0000_0000_006B,
    0x0000_0000_0000_006D,
    0x0000_0000_0000_0071,
    0x0000_0000_0000_007F,
    0x0000_0000_0000_0083,
    0x0000_0000_0000_0089,
    0x0000_0000_0000_008B,
    0x0000_0000_0000_0095,
    0x0000_0000_0000_0097,
    0x0000_0000_0000_00A1,
    0x0000_0000_0000_00A7,
    0x0000_0000_0000_00AD,
    0x0000_0000_0000_00B3,
    0x0000_0000_0000_00B5,
    0x0000_0000_0000_00BF,
    0x0000_0000_0000_00C1,
    0x0000_0000_0000_00C7,
    0x0000_0000_0000_00D3,
    0x0000_0000_0000_00DF,
    0x0000_0000_0000_00E3,
    0x0000_0000_0000_00E5,
    0x0000_0000_0000_00EF,
    0x0000_0000_0000_00F1,
    0x0000_0000_0000_00FB,
    0x0000_0000_0000_0101,
    0x0000_0000_0000_0107,
    0x0000_0000_0000_010D,
    0x0000_0000_0000_010F,
    0x0000_0000_0000_0115,
    0x0000_0000_0000_011B,
    0x0000_0000_0000_0125,
    0x0000_0000_0000_0133,
    0x0000_0000_0000_0137,
    0x0000_0000_0000_0139,
];

#[test]
fn deterministic_random_input_never_panics() {
    for seed in SEEDS {
        let mut random = Random::new(seed);
        let mut terminal = Terminal::new(12, 40, 100);
        for _ in 0..64 {
            let input_len = 1 + random.next_usize(256);
            let input = random.input(input_len);
            let result = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
                terminal.feed(&input, random.next() % 10_000);
            }));
            assert!(
                result.is_ok(),
                "panic with seed {seed:#x} and input {input:?}"
            );
            let cursor = terminal.screens().active().cursor();
            assert!(cursor.row < terminal.screens().active().rows());
            assert!(cursor.col < terminal.screens().active().cols());
        }
    }
}

struct Random(u64);

impl Random {
    fn new(seed: u64) -> Self {
        Self(seed)
    }

    fn next(&mut self) -> u64 {
        self.0 ^= self.0 << 13;
        self.0 ^= self.0 >> 7;
        self.0 ^= self.0 << 17;
        self.0
    }

    fn next_usize(&mut self, limit: usize) -> usize {
        (self.next() % limit as u64) as usize
    }

    fn input(&mut self, len: usize) -> Vec<u8> {
        let mut result = Vec::with_capacity(len * 4);
        for _ in 0..len {
            match self.next_usize(10) {
                0 => result.push(b'\x1b'),
                1 => result.extend_from_slice(b"\x1b["),
                2 => result.extend_from_slice(b"\x1b]133;A\x07"),
                3 => result.extend_from_slice(b"\x1bP$qm\x1b\\"),
                4 => result.extend_from_slice("é猫😄".as_bytes()),
                5 => result.extend_from_slice(&[0x30 + (self.next_usize(10) as u8), b';']),
                _ => result.push(self.next() as u8),
            }
        }
        result
    }
}
