//! The wire format. A message is the object's id, then its size and opcode
//! in one word (size in the high 16 bits), then arguments in 32-bit words of
//! the host's byte order. A string is its length with the NUL, its bytes,
//! the NUL, then padding to four bytes; length 0 is a null string. An array
//! is its length, its bytes, then padding.

use crate::{Error, Result};

pub const HEADER: usize = 8;
/// The header's 16-bit size, rounded down to a word.
pub const MAX_MESSAGE: usize = 0xfffc;

/// One message to send.
pub struct Writer {
    buf: Vec<u8>,
    opcode: u16,
}

impl Writer {
    pub fn new(object: u32, opcode: u16) -> Writer {
        let mut buf = Vec::with_capacity(32);
        buf.extend_from_slice(&object.to_ne_bytes());
        buf.extend_from_slice(&[0; 4]);
        Writer { buf, opcode }
    }

    pub fn uint(mut self, v: u32) -> Writer {
        self.buf.extend_from_slice(&v.to_ne_bytes());
        self
    }

    pub fn int(self, v: i32) -> Writer {
        self.uint(v as u32)
    }

    pub fn string(mut self, s: &str) -> Writer {
        let len = s.len() + 1;
        self.buf.extend_from_slice(&(len as u32).to_ne_bytes());
        self.buf.extend_from_slice(s.as_bytes());
        self.buf.push(0);
        self.pad();
        self
    }

    pub fn array(mut self, bytes: &[u8]) -> Writer {
        self.buf
            .extend_from_slice(&(bytes.len() as u32).to_ne_bytes());
        self.buf.extend_from_slice(bytes);
        self.pad();
        self
    }

    fn pad(&mut self) {
        while self.buf.len() % 4 != 0 {
            self.buf.push(0);
        }
    }

    pub fn finish(mut self) -> Result<Vec<u8>> {
        let size = self.buf.len();
        if size > MAX_MESSAGE {
            return Err(Error::Invalid("message too long"));
        }
        let word = ((size as u32) << 16) | self.opcode as u32;
        self.buf[4..8].copy_from_slice(&word.to_ne_bytes());
        Ok(self.buf)
    }
}

/// A whole message read off the socket.
#[derive(Debug, Clone, PartialEq)]
pub struct Message {
    pub object: u32,
    pub opcode: u16,
    pub body: Vec<u8>,
}

/// The size of the message at the front of `buf`, once all of it is there.
/// A size that can't be right is an error: the stream can't be resynced.
pub fn whole(buf: &[u8]) -> Result<Option<usize>> {
    if buf.len() < HEADER {
        return Ok(None);
    }
    let word = u32::from_ne_bytes([buf[4], buf[5], buf[6], buf[7]]);
    let size = (word >> 16) as usize;
    if size < HEADER || size % 4 != 0 {
        return Err(Error::Invalid("bad message size"));
    }
    Ok((buf.len() >= size).then_some(size))
}

/// Splits one whole message off the front of `buf`.
pub fn split(buf: &[u8]) -> Result<Option<(Message, usize)>> {
    let Some(size) = whole(buf)? else {
        return Ok(None);
    };
    let object = u32::from_ne_bytes([buf[0], buf[1], buf[2], buf[3]]);
    let word = u32::from_ne_bytes([buf[4], buf[5], buf[6], buf[7]]);
    let m = Message {
        object,
        opcode: (word & 0xffff) as u16,
        body: buf[HEADER..size].to_vec(),
    };
    Ok(Some((m, size)))
}

/// Reads a message's arguments in order. Each read checks the body holds it.
pub struct Args<'a> {
    body: &'a [u8],
    pos: usize,
}

impl<'a> Args<'a> {
    pub fn new(body: &'a [u8]) -> Args<'a> {
        Args { body, pos: 0 }
    }

    pub fn uint(&mut self) -> Result<u32> {
        let end = self.pos + 4;
        let b = self
            .body
            .get(self.pos..end)
            .ok_or(Error::Invalid("argument past the end"))?;
        self.pos = end;
        Ok(u32::from_ne_bytes([b[0], b[1], b[2], b[3]]))
    }

    pub fn int(&mut self) -> Result<i32> {
        self.uint().map(|v| v as i32)
    }

    fn bytes(&mut self, len: usize) -> Result<&'a [u8]> {
        let padded = len.div_ceil(4) * 4;
        let end = self
            .pos
            .checked_add(padded)
            .filter(|&e| e <= self.body.len())
            .ok_or(Error::Invalid("argument past the end"))?;
        let b = &self.body[self.pos..self.pos + len];
        self.pos = end;
        Ok(b)
    }

    /// A string, None for a null one. Bytes that aren't UTF-8 become U+FFFD:
    /// titles come from apps.
    pub fn string(&mut self) -> Result<Option<String>> {
        let len = self.uint()? as usize;
        if len == 0 {
            return Ok(None);
        }
        let b = self.bytes(len)?;
        let (text, nul) = b.split_at(len - 1);
        if nul != [0] {
            return Err(Error::Invalid("string without its NUL"));
        }
        Ok(Some(String::from_utf8_lossy(text).into_owned()))
    }

    pub fn array(&mut self) -> Result<&'a [u8]> {
        let len = self.uint()? as usize;
        self.bytes(len)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn round_trip() {
        let m = Writer::new(7, 3)
            .uint(42)
            .int(-1)
            .string("hi")
            .array(&[1, 2, 3, 4, 5])
            .finish()
            .unwrap();
        assert_eq!(m.len(), 8 + 4 + 4 + 8 + 12);
        let (msg, n) = split(&m).unwrap().unwrap();
        assert_eq!(n, m.len());
        assert_eq!((msg.object, msg.opcode), (7, 3));
        let mut a = Args::new(&msg.body);
        assert_eq!(a.uint().unwrap(), 42);
        assert_eq!(a.int().unwrap(), -1);
        assert_eq!(a.string().unwrap().as_deref(), Some("hi"));
        assert_eq!(a.array().unwrap(), &[1, 2, 3, 4, 5]);
        assert!(a.uint().is_err());
    }

    #[test]
    fn a_partial_message_waits() {
        let m = Writer::new(1, 0).string("abcdef").finish().unwrap();
        assert!(split(&m[..m.len() - 1]).unwrap().is_none());
        assert!(split(&m[..4]).unwrap().is_none());
    }

    #[test]
    fn bad_sizes_and_strings_are_errors() {
        let mut m = Writer::new(1, 0).uint(1).finish().unwrap();
        m[4..8].copy_from_slice(&(6u32 << 16).to_ne_bytes());
        assert!(split(&m).is_err());
        // A string claiming more than the body.
        let m = Writer::new(1, 0).uint(100).finish().unwrap();
        let (msg, _) = split(&m).unwrap().unwrap();
        assert!(Args::new(&msg.body).string().is_err());
        // A string whose last byte isn't NUL.
        let m = Writer::new(1, 0)
            .uint(4)
            .uint(u32::from_ne_bytes(*b"abcd"))
            .finish()
            .unwrap();
        let (msg, _) = split(&m).unwrap().unwrap();
        assert!(Args::new(&msg.body).string().is_err());
        // A huge array length can't overflow the position.
        let m = Writer::new(1, 0).uint(u32::MAX).finish().unwrap();
        let (msg, _) = split(&m).unwrap().unwrap();
        assert!(Args::new(&msg.body).array().is_err());
    }

    #[test]
    fn null_strings_and_bad_utf8() {
        let m = Writer::new(1, 0).uint(0).finish().unwrap();
        let (msg, _) = split(&m).unwrap().unwrap();
        assert_eq!(Args::new(&msg.body).string().unwrap(), None);
        let m = Writer::new(1, 0)
            .uint(3)
            .uint(u32::from_ne_bytes([0xff, b'a', 0, 0]))
            .finish()
            .unwrap();
        let (msg, _) = split(&m).unwrap().unwrap();
        assert_eq!(
            Args::new(&msg.body).string().unwrap().as_deref(),
            Some("\u{fffd}a")
        );
    }
}
