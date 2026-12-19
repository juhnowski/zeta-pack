// /home/ilya/zeta-pack/src/lib.rs
use std::fs::File;
use std::io::{self, BufReader, Read};
use std::path::Path;
use zstd::stream::read::Decoder;

pub struct ZpackReader<'a> {
    decoder: Decoder<'a, BufReader<File>>,
    enc_buf: Vec<u8>,
    f64_buf: Vec<f64>,
}

impl<'a> ZpackReader<'a> {
    pub fn open<P: AsRef<Path>>(path: P) -> io::Result<Self> {
        let file = File::open(path)?;
        let decoder = Decoder::new(file)?;

        Ok(Self {
            decoder,
            enc_buf: Vec::new(),
            f64_buf: Vec::new(),
        })
    }

    pub fn next_chunk(&mut self) -> io::Result<Option<&[f64]>> {
        let mut len_buf = [0u8; 8];
        match self.decoder.read_exact(&mut len_buf) {
            Ok(()) => {}
            Err(e) if e.kind() == io::ErrorKind::UnexpectedEof => return Ok(None),
            Err(e) => return Err(e),
        }

        let chunk_bytes = u64::from_le_bytes(len_buf) as usize;
        self.enc_buf.resize(chunk_bytes, 0);
        self.decoder.read_exact(&mut self.enc_buf)?;

        let n = chunk_bytes / 8;
        self.f64_buf.resize(n, 0.0);

        let mut prev: u64 = 0;
        for i in 0..n {
            let mut bytes = [0u8; 8];
            for b in 0..8 {
                bytes[b] = self.enc_buf[b * n + i];
            }
            let delta = u64::from_le_bytes(bytes);
            let curr = prev.wrapping_add(delta);
            prev = curr;
            self.f64_buf[i] = f64::from_bits(curr);
        }

        Ok(Some(&self.f64_buf))
    }
}
