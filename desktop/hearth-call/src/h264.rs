//! H.264 as the call wants it.

/// The same picture with every part behind a four-byte start code and without the parts nobody needs. The others put it
/// together that way after it travelled, and in an encrypted call a byte of difference before the picture's own data
/// leaves them unable to read it.
pub fn tidy(data: &[u8]) -> Vec<u8> {
    let mut out = Vec::with_capacity(data.len() + 32);
    let mut starts = vec![];
    let mut i = 0;
    while i + 3 < data.len() {
        // a start code can't begin at i, i + 1 or i + 2 when the third byte is more than 1
        if data[i + 2] > 1 {
            i += 3;
        } else if data[i..i + 3] == [0, 0, 1] {
            starts.push(i + 3);
            i += 3;
        } else {
            i += 1;
        }
    }
    for (n, &at) in starts.iter().enumerate() {
        let mut end = starts.get(n + 1).map_or(data.len(), |next| next - 3);
        while end > at && data[end - 1] == 0 {
            end -= 1; // the first zero of a longer start code, or padding
        }
        // 1 a picture, 5 a key picture, 7 and 8 what is needed to read them
        if end > at && matches!(data[at] & 31, 1 | 5 | 7 | 8) {
            out.extend([0, 0, 0, 1]);
            out.extend(&data[at..end]);
        }
    }
    out
}

/// Whether a key frame brings its own parameter sets.
pub fn has_header(data: &[u8]) -> bool {
    data.windows(4).take(256).any(|w| w[..3] == [0, 0, 1] && w[3] & 31 == 7)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_the_picture_is_left_behind_long_start_codes() {
        let data = [0, 0, 0, 1, 9, 16, 0, 0, 0, 1, 0x67, 5, 0, 0, 1, 0x68, 6, 0, 0, 1, 6, 7, 7, 0, 0, 1, 0x65, 0, 0, 3, 1, 8, 0];
        assert_eq!(tidy(&data), [0, 0, 0, 1, 0x67, 5, 0, 0, 0, 1, 0x68, 6, 0, 0, 0, 1, 0x65, 0, 0, 3, 1, 8]);
        assert!(has_header(&data) && !has_header(&[0, 0, 0, 1, 0x65, 1]));
    }
}
