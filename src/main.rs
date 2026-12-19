// /home/ilya/zeta-pack/src/main.rs
use std::env;
use std::io::{self, BufReader, BufWriter, Read, Write};
use std::process;

const CHUNK_ELEMENTS: usize = 2_097_152; // 16 МБ на блок (2M * 8 байт)
const CHUNK_BYTES: usize = CHUNK_ELEMENTS * 8;

fn delta_shuffle_encode(raw: &[u8], out: &mut Vec<u8>) {
    let n = raw.len() / 8;
    let rem = raw.len() % 8;
    out.resize(raw.len(), 0);

    let mut prev: u64 = 0;
    for i in 0..n {
        let offset = i * 8;
        let curr = u64::from_le_bytes(raw[offset..offset + 8].try_into().unwrap());
        let delta = curr.wrapping_sub(prev);
        prev = curr;

        let bytes = delta.to_le_bytes();
        for b in 0..8 {
            out[b * n + i] = bytes[b];
        }
    }

    if rem > 0 {
        out[n * 8..].copy_from_slice(&raw[n * 8..]);
    }
}

fn delta_shuffle_decode(encoded: &[u8], out: &mut Vec<u8>) {
    let n = encoded.len() / 8;
    let rem = encoded.len() % 8;
    out.resize(encoded.len(), 0);

    let mut prev: u64 = 0;
    for i in 0..n {
        let mut bytes = [0u8; 8];
        for b in 0..8 {
            bytes[b] = encoded[b * n + i];
        }
        let delta = u64::from_le_bytes(bytes);
        let curr = prev.wrapping_add(delta);
        prev = curr;

        let offset = i * 8;
        out[offset..offset + 8].copy_from_slice(&curr.to_le_bytes());
    }

    if rem > 0 {
        out[n * 8..].copy_from_slice(&encoded[n * 8..]);
    }
}

fn compress(level: i32, workers: u32) -> io::Result<()> {
    let stdin = io::stdin();
    let stdout = io::stdout();
    let mut reader = BufReader::with_capacity(CHUNK_BYTES, stdin.lock());
    let mut encoder = zstd::stream::write::Encoder::new(BufWriter::new(stdout.lock()), level)?;
    encoder.multithread(workers)?;

    let mut raw_buf = vec![0u8; CHUNK_BYTES];
    let mut proc_buf = Vec::with_capacity(CHUNK_BYTES);

    loop {
        let mut filled = 0;
        while filled < CHUNK_BYTES {
            let r = reader.read(&mut raw_buf[filled..])?;
            if r == 0 {
                break;
            }
            filled += r;
        }
        if filled == 0 {
            break;
        }

        delta_shuffle_encode(&raw_buf[..filled], &mut proc_buf);
        encoder.write_all(&(filled as u64).to_le_bytes())?;
        encoder.write_all(&proc_buf)?;
    }

    encoder.finish()?;
    Ok(())
}

fn decompress() -> io::Result<()> {
    let stdin = io::stdin();
    let stdout = io::stdout();
    let mut decoder = zstd::stream::read::Decoder::new(BufReader::new(stdin.lock()))?;
    let mut writer = BufWriter::with_capacity(CHUNK_BYTES, stdout.lock());

    let mut len_buf = [0u8; 8];
    let mut enc_buf = Vec::with_capacity(CHUNK_BYTES);
    let mut raw_buf = Vec::with_capacity(CHUNK_BYTES);

    loop {
        match decoder.read_exact(&mut len_buf) {
            Ok(()) => {}
            Err(e) if e.kind() == io::ErrorKind::UnexpectedEof => break,
            Err(e) => return Err(e),
        }

        let chunk_len = u64::from_le_bytes(len_buf) as usize;
        enc_buf.resize(chunk_len, 0);
        decoder.read_exact(&mut enc_buf)?;

        delta_shuffle_decode(&enc_buf, &mut raw_buf);
        writer.write_all(&raw_buf)?;
    }

    writer.flush()?;
    Ok(())
}

fn main() {
    let args: Vec<String> = env::args().collect();
    if args.len() < 2 {
        eprintln!("Использование: {} <compress [уровень] [потоки] | decompress>", args[0]);
        process::exit(1);
    }

    let res = match args[1].as_str() {
        "compress" => {
            let level: i32 = args.get(2).and_then(|s| s.parse().ok()).unwrap_or(3);
            let workers: u32 = args.get(3).and_then(|s| s.parse().ok()).unwrap_or(32);
            compress(level, workers)
        }
        "decompress" => decompress(),
        _ => {
            eprintln!("Неизвестная команда: {}", args[1]);
            process::exit(1);
        }
    };

    if let Err(e) = res {
        eprintln!("Ошибка ввода-вывода: {}", e);
        process::exit(1);
    }
}
