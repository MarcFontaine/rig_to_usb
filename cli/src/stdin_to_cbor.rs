use rig_to_usb_logic::cmd::{Cmd, EXAMPLE_CMDS};
use std::io::{self, Write};

use clap::{ArgAction, Parser};

use rig_to_usb_logic::version::VERSION;

#[derive(Parser)]
#[command(
    name = env!("CARGO_BIN_NAME"),
    version = VERSION,
    about
)]

struct Args {
    /// Debug-Level (-d, -dd, -ddd)
    #[arg(short, long, action = ArgAction::Count)]
    debug: u8,
    /// Show Examples
    #[arg(short, long)]
    examples: bool,
    /// Command as JSON
    #[arg(short, long)]
    json: Option<String>,
}

fn main() -> Result<(), Box<dyn std::error::Error>> {
    let args = Args::parse();
    if args.examples {
        for cmd in EXAMPLE_CMDS {
            println!("{}", serde_json::to_string(cmd)?);
        }
        return Ok(());
    }
    let mut input = String::new();
    match args.json {
        Some(str) => {
            input = str;
        }
        None => {
            let size = std::io::stdin().read_line(&mut input)?;
            if args.debug > 1 {
                eprintln!("Read from stdin: '{}' length:{}", input, size);
            };
        }
    }
    let cmd = serde_json::from_str::<Cmd>(input.trim())?;
    let encoded_bytes = minicbor::to_vec(&cmd)?;
    if args.debug > 0 {
        eprintln!("CBOR len: {} Bytes", encoded_bytes.len());
    };
    let _ = io::stdout().write_all(&encoded_bytes);
    let _ = io::stdout().flush();
    Ok(())
}
