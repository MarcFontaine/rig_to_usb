use nix::sys::stat::{Mode, fchmod};
use std::path::PathBuf;
use std::sync::Arc;
use std::thread;

use clap::{ArgAction, Parser};

use rig_to_usb_logic::hid_device::{hid_to_pty, open_hid_device, validate_hid_device};
use rig_to_usb_logic::pty::{create_pty, pty_to_hid};
use rig_to_usb_logic::version::VERSION;

#[derive(Parser)]
#[command(
    name = env!("CARGO_BIN_NAME"),
    version = VERSION,
    about
)]
struct Args {
    /// HID device path
    #[arg(long, default_value = "/dev/hidraw_RigToUSB", value_parser = validate_hid_device)]
    hid: PathBuf,
    /// generic pty device path (symlink)
    #[arg(long, default_value = "xk852_serial")]
    pty: PathBuf,
    /// Debug-Level (-d, -dd, -ddd)
    #[arg(short, long, action = ArgAction::Count)]
    debug: u8,
}

fn main() -> Result<(), Box<dyn std::error::Error + Send + Sync>> {
    let args = Args::parse();
    let (pty, slave) = create_pty(args.pty)?;
    fchmod(&slave, Mode::from_bits_truncate(0o660))?;
    let pty_reader = Arc::new(pty);
    let pty_writer = pty_reader.clone();

    let hid_file = open_hid_device(args.hid)?;
    let hid_reader = Arc::new(hid_file);
    let hid_writer = hid_reader.clone();

    let hid_to_pty_thread = thread::spawn(move || hid_to_pty(hid_reader, pty_writer, args.debug));
    let pty_to_hid_thread = thread::spawn(move || pty_to_hid(pty_reader, hid_writer, args.debug));
    hid_to_pty_thread.join().unwrap()?;
    pty_to_hid_thread.join().unwrap()?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn verify_cli() {
        use clap::CommandFactory;
        Args::command().debug_assert();
    }
}
