//! `sd-probe`: show what Serenity Dock can read on this machine.
//!
//! Runs the same provider chain as the app for a few samples and prints the
//! last one: every indicator, its value, and the source it came from. Run it
//! when an indicator stays empty, and attach the output to a bug report.

use std::process::ExitCode;
use std::time::{Duration, Instant};

use sd_core::sensor::{SensorId, SensorSet};
use sd_sensors::chain::Chain;
use sd_sensors::{Quality, Source, format};

const USAGE: &str = "\
Usage: sd-probe [--samples N] [--interval MS]

  --samples N     samples to take before printing (default 3, at least 2)
  --interval MS   time between samples in milliseconds (default 1000)
";

struct Args {
    samples: u32,
    interval: Duration,
}

fn parse() -> Result<Args, String> {
    let mut args = Args {
        samples: 3,
        interval: Duration::from_millis(1000),
    };
    let mut it = std::env::args().skip(1);
    while let Some(a) = it.next() {
        let mut number = |name: &str| -> Result<u64, String> {
            it.next()
                .and_then(|v| v.parse().ok())
                .ok_or_else(|| format!("{name} needs a number"))
        };
        match a.as_str() {
            "--samples" => args.samples = number("--samples")?.clamp(2, 60) as u32,
            "--interval" => args.interval = Duration::from_millis(number("--interval")?.clamp(200, 10_000)),
            "-h" | "--help" => return Err(String::new()),
            other => return Err(format!("unknown option '{other}'")),
        }
    }
    Ok(args)
}

#[cfg(windows)]
fn platform() -> sd_sensors::Platform {
    sd_win::sensors::platform(true)
}

#[cfg(not(windows))]
fn platform() -> sd_sensors::Platform {
    sd_sensors::Platform::default()
}

fn main() -> ExitCode {
    let args = match parse() {
        Ok(a) => a,
        Err(e) => {
            if !e.is_empty() {
                eprintln!("{e}\n");
            }
            eprint!("{USAGE}");
            return ExitCode::from(2);
        }
    };

    println!("Serenity Dock sd-probe {}", sd_core::VERSION);
    println!(
        "{} samples, {} ms apart\n",
        args.samples,
        args.interval.as_millis()
    );

    let mut chain = Chain::new(sd_sensors::providers(platform()));
    let mut last = None;
    for i in 0..args.samples {
        if i > 0 {
            std::thread::sleep(args.interval);
        }
        last = Some(chain.sample(SensorSet::FULL, Instant::now()));
    }
    chain.release_all();
    let Some(snap) = last else {
        return ExitCode::FAILURE;
    };

    println!("{:<11} {:>14}  Source", "Indicator", "Value");
    println!("{}", "-".repeat(48));
    let mut missing = 0;
    for id in SensorId::ALL {
        let r = snap.get(id);
        let source = match (r.value, r.quality) {
            (None, _) => {
                missing += 1;
                "not available".to_string()
            }
            (Some(_), Quality::Estimated) => format!("{} (estimate)", r.source.label()),
            (Some(_), Quality::Measured) => r.source.label().to_string(),
        };
        println!(
            "{:<11} {:>14}  {}",
            format::label(id),
            format::value(id, r.value),
            source
        );
    }
    println!();
    let from_helper = SensorId::ALL
        .into_iter()
        .any(|id| snap.get(id).source == Source::Lhm);
    if !cfg!(windows) {
        // The helper is Windows-only.
    } else if from_helper {
        println!("Hardware helper: connected.");
    } else {
        println!("Hardware helper: no data.");
        println!("  Not installed yet? Build it and register it once:");
        println!("    powershell -ExecutionPolicy Bypass -File scripts\\build-helper.ps1");
        println!("    serenitydock --install-helper");
        println!("  CPU and motherboard sensors also need the PawnIO driver: winget install PawnIO");
        println!("  The helper takes a few seconds to start; try --samples 8.");
    }
    if missing > 0 {
        println!("{missing} indicator(s) not available on this PC.");
    }
    ExitCode::SUCCESS
}
