//! Compatibility adapter for the shared bounded text decoder.
//!
//! The decoder implementation lives in `melodee-metadata` so API discovery and
//! local diagnostics apply identical BOM, UTF-16, UTF-8 and legacy rules.

/// Focused compatibility facade over the shared decoder.
#[derive(Debug, Clone, Copy, Default)]
pub struct SidecarTextDecoder;

impl SidecarTextDecoder {
    /// Decode bounded text through the shared implementation.
    ///
    /// # Errors
    /// Returns the shared decoding error for binary, malformed or ambiguous
    /// content.
    pub fn decode(bytes: &[u8]) -> Result<String, melodee_metadata::DecodeError> {
        melodee_metadata::decode(bytes).map(|decoded| decoded.text)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn delegates_utf8_utf16_and_cp1251_without_a_second_implementation() {
        assert_eq!(
            SidecarTextDecoder::decode(b"TITLE \"Hello\"").expect("utf8"),
            "TITLE \"Hello\""
        );
        let utf16: Vec<u8> = [0xFF, 0xFE]
            .into_iter()
            .chain("Привет".encode_utf16().flat_map(u16::to_le_bytes))
            .collect();
        assert_eq!(SidecarTextDecoder::decode(&utf16).expect("utf16"), "Привет");
        let cp1251 = [0xCF, 0xF0, 0xE8, 0xE2, 0xE5, 0xF2];
        assert_eq!(
            SidecarTextDecoder::decode(&cp1251).expect("cp1251"),
            "Привет"
        );
        assert!(SidecarTextDecoder::decode(&[0, 0, 1, 2]).is_err());
    }
}
