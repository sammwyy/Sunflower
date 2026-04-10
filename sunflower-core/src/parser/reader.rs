// Low-level big-endian byte reader used during class file parsing.

use crate::error::SunflowerError;

pub struct ByteReader<'a> {
    data: &'a [u8],
    pos: usize,
}

impl<'a> ByteReader<'a> {
    pub fn new(data: &'a [u8]) -> Self {
        Self { data, pos: 0 }
    }

    pub fn pos(&self) -> usize {
        self.pos
    }

    pub fn read_u8(&mut self) -> Result<u8, SunflowerError> {
        if self.pos >= self.data.len() {
            return Err(SunflowerError::UnexpectedEof);
        }
        let b = self.data[self.pos];
        self.pos += 1;
        Ok(b)
    }

    pub fn read_i8(&mut self) -> Result<i8, SunflowerError> {
        Ok(self.read_u8()? as i8)
    }

    pub fn read_u16(&mut self) -> Result<u16, SunflowerError> {
        let hi = self.read_u8()? as u16;
        let lo = self.read_u8()? as u16;
        Ok((hi << 8) | lo)
    }

    pub fn read_i16(&mut self) -> Result<i16, SunflowerError> {
        Ok(self.read_u16()? as i16)
    }

    pub fn read_u32(&mut self) -> Result<u32, SunflowerError> {
        let hi = self.read_u16()? as u32;
        let lo = self.read_u16()? as u32;
        Ok((hi << 16) | lo)
    }

    pub fn read_i32(&mut self) -> Result<i32, SunflowerError> {
        Ok(self.read_u32()? as i32)
    }

    pub fn read_u64(&mut self) -> Result<u64, SunflowerError> {
        let hi = self.read_u32()? as u64;
        let lo = self.read_u32()? as u64;
        Ok((hi << 32) | lo)
    }

    pub fn read_i64(&mut self) -> Result<i64, SunflowerError> {
        Ok(self.read_u64()? as i64)
    }

    pub fn read_bytes(&mut self, n: usize) -> Result<&'a [u8], SunflowerError> {
        if self.pos + n > self.data.len() {
            return Err(SunflowerError::UnexpectedEof);
        }
        let slice = &self.data[self.pos..self.pos + n];
        self.pos += n;
        Ok(slice)
    }

    /// Advances the cursor by `n` bytes without reading.
    pub fn skip(&mut self, n: usize) -> Result<(), SunflowerError> {
        if self.pos + n > self.data.len() {
            return Err(SunflowerError::UnexpectedEof);
        }
        self.pos += n;
        Ok(())
    }

    /// Returns a sub-reader for a region of `len` bytes starting at the current position.
    pub fn sub_reader(&mut self, len: usize) -> Result<ByteReader<'a>, SunflowerError> {
        if self.pos + len > self.data.len() {
            return Err(SunflowerError::UnexpectedEof);
        }
        let slice = &self.data[self.pos..self.pos + len];
        self.pos += len;
        Ok(ByteReader::new(slice))
    }

    /// Aligns the cursor to the next 4-byte boundary relative to `base`.
    pub fn align4(&mut self, base: usize) -> Result<(), SunflowerError> {
        let pad = (4 - ((self.pos - base) % 4)) % 4;
        self.skip(pad)
    }
}
