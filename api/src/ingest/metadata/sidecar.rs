//! Bounded sidecar text decoding including legacy single-byte encodings (ADR-0094).

/// Focused sidecar text decoder component.
#[derive(Debug, Clone, Copy, Default)]
pub struct SidecarTextDecoder;

impl SidecarTextDecoder {
    /// Decode bytes as UTF-8/UTF-16 with BOM/heuristic detection, falling back to
    /// legacy single-byte CP1251/Latin-1 mapping for invalid UTF-8 sidecars.
    #[must_use]
    pub fn decode(bytes: &[u8]) -> String {
        if let Some(rest) = bytes.strip_prefix(&[0xEF, 0xBB, 0xBF]) {
            return String::from_utf8_lossy(rest).into_owned();
        }
        let (utf16, little) = if let Some(rest) = bytes.strip_prefix(&[0xFF, 0xFE]) {
            (Some(rest), true)
        } else if let Some(rest) = bytes.strip_prefix(&[0xFE, 0xFF]) {
            (Some(rest), false)
        } else {
            (None, true)
        };
        if let Some(rest) = utf16 {
            if let Some(text) = decode_utf16(rest, little) {
                return text;
            }
        } else if bytes.len() >= 8 && bytes.len().is_multiple_of(2) {
            let even_zeros = bytes.iter().step_by(2).filter(|byte| **byte == 0).count();
            let odd_zeros = bytes
                .iter()
                .skip(1)
                .step_by(2)
                .filter(|byte| **byte == 0)
                .count();
            if even_zeros.max(odd_zeros) * 2 > bytes.len() / 2
                && let Some(text) = decode_utf16(bytes, odd_zeros >= even_zeros)
            {
                return text;
            }
        }
        match std::str::from_utf8(bytes) {
            Ok(text) => text.to_owned(),
            Err(_) => decode_legacy_single_byte(bytes),
        }
    }
}

fn decode_utf16(bytes: &[u8], little: bool) -> Option<String> {
    if !bytes.len().is_multiple_of(2) {
        return None;
    }
    let (pairs, _) = bytes.as_chunks::<2>();
    let units: Vec<u16> = pairs
        .iter()
        .map(|pair| {
            if little {
                u16::from_le_bytes(*pair)
            } else {
                u16::from_be_bytes(*pair)
            }
        })
        .collect();
    let text: String = char::decode_utf16(units)
        .map(|item| item.unwrap_or(char::REPLACEMENT_CHARACTER))
        .collect();
    let text = text.trim_start_matches('\u{feff}').to_owned();
    (!text.is_empty()).then_some(text)
}

/// CP1251 high-byte mapping (0x80..=0xFF); common for Cyrillic CUE/log sidecars.
const CP1251_HIGH: [char; 128] = [
    '\u{0402}', '\u{0403}', '\u{201a}', '\u{0453}', '\u{201e}', '\u{2026}', '\u{2020}', '\u{2021}',
    '\u{20ac}', '\u{2030}', '\u{0409}', '\u{2039}', '\u{040a}', '\u{040c}', '\u{040b}', '\u{040f}',
    '\u{0452}', '\u{2018}', '\u{2019}', '\u{201c}', '\u{201d}', '\u{2022}', '\u{2013}', '\u{2014}',
    '\u{fffd}', '\u{2122}', '\u{0459}', '\u{203a}', '\u{045a}', '\u{045c}', '\u{045b}', '\u{045f}',
    '\u{00a0}', '\u{040e}', '\u{045e}', '\u{0408}', '\u{00a4}', '\u{0490}', '\u{00a6}', '\u{00a7}',
    '\u{0401}', '\u{00a9}', '\u{0404}', '\u{00ab}', '\u{00ac}', '\u{00ad}', '\u{00ae}', '\u{0407}',
    '\u{00b0}', '\u{00b1}', '\u{0406}', '\u{0456}', '\u{0491}', '\u{00b5}', '\u{00b6}', '\u{00b7}',
    '\u{0451}', '\u{2116}', '\u{0454}', '\u{00bb}', '\u{0458}', '\u{0405}', '\u{0455}', '\u{0457}',
    '\u{0410}', '\u{0411}', '\u{0412}', '\u{0413}', '\u{0414}', '\u{0415}', '\u{0416}', '\u{0417}',
    '\u{0418}', '\u{0419}', '\u{041a}', '\u{041b}', '\u{041c}', '\u{041d}', '\u{041e}', '\u{041f}',
    '\u{0420}', '\u{0421}', '\u{0422}', '\u{0423}', '\u{0424}', '\u{0425}', '\u{0426}', '\u{0427}',
    '\u{0428}', '\u{0429}', '\u{042a}', '\u{042b}', '\u{042c}', '\u{042d}', '\u{042e}', '\u{042f}',
    '\u{0430}', '\u{0431}', '\u{0432}', '\u{0433}', '\u{0434}', '\u{0435}', '\u{0436}', '\u{0437}',
    '\u{0438}', '\u{0439}', '\u{043a}', '\u{043b}', '\u{043c}', '\u{043d}', '\u{043e}', '\u{043f}',
    '\u{0440}', '\u{0441}', '\u{0442}', '\u{0443}', '\u{0444}', '\u{0445}', '\u{0446}', '\u{0447}',
    '\u{0448}', '\u{0449}', '\u{044a}', '\u{044b}', '\u{044c}', '\u{044d}', '\u{044e}', '\u{044f}',
];

fn decode_legacy_single_byte(bytes: &[u8]) -> String {
    let mut out = String::with_capacity(bytes.len());
    for &byte in bytes {
        if byte < 0x80 {
            out.push(char::from(byte));
        } else {
            out.push(CP1251_HIGH[usize::from(byte - 0x80)]);
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn decodes_utf8_utf16_and_cp1251_cyrillic() {
        assert_eq!(
            SidecarTextDecoder::decode(b"TITLE \"Hello\""),
            "TITLE \"Hello\""
        );
        let utf16: Vec<u8> = [0xFF, 0xFE]
            .into_iter()
            .chain("Привет".encode_utf16().flat_map(u16::to_le_bytes))
            .collect();
        assert_eq!(SidecarTextDecoder::decode(&utf16), "Привет");
        // "Привет" in CP1251 bytes.
        let cp1251 = [0xCF, 0xF0, 0xE8, 0xE2, 0xE5, 0xF2];
        assert_eq!(SidecarTextDecoder::decode(&cp1251), "Привет");
    }
}
