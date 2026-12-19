// /home/ilya/zeta-pack/src/lib.rs
use std::fs::File;
use std::io::{self, BufReader, Read};
use std::path::Path;
use zstd::stream::read::Decoder;

pub struct ZpackReader<'a> {
    decoder: Decoder<'a, BufReader<File>>,
    enc_buf: Vec<u8>,
    raw_chunk: Vec<u8>,
    raw_pos: usize,
    f64_buf: Vec<f64>,
}

impl<'a> ZpackReader<'a> {
    pub fn open<P: AsRef<Path>>(path: P) -> io::Result<Self> {
        let file = File::open(path)?;
        let decoder = Decoder::new(file)?;

        Ok(Self {
            decoder,
            enc_buf: Vec::new(),
            raw_chunk: Vec::new(),
            raw_pos: 0,
            f64_buf: Vec::new(),
        })
    }

    /// Декодирует следующий 16-МБ чанк `delta + byte-shuffle` во внутренний байтовый буфер.
    fn fill_next_raw_chunk(&mut self) -> io::Result<bool> {
        let mut len_buf = [0u8; 8];
        match self.decoder.read_exact(&mut len_buf) {
            Ok(()) => {}
            Err(e) if e.kind() == io::ErrorKind::UnexpectedEof => return Ok(false),
            Err(e) => return Err(e),
        }

        let chunk_bytes = u64::from_le_bytes(len_buf) as usize;
        self.enc_buf.resize(chunk_bytes, 0);
        self.decoder.read_exact(&mut self.enc_buf)?;

        let n = chunk_bytes / 8;
        let rem = chunk_bytes % 8;
        self.raw_chunk.resize(chunk_bytes, 0);

        let mut prev: u64 = 0;
        for i in 0..n {
            let mut bytes = [0u8; 8];
            for b in 0..8 {
                bytes[b] = self.enc_buf[b * n + i];
            }
            let delta = u64::from_le_bytes(bytes);
            let curr = prev.wrapping_add(delta);
            prev = curr;

            let offset = i * 8;
            self.raw_chunk[offset..offset + 8].copy_from_slice(&curr.to_le_bytes());
        }

        if rem > 0 {
            self.raw_chunk[n * 8..].copy_from_slice(&self.enc_buf[n * 8..]);
        }

        self.raw_pos = 0;
        Ok(true)
    }

    /// Читает ровно `dst.len()` декодированных байт поверх границ 16-МБ чанков.
    fn read_stream_exact(&mut self, mut dst: &mut [u8]) -> io::Result<bool> {
        let mut read_any = false;
        while !dst.is_empty() {
            if self.raw_pos >= self.raw_chunk.len() {
                if !self.fill_next_raw_chunk()? {
                    if !read_any {
                        return Ok(false);
                    }
                    return Err(io::Error::new(
                        io::ErrorKind::UnexpectedEof,
                        "Неожиданный конец потока внутри блока v7.1",
                    ));
                }
            }
            let avail = self.raw_chunk.len() - self.raw_pos;
            let to_copy = avail.min(dst.len());
            dst[..to_copy].copy_from_slice(&self.raw_chunk[self.raw_pos..self.raw_pos + to_copy]);
            self.raw_pos += to_copy;
            dst = &mut dst[to_copy..];
            read_any = true;
        }
        Ok(true)
    }

    /// Режим 1 (старый формат): чтение сырого непрерывного массива глобальных `f64` по 16 МБ.
    pub fn next_chunk(&mut self) -> io::Result<Option<&[f64]>> {
        if !self.fill_next_raw_chunk()? {
            return Ok(None);
        }
        let n = self.raw_chunk.len() / 8;
        self.f64_buf.resize(n, 0.0);
        for i in 0..n {
            let offset = i * 8;
            let bits = u64::from_le_bytes(self.raw_chunk[offset..offset + 8].try_into().unwrap());
            self.f64_buf[i] = f64::from_bits(bits);
        }
        self.raw_pos = self.raw_chunk.len();
        Ok(Some(&self.f64_buf))
    }

    /// Режим 2 (формат v7.1): чтение блока `(t_base, &[dt])`, где `dt` — относительное смещение от `t_base`.
    pub fn next_block(&mut self) -> io::Result<Option<(u64, &[f64])>> {
        let mut header_buf = [0u8; 16];
        if !self.read_stream_exact(&mut header_buf)? {
            return Ok(None);
        }

        let t_base = u64::from_le_bytes(header_buf[0..8].try_into().unwrap());
        let zero_count = u64::from_le_bytes(header_buf[8..16].try_into().unwrap()) as usize;

        let payload_bytes = zero_count * 8;
        let mut payload_buf = vec![0u8; payload_bytes];
        if !self.read_stream_exact(&mut payload_buf)? {
            return Err(io::Error::new(
                io::ErrorKind::UnexpectedEof,
                "Отсутствуют данные нулей после заголовка BlockHeader",
            ));
        }

        self.f64_buf.resize(zero_count, 0.0);
        for i in 0..zero_count {
            let offset = i * 8;
            let bits = u64::from_le_bytes(payload_buf[offset..offset + 8].try_into().unwrap());
            self.f64_buf[i] = f64::from_bits(bits);
        }

        Ok(Some((t_base, &self.f64_buf)))
    }
}
