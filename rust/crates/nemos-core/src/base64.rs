// Base64, the little Node's Buffer does for us (`Buffer.from(x, "base64")`, `toString("base64")`).
// No crate for this: the CLIs read their attachments from disk, and a screen capture is base64.

const ABC: &[u8; 64] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";

/// Decodes base64 like Node does: everything that is not a base64 character is ignored, and the data
/// ends at the first "=" (a truncated or slightly dirty string still gives what it can).
pub fn decode(input: &str) -> Vec<u8> {
    let mut out: Vec<u8> = Vec::with_capacity(input.len() / 4 * 3 + 3);
    let mut buf: u32 = 0;
    let mut bits: u32 = 0;
    for c in input.bytes() {
        let v = match c {
            b'A'..=b'Z' => c - b'A',
            b'a'..=b'z' => c - b'a' + 26,
            b'0'..=b'9' => c - b'0' + 52,
            b'+' => 62,
            b'/' => 63,
            b'=' => break,
            _ => continue,
        } as u32;
        buf = (buf << 6) | v;
        bits += 6;
        if bits >= 8 {
            bits -= 8;
            out.push(((buf >> bits) & 0xFF) as u8);
        }
    }
    out
}

pub fn encode(data: &[u8]) -> String {
    let mut out = String::with_capacity(data.len().div_ceil(3) * 4);
    for chunk in data.chunks(3) {
        let b1 = chunk[0] as u32;
        let b2 = *chunk.get(1).unwrap_or(&0) as u32;
        let b3 = *chunk.get(2).unwrap_or(&0) as u32;
        let n = (b1 << 16) | (b2 << 8) | b3;
        out.push(ABC[((n >> 18) & 63) as usize] as char);
        out.push(ABC[((n >> 12) & 63) as usize] as char);
        out.push(if chunk.len() > 1 {
            ABC[((n >> 6) & 63) as usize] as char
        } else {
            '='
        });
        out.push(if chunk.len() > 2 {
            ABC[(n & 63) as usize] as char
        } else {
            '='
        });
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn matches_the_known_vectors() {
        assert_eq!(encode(b"Bonjour"), "Qm9uam91cg==");
        assert_eq!(encode(b""), "");
        assert_eq!(encode(b"a"), "YQ==");
        assert_eq!(encode(b"ab"), "YWI=");
        assert_eq!(encode(b"abc"), "YWJj");
        assert_eq!(decode("Qm9uam91cg=="), b"Bonjour");
        assert_eq!(decode("YQ=="), b"a");
    }

    #[test]
    fn survives_a_dirty_string() {
        // what Node's Buffer.from(…, "base64") does with line breaks and trailing junk
        assert_eq!(decode("Qm9u\nam91cg=="), b"Bonjour");
        assert_eq!(decode("YQ=="), b"a");
        assert_eq!(decode("!!!"), b"");
    }

    #[test]
    fn round_trips_binary() {
        let data: Vec<u8> = (0u8..=255).collect();
        assert_eq!(decode(&encode(&data)), data);
    }
}
