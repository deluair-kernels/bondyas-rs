use bondyas_core::{Bullets, Date};
use flate2::read::MultiGzDecoder;
use serde_json::Value;
use std::fs::File;
use std::io::{self, BufReader, BufWriter, Read, Write};

type Result<T> = std::result::Result<T, Box<dyn std::error::Error>>;

#[derive(Default)]
struct Tenor {
    prior: Option<(Date, f64)>,
    dates: Vec<(Date, Date)>,
    coupons: Vec<f64>,
    yields: Vec<f64>,
}

fn rate(raw: &str) -> Result<Option<f64>> {
    let s = raw.trim();
    if s.is_empty()
        || ["NA", "N/A", "NAN", "NULL", "."]
            .iter()
            .any(|m| s.eq_ignore_ascii_case(m))
    {
        return Ok(None);
    }
    let y = s.parse::<f64>()? / 100.;
    if !y.is_finite() || y < 0. {
        return Err(format!("invalid par coupon {s}").into());
    }
    Ok(Some(y))
}

pub fn run(path: &str) -> Result<()> {
    let file = BufReader::new(File::open(path)?);
    let mut input: Box<dyn Read> = if path.ends_with(".gz") {
        Box::new(MultiGzDecoder::new(file))
    } else {
        Box::new(file)
    };
    let fields: [String; 30] = std::array::from_fn(|i| format!("SVENPY{:02}", i + 1));
    let mut book: [Tenor; 30] = std::array::from_fn(|_| Tenor::default());
    let mut previous = None;
    let mut append = |date: &str, values: &[&str; 30]| -> Result<()> {
        let d: Date = date.parse()?;
        if previous.is_some_and(|p| d <= p) {
            return Err(format!("dates must increase at {date}").into());
        }
        previous = Some(d);
        for (i, (col, raw)) in book.iter_mut().zip(values).enumerate() {
            if let Some(y) = rate(raw).map_err(|e| format!("{date} {}: {e}", fields[i]))?
                && let Some((prior, c)) = col.prior.replace((d, y))
            {
                col.dates.push((prior, d));
                col.coupons.push(c);
                col.yields.push(y);
            }
        }
        Ok(())
    };
    if path.trim_end_matches(".gz").ends_with(".json") {
        let rows: Vec<Value> = serde_json::from_reader(&mut input)?;
        for row in rows {
            let date = row["Date"].as_str().ok_or("missing Date")?;
            let mut values: [String; 30] = Default::default();
            for (dst, key) in values.iter_mut().zip(&fields) {
                *dst = match &row[key] {
                    Value::Null => String::new(),
                    Value::String(s) => s.clone(),
                    Value::Number(n) => n.to_string(),
                    _ => return Err(format!("{date} invalid {key}").into()),
                };
            }
            append(date, &values.each_ref().map(String::as_str))?;
        }
    } else {
        let mut rdr = csv::ReaderBuilder::new()
            .trim(csv::Trim::All)
            .from_reader(input);
        let header = rdr.headers()?;
        let mut columns = std::collections::BTreeMap::new();
        for (i, k) in header.iter().enumerate() {
            if columns.insert(k, i).is_some() {
                return Err(format!("duplicate column {k}").into());
            }
        }
        let date = *columns.get("Date").ok_or("missing Date")?;
        let offsets = fields.each_ref().map(|s| columns.get(s.as_str()).copied());
        let mut record = csv::StringRecord::new();
        while rdr.read_record(&mut record)? {
            append(
                &record[date],
                &offsets.map(|j| j.map_or("", |i| &record[i])),
            )?;
        }
    }
    if book.iter().all(|b| b.dates.is_empty()) {
        return Err("no paired par observations".into());
    }
    let mut out = BufWriter::new(io::stdout().lock());
    writeln!(out, "prior,date,years,coupon,yield,dirty,ytm")?;
    for (i, col) in book.iter().enumerate() {
        let years = i + 1;
        let bullets = Bullets::new((years * 2) as u16)?;
        let mut dirty = vec![0.; col.dates.len()];
        let mut solved = vec![0.; dirty.len()];
        bullets.prices(&col.coupons, &col.yields, &mut dirty)?;
        bullets.yields(&col.coupons, &dirty, &mut solved)?;
        for (j, (prior, d)) in col.dates.iter().enumerate() {
            writeln!(
                out,
                "{prior},{d},{years},{},{},{},{}",
                col.coupons[j], col.yields[j], dirty[j], solved[j]
            )?;
        }
    }
    out.flush()?;
    Ok(())
}
