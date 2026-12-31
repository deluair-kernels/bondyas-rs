#![forbid(unsafe_code)]
use bondyas_core::Bullets;
use std::{
    fs::File,
    hint::black_box,
    io::{BufReader, BufWriter, Read, Write},
    sync::Barrier,
    thread,
    time::Instant,
};

fn main() -> Result<(), Box<dyn std::error::Error>> {
    let mut args = std::env::args().skip(1);
    let mut reader = BufReader::new(File::open(args.next().ok_or("input")?)?);
    let mut writer = BufWriter::new(File::create(args.next().ok_or("output")?)?);
    let mut word = || -> std::io::Result<[u8; 8]> {
        let mut bytes = [0; 8];
        reader.read_exact(&mut bytes)?;
        Ok(bytes)
    };
    let mut blocks = Vec::new();
    for _ in 0..u64::from_ne_bytes(word()?) {
        let bonds = Bullets::new(u64::from_ne_bytes(word()?).try_into()?)?;
        let count = usize::try_from(u64::from_ne_bytes(word()?))?;
        let mut column = || {
            (0..count)
                .map(|_| word().map(f64::from_ne_bytes))
                .collect::<std::io::Result<Vec<_>>>()
        };
        blocks.push((
            bonds,
            column()?,
            column()?,
            column()?,
            [vec![0.; count], vec![0.; count]],
        ));
    }
    const WORKERS: usize = 6;
    let barrier = Barrier::new(WORKERS + 1);
    let mut groups: [Vec<_>; WORKERS] = std::array::from_fn(|_| Vec::new());
    for (i, block) in blocks.iter_mut().enumerate() {
        groups[i % WORKERS].push(block);
    }
    thread::scope(|scope| {
        for mut group in groups {
            let barrier = &barrier;
            scope.spawn(move || {
                for inverse in [false, true] {
                    for _ in 0..10 {
                        barrier.wait();
                        for (bonds, c, y, p, out) in black_box(&mut group) {
                            let result = if inverse {
                                bonds.yields(c, p, &mut out[1])
                            } else {
                                bonds.prices(c, y, &mut out[0])
                            };
                            if result.is_err() {
                                std::process::exit(2);
                            }
                        }
                        barrier.wait();
                    }
                }
            });
        }
        for _ in 0..20 {
            let start = Instant::now();
            barrier.wait();
            barrier.wait();
            println!("{}", start.elapsed().as_nanos());
        }
    });
    for inverse in [false, true] {
        for (_, _, _, _, values) in &blocks {
            for v in &values[usize::from(inverse)] {
                writer.write_all(&v.to_ne_bytes())?;
            }
        }
    }
    writer.flush()?;
    Ok(())
}
