// /home/ilya/zeta-pack/examples/analyze.rs
use std::env;
use std::io;
use zeta_pack::ZpackReader;

fn main() -> io::Result<()> {
    let args: Vec<String> = env::args().collect();
    if args.len() < 2 {
        eprintln!("Использование: {} <путь_к_zpack> [--v71]", args[0]);
        std::process::exit(1);
    }

    let path = &args[1];
    let is_v71 = args.iter().any(|a| a == "--v71");

    let mut reader = ZpackReader::open(path)?;

    let mut total_zeros: u64 = 0;
    let mut total_blocks: u64 = 0;
    let mut min_gap = f64::INFINITY;
    let mut max_gap: f64 = 0.0;
    let mut non_monotonic_count: u64 = 0;

    if is_v71 {
        let mut prev_pos: Option<(u64, f64)> = None;
        let mut last_t_base: u64 = 0;
        let mut last_dt: f64 = 0.0;

        while let Some((t_base, dts)) = reader.next_block()? {
            total_blocks += 1;
            for &dt in dts {
                if let Some((prev_base, prev_dt)) = prev_pos {
                    // Точная разность даже при переходе между блоками: (t_base - prev_base) + (dt - prev_dt)
                    let base_diff = (t_base as i128 - prev_base as i128) as f64;
                    let gap = base_diff + (dt - prev_dt);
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
                prev_pos = Some((t_base, dt));
                last_t_base = t_base;
                last_dt = dt;
                total_zeros += 1;
            }
        }

        println!("Файл (формат v7.1): {}", path);
        println!("Прочитано блоков: {}", total_blocks);
        println!("Всего нулей прочитано: {}", total_zeros);
        println!("Последний ноль: t_base = {}, dt = {:.10}", last_t_base, last_dt);
        println!("Мин. интервал: {:.12}, Макс. интервал: {:.12}", min_gap, max_gap);
        println!("Нарушений монотонности: {}", non_monotonic_count);
    } else {
        let mut prev_zero: Option<f64> = None;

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

        println!("Файл (непрерывный f64): {}", path);
        println!("Всего нулей прочитано: {}", total_zeros);
        println!("Последний ноль: {:?}", prev_zero);
        println!("Мин. интервал: {:.12}, Макс. интервал: {:.12}", min_gap, max_gap);
        println!("Нарушений монотонности: {}", non_monotonic_count);
    }

    println!("Триумф");
    Ok(())
}
