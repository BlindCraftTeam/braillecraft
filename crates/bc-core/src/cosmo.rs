//! The hardware braille keyboard: the EBrailler Cosmo's keys as it sends them over its FTDI connection
//! (re/spec/B-batch/B30-B31-B39.md, B31; spec 04f section 2). Pure: the byte reader, the key data's character,
//! what each key does, and the command framing. The desktop program's reader thread (bc-desktop ftdi.rs) and the
//! browser's Web Serial reader feed bytes in and carry the actions out.

/// North American ASCII braille by dot pattern, in lower case: the reader's braille encoder table (FUN_00e68460,
/// dxwxBrailleEncoder bytes read at dxemb 0x104fd9d0).
pub const DOTS_TO_CHAR: &[u8; 64] = b" a1b'k2l@cif/msp\"e3h9o6r^djg>ntq,*5<-u8v.%[$+x!&;:4\\0z7(_?w]#y)=";

/// The FTDI device id the reader looks for unless the CosmoID setting gives another: vendor 0x0403, product 0xA6A7.
pub const DEFAULT_ID: u32 = 0x0403_a6a7;

/// What one byte from the device is (FUN_00e63470).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Byte {
    /// A whole key packet: FF, high byte, low byte, as kbdData.
    Key(u16),
    /// Part of a key packet so far.
    Packet,
    /// An answer to a command waiting: ACK 0x06, NAK 0x15 or answer data.
    Response(u8),
    /// "Ignoring unexpected byte received instead of ACK, NAK, or SOP".
    Ignored(u8),
}

/// The byte reader: 0xFF starts a key packet (whatever came before), the next two bytes are its data; any other
/// byte is a command's answer while one is waited for (`answer` bytes still to come), else ignored.
#[derive(Debug, Default)]
pub struct Reader {
    packet: Vec<u8>,
    in_packet: bool,
    /// Answer bytes still expected for the command sent last.
    pub answer: usize,
}

impl Reader {
    pub fn feed(&mut self, b: u8) -> Byte {
        if b == 0xff {
            self.packet.clear();
            self.in_packet = true;
            return Byte::Packet;
        }
        if self.in_packet {
            self.packet.push(b);
            if self.packet.len() < 2 {
                return Byte::Packet;
            }
            self.in_packet = false;
            return Byte::Key(u16::from(self.packet[0]) << 8 | u16::from(self.packet[1]));
        }
        if self.answer > 0 {
            self.answer -= 1;
            return Byte::Response(b);
        }
        Byte::Ignored(b)
    }
}

/// The character a key gives (FUN_00e63840): 0x0200 (the space bar) a space; data in the low six bits only, the cell
/// of those dots (bit n dot n + 1); anything else none ("sending without interpretation").
pub fn char_of(data: u16) -> Option<char> {
    match data {
        0x0200 => Some(' '),
        d if d & 0xffc0 == 0 => Some(DOTS_TO_CHAR[d as usize] as char),
        _ => None,
    }
}

/// A key the device sends as a key press.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Key {
    Up,
    Left,
    Down,
    Right,
    Tab,
    Escape,
    Back,
    Enter,
}

/// What a key does (FUN_007dd460 and FUN_007dd700).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Action {
    /// The character typed, as a key on the keyboard types it.
    Char(char),
    Key(Key),
    /// Alt+F: the File menu.
    AltF,
    /// A menu command by id.
    Command(i32),
    /// Nothing is sent.
    Nothing,
}

/// Whether the key goes to the active document's view rather than to the focus (FUN_007dd460): bit 0x100, unless
/// the active window is a dialog.
pub fn to_document(data: u16, dialog: bool) -> bool {
    !dialog && data & 0x100 != 0
}

/// What key `data` does. Outside a dialog, with bit 0x400 and not 0x100, a letter's dots are a Control chord:
/// `accelerator` gives the command with that Ctrl+letter shortcut and whether it can be chosen now; one that cannot
/// does nothing, and a letter with no such shortcut goes on to the table. The table (FUN_007dd700): space + dot 1
/// Up, space + dot 3 (and 0x4000) Left, space + dot 4 Down, space + dot 6 Right, space + dots 4 5 Tab, space + dots
/// 1-6 Escape, 0x4200 Backspace, 0x8000 Enter, 0x100 + f Alt+F, 0x400 + e File Emboss (1112), 0x400 + t File
/// Translate (1109); space + dot 2, dots 2 3, dot 5 or dots 5 6 nothing; any other key its character, if it has one.
/// INFERENCE: 0x4000 a backspace key, 0x8000 an enter key, 0x100 and 0x400 two command keys (there is no device
/// document).
pub fn action(data: u16, dialog: bool, accelerator: impl Fn(char) -> Option<(i32, bool)>) -> Action {
    if !dialog && data & 0x100 == 0 && data & 0x400 != 0 {
        // The first character whose cell has these dots: the upper case letter for a letter's cell.
        let c = crate::emboss::NA_CELLS[(data & 0x3f) as usize] as char;
        if c.is_ascii_uppercase() {
            if let Some((id, enabled)) = accelerator(c) {
                return if enabled { Action::Command(id) } else { Action::Nothing };
            }
        }
    }
    match data {
        0x201 => Action::Key(Key::Up),
        0x204 | 0x4000 => Action::Key(Key::Left),
        0x208 => Action::Key(Key::Down),
        0x220 => Action::Key(Key::Right),
        0x218 => Action::Key(Key::Tab),
        0x23f => Action::Key(Key::Escape),
        0x4200 => Action::Key(Key::Back),
        0x8000 => Action::Key(Key::Enter),
        0x10b => Action::AltF,
        0x411 => Action::Command(1112),
        0x41e => Action::Command(1109),
        0x202 | 0x206 | 0x210 | 0x230 => Action::Nothing,
        d => char_of(d).map_or(Action::Nothing, Action::Char),
    }
}

/// The command with a Ctrl+`letter` shortcut in the menus, by the command table.
pub fn ctrl_command(letter: char) -> Option<i32> {
    let want = format!("Ctrl+{}", letter.to_ascii_uppercase());
    crate::command_table::COMMANDS.iter().find(|c| c.shortcut == want).map(|c| c.id)
}

/// A command to the device (FUN_00e60f90): 00, the command, its data, FF; at most 63 bytes.
pub fn command(cmd: u8, data: &[u8]) -> Vec<u8> {
    let mut m = vec![0x00, cmd];
    m.extend(data.iter().take(60));
    m.push(0xff);
    m
}

/// The version command (6), sent once connected, and its answer length.
pub const VERSION: u8 = 6;
pub const VERSION_ANSWER: usize = 2;

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn cosmo_reader_packets() {
        let mut r = Reader::default();
        // Bytes outside a packet are ignored; a packet split anywhere still comes whole; FF starts over.
        assert_eq!(r.feed(0x41), Byte::Ignored(0x41));
        assert_eq!(r.feed(0xff), Byte::Packet);
        assert_eq!(r.feed(0x02), Byte::Packet);
        assert_eq!(r.feed(0xff), Byte::Packet);
        assert_eq!(r.feed(0x00), Byte::Packet);
        assert_eq!(r.feed(0x01), Byte::Key(0x0001));
        r.answer = 2;
        assert_eq!((r.feed(0x06), r.feed(0x10), r.feed(0x06)), (Byte::Response(0x06), Byte::Response(0x10), Byte::Ignored(0x06)));
        assert_eq!(command(VERSION, &[]), vec![0x00, 0x06, 0xff]);
    }

    #[test]
    fn cosmo_key_actions() {
        let none = |_: char| None;
        assert_eq!(char_of(0x200), Some(' '));
        assert_eq!(char_of(0x01), Some('a'));
        assert_eq!(char_of(0x3f), Some('='));
        assert_eq!(char_of(0x41), None);
        let table = [
            (0x201, Action::Key(Key::Up)),
            (0x204, Action::Key(Key::Left)),
            (0x4000, Action::Key(Key::Left)),
            (0x208, Action::Key(Key::Down)),
            (0x220, Action::Key(Key::Right)),
            (0x218, Action::Key(Key::Tab)),
            (0x23f, Action::Key(Key::Escape)),
            (0x4200, Action::Key(Key::Back)),
            (0x8000, Action::Key(Key::Enter)),
            (0x10b, Action::AltF),
            (0x411, Action::Command(1112)),
            (0x41e, Action::Command(1109)),
            (0x202, Action::Nothing),
            (0x206, Action::Nothing),
            (0x210, Action::Nothing),
            (0x230, Action::Nothing),
            (0x200, Action::Char(' ')),
            (0x07, Action::Char('l')),
            (0x1234, Action::Nothing),
        ];
        for (data, want) in table {
            assert_eq!(action(data, false, none), want, "{data:#x}");
            assert_eq!(action(data, true, none), want, "{data:#x} in a dialog");
        }
        // The Control chord: 0x400 + s (dots 2 3 4) with Ctrl+S enabled runs it; disabled, nothing; in a dialog or
        // with 0x100, no chord.
        assert_eq!(action(0x40e, false, |c| (c == 'S').then_some((1105, true))), Action::Command(1105));
        assert_eq!(action(0x40e, false, |c| (c == 'S').then_some((1105, false))), Action::Nothing);
        assert_eq!(action(0x40e, true, |_| Some((1105, true))), Action::Nothing);
        assert_eq!(action(0x50e, false, |_| Some((1105, true))), Action::Nothing);
        assert_eq!(ctrl_command('e'), Some(1112));
        assert_eq!(ctrl_command('t'), Some(1109));
        assert!(to_document(0x10b, false) && !to_document(0x10b, true) && !to_document(0x0b, false));
    }
}
