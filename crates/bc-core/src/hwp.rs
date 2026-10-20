//! HWP (Hangul Word Processor 5) import's reader step (spec B27 section 3): every stream of the compound file's
//! BodyText storage, in the storage's order, written as text: each byte as two lower-case hex digits and a space.
//! No record, compression, character or style handling is done; that is the import's behaviour as specified, which
//! makes an HWP document come in as hex text. The step never fails: a file or storage that cannot be read gives no
//! text.

use std::io::Read;

/// The BodyText streams as hex text ("%02x " per byte).
pub fn body_text_hex(bytes: &[u8]) -> Vec<u8> {
    let mut out = Vec::new();
    let Ok(mut file) = cfb::CompoundFile::open(std::io::Cursor::new(bytes)) else { return out };
    // INFERENCE (STILL UNKNOWN B27 8): the storage's order is the directory tree's order (by name length, then by
    // the name in capitals), which is the order the compound file reader enumerates in; Section0 .. Section9,
    // Section10 ...
    let Ok(entries) = file.read_storage("/BodyText") else { return out };
    let streams: Vec<String> = entries.filter(|e| e.is_stream()).map(|e| e.path().to_string_lossy().into_owned()).collect();
    const HEX: &[u8; 16] = b"0123456789abcdef";
    for path in streams {
        let Ok(mut stream) = file.open_stream(&path) else { continue };
        // The stream read 2048 bytes at a time, each piece written out as it comes.
        let mut piece = [0u8; 2048];
        while let Ok(n) = stream.read(&mut piece) {
            if n == 0 {
                break;
            }
            out.reserve(3 * n);
            for &b in &piece[..n] {
                out.extend_from_slice(&[HEX[(b >> 4) as usize], HEX[(b & 15) as usize], b' ']);
            }
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A small HWP 5 compound file (tests/samples/sample.hwp): the summary stream and BodyText with two sections.
    #[test]
    #[ignore]
    fn write_sample() {
        std::fs::write(concat!(env!("CARGO_MANIFEST_DIR"), "/tests/samples/sample.hwp"), sample()).unwrap();
    }

    fn sample() -> Vec<u8> {
        use std::io::Write;
        let mut file = cfb::CompoundFile::create(std::io::Cursor::new(Vec::new())).unwrap();
        file.create_stream("/\u{5}HwpSummaryInformation").unwrap().write_all(b"summary").unwrap();
        file.create_stream("/FileHeader").unwrap().write_all(b"HWP Document File").unwrap();
        file.create_storage("/BodyText").unwrap();
        file.create_stream("/BodyText/Section1").unwrap().write_all(&[0xAB, 0x00]).unwrap();
        file.create_stream("/BodyText/Section0").unwrap().write_all(&[0x01, 0xFF, 0x7a]).unwrap();
        file.flush().unwrap();
        file.into_inner().into_inner()
    }

    #[test]
    fn hwp_body_text_as_hex() {
        let bytes = include_bytes!("../tests/samples/sample.hwp");
        assert_eq!(crate::filekind::detect("letter.bin", bytes), crate::filekind::FileKind::Hangul);
        assert_eq!(body_text_hex(bytes), b"01 ff 7a ab 00 ");
        // Not a compound file, or no BodyText: no text, and no failure.
        assert!(body_text_hex(b"HWP Document File V3.00").is_empty());
    }
}
