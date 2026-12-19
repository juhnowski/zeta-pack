// /home/ilya/zeta-pack/examples/analyze.rs
use std::env;
use std::io;
use zeta_pack::ZpackReader;

fn main() -> io::Result<()> {
    let path = env::args()
        .nth(1)
        .expect("Укажите путь к .zpack файлу: analyze <путь>");

    let mut reader = ZpackReader::open(&path)?;

    let mut total_zeros: u64 = 0;
    let mut prev_zero: Option<f64> = None;
    let mut min_gap = f64::INFINITY;
    let mut max_gap: f64 = 0.0;
    let mut non_monotonic_count: u64 = 0;

    while let Some(chunk) = reader.next_chunk()? {
        for &gamma in chunk {
            if let Some(prev) = prev_zero {
                let gap = gamma - prev;
                if gap <= 0.0 {
                    non_monotonic_count += 1;
                } else {
                    if gap < min_gap {
                        min_gap = gap;
                    }
                    if gap > max_gap {
                        max_gap = gap;
                    }
                }
            }
            prev_zero = Some(gamma);
            total_zeros += 1;
        }
    }

    println!("Файл: {}", path);
    println!("Всего нулей прочитано: {}", total_zeros);
    println!("Первый / последний ноль: {:?}", prev_zero);
    println!("Мин. интервал: {:.12}, Макс. интервал: {:.12}", min_gap, max_gap);
    println!("Нарушений монотонности: {}", non_monotonic_count);
    println!("Триумф");

    Ok(())
}
