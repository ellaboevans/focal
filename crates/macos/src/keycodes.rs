//! macOS virtual key codes (ANSI layout positions) for our hotkey keys,
//! both ways: registering a hotkey, and recording one in Settings.

use focal_core::hotkey::Key;

const TABLE: &[(u32, Key)] = &[
    (0x00, Key::Char('a')), (0x01, Key::Char('s')), (0x02, Key::Char('d')), (0x03, Key::Char('f')),
    (0x04, Key::Char('h')), (0x05, Key::Char('g')), (0x06, Key::Char('z')), (0x07, Key::Char('x')),
    (0x08, Key::Char('c')), (0x09, Key::Char('v')), (0x0B, Key::Char('b')), (0x0C, Key::Char('q')),
    (0x0D, Key::Char('w')), (0x0E, Key::Char('e')), (0x0F, Key::Char('r')), (0x10, Key::Char('y')),
    (0x11, Key::Char('t')), (0x12, Key::Char('1')), (0x13, Key::Char('2')), (0x14, Key::Char('3')),
    (0x15, Key::Char('4')), (0x16, Key::Char('6')), (0x17, Key::Char('5')), (0x18, Key::Char('=')),
    (0x19, Key::Char('9')), (0x1A, Key::Char('7')), (0x1B, Key::Char('-')), (0x1C, Key::Char('8')),
    (0x1D, Key::Char('0')), (0x1E, Key::Char(']')), (0x1F, Key::Char('o')), (0x20, Key::Char('u')),
    (0x21, Key::Char('[')), (0x22, Key::Char('i')), (0x23, Key::Char('p')), (0x25, Key::Char('l')),
    (0x26, Key::Char('j')), (0x27, Key::Char('\'')), (0x28, Key::Char('k')), (0x29, Key::Char(';')),
    (0x2A, Key::Char('\\')), (0x2B, Key::Char(',')), (0x2C, Key::Char('/')), (0x2D, Key::Char('n')),
    (0x2E, Key::Char('m')), (0x2F, Key::Char('.')), (0x32, Key::Char('`')),
    (0x24, Key::Return), (0x30, Key::Tab), (0x31, Key::Space), (0x33, Key::Delete), (0x35, Key::Escape),
    (0x7B, Key::Left), (0x7C, Key::Right), (0x7D, Key::Down), (0x7E, Key::Up),
    (0x7A, Key::F(1)), (0x78, Key::F(2)), (0x63, Key::F(3)), (0x76, Key::F(4)), (0x60, Key::F(5)),
    (0x61, Key::F(6)), (0x62, Key::F(7)), (0x64, Key::F(8)), (0x65, Key::F(9)), (0x6D, Key::F(10)),
    (0x67, Key::F(11)), (0x6F, Key::F(12)), (0x69, Key::F(13)), (0x6B, Key::F(14)), (0x71, Key::F(15)),
    (0x6A, Key::F(16)), (0x40, Key::F(17)), (0x4F, Key::F(18)), (0x50, Key::F(19)), (0x5A, Key::F(20)),
];

pub fn key_code(key: Key) -> Option<u32> {
    TABLE.iter().find(|(_, k)| *k == key).map(|(c, _)| *c)
}

pub fn key_for_code(code: u32) -> Option<Key> {
    TABLE.iter().find(|(c, _)| *c == code).map(|(_, k)| *k)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn both_directions() {
        assert_eq!(key_code(Key::Char(',')), Some(0x2B));
        assert_eq!(key_code(Key::F(1)), Some(0x7A));
        assert_eq!(key_code(Key::F(0)), None);
        for (code, key) in TABLE {
            assert_eq!(key_for_code(*code), Some(*key));
            assert_eq!(key_code(*key), Some(*code));
        }
    }
}
