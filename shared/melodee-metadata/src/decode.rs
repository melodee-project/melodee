//! Bounded decoding into text, with explicit confidence for inferred encodings.

/// How an input was decoded. A label is evidence, not a guarantee that the
/// producer intended that encoding; `assumed` records the difference.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Encoding {
    /// Valid UTF-8 without a byte-order mark.
    Utf8,
    /// UTF-8 with a byte-order mark.
    Utf8Bom,
    /// UTF-16 little endian, declared by a byte-order mark.
    Utf16LeBom,
    /// UTF-16 big endian, declared by a byte-order mark.
    Utf16BeBom,
    /// UTF-16 little endian inferred from byte distribution.
    Utf16LeInferred,
    /// UTF-16 big endian inferred from byte distribution.
    Utf16BeInferred,
    /// CP1251 selected from competing single-byte interpretations.
    Cp1251Assumed,
    /// CP1252 selected from competing single-byte interpretations.
    Cp1252Assumed,
    /// CP1251 and CP1252 decode every byte identically, so the content is
    /// unambiguous even though the code page label cannot be determined.
    LegacyShared,
}

impl Encoding {
    /// Stable report label.
    #[must_use]
    pub const fn label(self) -> &'static str {
        match self {
            Self::Utf8 => "UTF-8",
            Self::Utf8Bom => "UTF-8 BOM",
            Self::Utf16LeBom => "UTF-16 LE BOM",
            Self::Utf16BeBom => "UTF-16 BE BOM",
            Self::Utf16LeInferred => "UTF-16 LE inferred",
            Self::Utf16BeInferred => "UTF-16 BE inferred",
            Self::Cp1251Assumed => "CP1251 assumed",
            Self::Cp1252Assumed => "CP1252 assumed",
            Self::LegacyShared => "CP1251/CP1252 shared",
        }
    }

    /// True when the format identifies the encoding conclusively.
    #[must_use]
    pub const fn is_declared(self) -> bool {
        matches!(
            self,
            Self::Utf8 | Self::Utf8Bom | Self::Utf16LeBom | Self::Utf16BeBom
        )
    }
}

/// Successfully decoded text with its encoding evidence.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DecodedText {
    /// Decoded content with any leading BOM removed.
    pub text: String,
    /// Selected encoding.
    pub encoding: Encoding,
    /// Whether the selected encoding was inferred rather than declared.
    pub inferred: bool,
    /// Number of lines in the decoded text.
    pub lines: usize,
}

/// Byte-level evidence for a refused legacy single-byte decode.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct LegacyAmbiguity {
    /// Zero-based offset of the first byte whose CP1251 and CP1252 readings differ.
    pub offset: usize,
    /// One-based line number containing that byte.
    pub line: usize,
    /// Byte value at `offset`.
    pub byte: u8,
    /// Number of input bytes that decode differently under CP1251 and CP1252.
    pub differing_bytes: usize,
}

/// Why bounded text decoding could not safely produce values.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum DecodeError {
    /// The content looks binary rather than text.
    Binary,
    /// A declared UTF encoding is malformed.
    InvalidEncoding(&'static str),
    /// Legacy bytes decode differently under the competing single-byte code
    /// pages and neither reading is clearly more plausible.
    AmbiguousLegacy(LegacyAmbiguity),
}

/// Maximum bytes this decoder accepts. Callers apply the shared input limit
/// before calling it.
#[must_use]
pub fn looks_binary(bytes: &[u8]) -> bool {
    if bytes.is_empty() {
        return false;
    }
    let nuls = bytes.iter().filter(|byte| **byte == 0).count();
    // UTF-16 text contains NULs in alternating positions and is handled first.
    let even_zeros = bytes.iter().step_by(2).filter(|byte| **byte == 0).count();
    let odd_zeros = bytes
        .iter()
        .skip(1)
        .step_by(2)
        .filter(|byte| **byte == 0)
        .count();
    let blocks = bytes.len() / 2;
    let high = even_zeros.max(odd_zeros);
    let low = even_zeros.min(odd_zeros);
    let utf16_like =
        bytes.len() >= 4 && bytes.len().is_multiple_of(2) && high * 2 >= blocks && low * 4 < blocks;
    if utf16_like {
        return false;
    }
    if nuls > 0 {
        return true;
    }
    let controls = bytes
        .iter()
        .filter(|byte| **byte < 0x09 || (**byte > 0x0D && **byte < 0x20))
        .count();
    controls * 100 > bytes.len().saturating_mul(2)
}

/// Decode one bounded text input. Values are never produced from replacement
/// characters; a malformed declared encoding is an error.
///
/// # Errors
/// Returns [`DecodeError`] for binary or undecodable content.
pub fn decode(bytes: &[u8]) -> Result<DecodedText, DecodeError> {
    if let Some(rest) = bytes.strip_prefix(&[0xEF, 0xBB, 0xBF]) {
        let text = std::str::from_utf8(rest)
            .map_err(|_| DecodeError::InvalidEncoding("invalid UTF-8 after BOM"))?;
        return Ok(finish(text.to_owned(), Encoding::Utf8Bom, false));
    }
    if let Some(rest) = bytes.strip_prefix(&[0xFF, 0xFE]) {
        let text = decode_utf16(rest, true)?;
        return Ok(finish(text, Encoding::Utf16LeBom, false));
    }
    if let Some(rest) = bytes.strip_prefix(&[0xFE, 0xFF]) {
        let text = decode_utf16(rest, false)?;
        return Ok(finish(text, Encoding::Utf16BeBom, false));
    }
    if looks_binary(bytes) {
        return Err(DecodeError::Binary);
    }
    if let Some(text) = infer_utf16(bytes) {
        let little = text.1;
        return Ok(finish(
            text.0,
            if little {
                Encoding::Utf16LeInferred
            } else {
                Encoding::Utf16BeInferred
            },
            true,
        ));
    }
    if let Ok(text) = std::str::from_utf8(bytes) {
        return Ok(finish(text.to_owned(), Encoding::Utf8, false));
    }
    let cp1251 = decode_cp1251(bytes);
    let cp1252 = decode_cp1252(bytes);
    let (text, encoding) = if cp1251 == cp1252 {
        // Every high byte has the same reading in both code pages (for example
        // 0x96 is an en dash in both CP1251 and CP1252). There is no ambiguity
        // in the decoded content, only in the code-page label.
        (cp1251, Encoding::LegacyShared)
    } else {
        let left = plausibility(&cp1251);
        let right = plausibility(&cp1252);
        if (left.score >= 5 && left.score > right.score + 5)
            || (left.clean && left.score > 0 && right.score < 0 && left.score - right.score >= 3)
        {
            (cp1251, Encoding::Cp1251Assumed)
        } else if (right.score >= 5 && right.score > left.score + 5)
            || (right.clean && right.score > 0 && left.score < 0 && right.score - left.score >= 3)
        {
            (cp1252, Encoding::Cp1252Assumed)
        } else {
            return Err(DecodeError::AmbiguousLegacy(legacy_ambiguity(bytes)));
        }
    };
    Ok(finish(text, encoding, true))
}

fn finish(text: String, encoding: Encoding, inferred: bool) -> DecodedText {
    let text = text.trim_start_matches('\u{feff}').to_owned();
    let lines = if text.is_empty() {
        0
    } else {
        text.lines().count()
    };
    DecodedText {
        text,
        encoding,
        inferred,
        lines,
    }
}

fn infer_utf16(bytes: &[u8]) -> Option<(String, bool)> {
    if bytes.len() < 8 || !bytes.len().is_multiple_of(2) {
        return None;
    }
    let even_zeros = bytes.iter().step_by(2).filter(|byte| **byte == 0).count();
    let odd_zeros = bytes
        .iter()
        .skip(1)
        .step_by(2)
        .filter(|byte| **byte == 0)
        .count();
    let blocks = bytes.len() / 2;
    let little = if odd_zeros * 3 >= blocks {
        Some(true)
    } else if even_zeros * 3 >= blocks {
        Some(false)
    } else {
        None
    }?;
    decode_utf16(bytes, little).ok().map(|text| (text, little))
}

fn decode_utf16(bytes: &[u8], little: bool) -> Result<String, DecodeError> {
    if !bytes.len().is_multiple_of(2) {
        return Err(DecodeError::InvalidEncoding("odd-length UTF-16 input"));
    }
    let mut units = Vec::with_capacity(bytes.len() / 2);
    for pair in bytes.as_chunks::<2>().0 {
        units.push(if little {
            u16::from_le_bytes(*pair)
        } else {
            u16::from_be_bytes(*pair)
        });
    }
    let mut out = String::new();
    for character in char::decode_utf16(units) {
        out.push(character.map_err(|_| DecodeError::InvalidEncoding("unpaired UTF-16 surrogate"))?);
    }
    Ok(out)
}

struct Plausibility {
    score: i32,
    clean: bool,
}

/// Score candidate decodings by local script and letter consistency. It is a
/// deterministic heuristic, never presented as a probability.
fn plausibility(text: &str) -> Plausibility {
    let mut score = 0_i32;
    let mut clean = true;
    let mut latin_words = 0_i32;
    let mut cyrillic_words = 0_i32;
    let mut standalone_latin_ext = 0_i32;
    let mut standalone_cyrillic = 0_i32;
    for token in text.split(|character: char| {
        character.is_whitespace() || matches!(character, '"' | '/' | '\\' | ':' | '|' | ',')
    }) {
        let mut cyrillic = 0_i32;
        let mut cyrillic_common = 0_i32;
        let mut latin_extended = 0_i32;
        let mut latin = 0_i32;
        let mut other = 0_i32;
        let mut c1_controls = 0_i32;
        let mut typographic_punct = 0_i32;
        for character in token.chars() {
            if character.is_ascii_alphabetic() {
                latin += 1;
            } else if ('\u{0400}'..='\u{04FF}').contains(&character) {
                cyrillic += 1;
                if "оеаинтсрвл".contains(character.to_ascii_lowercase()) {
                    cyrillic_common += 1;
                }
            } else if character.is_alphabetic() {
                if ('\u{00C0}'..='\u{024F}').contains(&character) {
                    latin_extended += 1;
                } else {
                    other += 1;
                }
            } else if ('\u{0080}'..='\u{009F}').contains(&character) {
                c1_controls += 1;
            } else if matches!(
                character,
                '\u{2018}' | '\u{2019}' | '\u{201C}' | '\u{201D}' | '\u{2013}' | '\u{2014}'
            ) {
                typographic_punct += 1;
            }
        }
        let latin_any = latin > 0 || latin_extended > 0;
        let scripts = [cyrillic > 0, latin_any, other > 0]
            .into_iter()
            .filter(|present| *present)
            .count();
        if scripts > 1 {
            score -= 4;
            clean = false;
        }
        if cyrillic >= 2 && !latin_any && other == 0 {
            cyrillic_words += 1;
        } else if cyrillic == 1
            && !latin_any
            && other == 0
            && token
                .chars()
                .all(|c| !c.is_alphabetic() || ('\u{0430}'..='\u{045F}').contains(&c))
        {
            standalone_cyrillic += 1;
        }
        if latin >= 2 && cyrillic == 0 && other == 0 {
            latin_words += 1;
        } else if latin == 0
            && (1..=2).contains(&latin_extended)
            && cyrillic == 0
            && other == 0
            && token
                .chars()
                .all(|c| !c.is_alphabetic() || ('\u{00E0}'..='\u{00FF}').contains(&c))
        {
            standalone_latin_ext += 1;
        }
        if cyrillic >= 2 {
            score += cyrillic;
        }
        if latin == 0 {
            score += cyrillic_common;
        }
        if latin > 0 && latin_extended >= 1 && cyrillic == 0 && other == 0 {
            score += 2;
        } else if latin == 0 && latin_extended >= 3 {
            score -= 4;
        }
        if typographic_punct > 0 && latin_any && cyrillic == 0 {
            score += typographic_punct * 2;
        }
        if c1_controls > 0 {
            score -= c1_controls * 4;
            clean = false;
        }
        if other > 0 {
            score -= other * 2;
        }
    }
    if latin_words >= 2 && cyrillic_words == 0 {
        score += standalone_latin_ext * 2;
        if standalone_cyrillic > 0 {
            score -= standalone_cyrillic * 4;
            clean = false;
        }
    }
    Plausibility { score, clean }
}

fn decode_cp1251(bytes: &[u8]) -> String {
    bytes.iter().map(|&byte| cp1251_char(byte)).collect()
}

fn cp1251_char(byte: u8) -> char {
    if byte < 0x80 {
        char::from(byte)
    } else {
        CP1251_HIGH[usize::from(byte - 0x80)]
    }
}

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

fn decode_cp1252(bytes: &[u8]) -> String {
    bytes.iter().map(|&byte| cp1252_char(byte)).collect()
}

fn cp1252_char(byte: u8) -> char {
    match byte {
        0x00..=0x7F => char::from(byte),
        0x80..=0x9F => CP1252_C1[usize::from(byte - 0x80)],
        _ => char::from(byte),
    }
}

/// Locate the first byte whose CP1251 and CP1252 readings differ.
fn legacy_ambiguity(bytes: &[u8]) -> LegacyAmbiguity {
    let mut first = None;
    let mut differing_bytes = 0_usize;
    for (offset, &byte) in bytes.iter().enumerate() {
        if cp1251_char(byte) != cp1252_char(byte) {
            differing_bytes += 1;
            if first.is_none() {
                first = Some((offset, byte));
            }
        }
    }
    let (offset, byte) = first.unwrap_or((0, bytes.first().copied().unwrap_or(0)));
    let line = bytes[..offset]
        .iter()
        .filter(|&&value| value == b'\n')
        .count()
        + 1;
    LegacyAmbiguity {
        offset,
        line,
        byte,
        differing_bytes,
    }
}

const CP1252_C1: [char; 32] = [
    '\u{20ac}', '\u{0081}', '\u{201a}', '\u{0192}', '\u{201e}', '\u{2026}', '\u{2020}', '\u{2021}',
    '\u{02c6}', '\u{2030}', '\u{0160}', '\u{2039}', '\u{0152}', '\u{008d}', '\u{017d}', '\u{008f}',
    '\u{0090}', '\u{2018}', '\u{2019}', '\u{201c}', '\u{201d}', '\u{2022}', '\u{2013}', '\u{2014}',
    '\u{02dc}', '\u{2122}', '\u{0161}', '\u{203a}', '\u{0153}', '\u{009d}', '\u{017e}', '\u{0178}',
];

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn decodes_explicit_boms_and_inferred_utf16() {
        assert_eq!(decode(b"plain").expect("utf8").encoding, Encoding::Utf8);
        let le: Vec<u8> = [0xFF, 0xFE]
            .into_iter()
            .chain("Привет".encode_utf16().flat_map(u16::to_le_bytes))
            .collect();
        assert_eq!(decode(&le).expect("utf16").text, "Привет");
        let inferred: Vec<u8> = "Hello".encode_utf16().flat_map(u16::to_le_bytes).collect();
        assert_eq!(
            decode(&inferred).expect("inferred").encoding,
            Encoding::Utf16LeInferred
        );
    }

    #[test]
    fn refuses_binary_and_malformed_utf8_bom() {
        assert_eq!(decode(&[0, 0, 0, 1, 2, 3]), Err(DecodeError::Binary));
        assert!(matches!(
            decode(&[0xEF, 0xBB, 0xBF, 0xFF]),
            Err(DecodeError::InvalidEncoding(_))
        ));
    }

    #[test]
    fn refuses_to_guess_shift_jis_bytes_as_a_legacy_single_byte_code_page() {
        let shift_jis = [0x90, 0xC2, 0x82, 0xA2, 0x8A, 0x43];
        let Err(DecodeError::AmbiguousLegacy(ambiguity)) = decode(&shift_jis) else {
            panic!("shift_jis bytes must be refused");
        };
        assert_eq!(ambiguity.offset, 0);
        assert_eq!(ambiguity.byte, 0x90);
        assert_eq!(ambiguity.line, 1);
        assert!(ambiguity.differing_bytes >= 1);
    }

    #[test]
    fn accepts_bytes_that_decode_identically_in_cp1251_and_cp1252() {
        // 0x96 is U+2013 (en dash) in both legacy code pages, so the content
        // is unambiguous even though the code page label cannot be chosen.
        let bytes = b"REM COMMENT Coconut \x96 611 811 (Germany) by Mikka\r\n";
        let decoded = decode(bytes).expect("shared legacy bytes");
        assert_eq!(decoded.encoding, Encoding::LegacyShared);
        assert!(decoded.inferred);
        assert!(decoded.text.contains('–'));
    }

    #[test]
    fn still_refuses_legacy_bytes_that_differ_without_clear_evidence() {
        // 0xC0 is U+0410 in CP1251 and U+00C0 in CP1252; neither reading is
        // clearly more plausible in isolation.
        let bytes = b"TITLE \xC0\r\n";
        let Err(DecodeError::AmbiguousLegacy(ambiguity)) = decode(bytes) else {
            panic!("differing legacy bytes must stay ambiguous");
        };
        assert_eq!(ambiguity.offset, 6);
        assert_eq!(ambiguity.byte, 0xC0);
        assert_eq!(ambiguity.line, 1);
        assert_eq!(ambiguity.differing_bytes, 1);
    }

    #[test]
    fn reports_the_line_of_the_first_differing_byte() {
        let bytes = b"line one\r\nline two\r\nTITLE \xC0\r\n";
        let Err(DecodeError::AmbiguousLegacy(ambiguity)) = decode(bytes) else {
            panic!("differing legacy bytes must stay ambiguous");
        };
        assert_eq!(ambiguity.byte, 0xC0);
        assert_eq!(ambiguity.line, 3);
    }

    #[test]
    fn decodes_russian_cp1251_without_losing_letters() {
        let cp1251 = [0xCF, 0xF0, 0xE8, 0xE2, 0xE5, 0xF2];
        let decoded = decode(&cp1251).expect("legacy");
        assert_eq!(decoded.text, "Привет");
        assert!(decoded.inferred);
    }

    #[test]
    fn decodes_single_accented_latin_word_in_cp1252() {
        let absu = b"TITLE \"The Gold Torques Of Ul\xe1id\"\r\n";
        let decoded_absu = decode(absu).expect("cp1252 absu");
        assert_eq!(decoded_absu.encoding, Encoding::Cp1252Assumed);
        assert!(decoded_absu.text.contains("Uláid"));

        let teho = b"TITLE \"Anche lei per\xf2\"\r\n";
        let decoded_teho = decode(teho).expect("cp1252 teho");
        assert_eq!(decoded_teho.encoding, Encoding::Cp1252Assumed);
        assert!(decoded_teho.text.contains("però"));

        let standalone =
            b"PERFORMER \"Teho Teardo\"\r\nTITLE \"Il Passato \xe8 una Terra Straniera\"\r\n";
        let decoded_standalone = decode(standalone).expect("cp1252 standalone e-grave");
        assert_eq!(decoded_standalone.encoding, Encoding::Cp1252Assumed);
        assert!(decoded_standalone.text.contains("è una"));

        let noel = b"TITLE \"Les chansons de No\xebl\"\r\n";
        let decoded_noel = decode(noel).expect("cp1252 noel");
        assert_eq!(decoded_noel.encoding, Encoding::Cp1252Assumed);
        assert!(decoded_noel.text.contains("Noël"));
    }
}
