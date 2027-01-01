//! One job per process. No microphone, filesystem audio or network access.
//! Stdin is mono 16 kHz f32le, stdout is the final UTF-8 text.
#[allow(dead_code)]
mod engine;
use engine::{Model, Run};
use std::io::{self, Read};

fn main() -> Result<(), String> {
    let mut args = std::env::args_os().skip(1);
    let mode = args.next().ok_or("expected fa, en or check")?;
    let threads = std::thread::available_parallelism().map_or(1, usize::from);
    let model = Model::load(args.next().map(Into::into), threads.min(4))
        .map_err(|e| format!("model: {e:?}"))?;
    if mode == "check" {
        println!(
            "{}",
            match (model.fa, model.en) {
                (true, true) => "fa en",
                (true, _) => "fa",
                _ => "en",
            }
        );
        return Ok(());
    }
    let lang = mode
        .to_str()
        .filter(|v| matches!(*v, "fa" | "en"))
        .ok_or("language")?;
    let mut run = Run::create(&model.engine, 4, threads < 4, None, lang)?;
    let mut input = io::stdin().lock();
    let mut bytes = [0u8; 1280];
    let mut peak = 0f32;
    loop {
        let mut n = 0;
        while n < bytes.len() {
            let count = input.read(&mut bytes[n..]).map_err(|e| e.to_string())?;
            if count == 0 {
                break;
            }
            n += count;
        }
        if n == 0 {
            break;
        }
        if n % 4 != 0 {
            return Err("incomplete sample".into());
        }
        let mut frame = [0f32; 320];
        for (slot, raw) in frame.iter_mut().zip(bytes[..n].chunks_exact(4)) {
            let value = f32::from_le_bytes(raw.try_into().unwrap());
            if value.is_finite() {
                *slot = value.clamp(-1., 1.);
                peak = peak.max(slot.abs());
            }
        }
        run.hear(&frame[..n / 4]);
    }
    if peak >= 0.005 {
        println!("{}", run.finish());
    }
    Ok(())
}
