use nix::pty::{OpenptyResult, openpty};
use nix::sys::termios::{BaudRate, SetArg, cfsetspeed, tcgetattr, tcsetattr};
use nix::unistd::ttyname;
use std::fmt::Write as _;
use std::fs;
use std::fs::File;
use std::io;
use std::io::{Read, Write};
use std::os::fd::AsFd;
use std::os::unix::fs::symlink;
use std::os::unix::prelude::OwnedFd;
use std::path::PathBuf;
use std::sync::Arc;
use std::time::{SystemTime, UNIX_EPOCH};

use crate::cmd::Cmd;

pub fn create_pty(generic_path: PathBuf) -> Result<(File, OwnedFd), io::Error> {
    let symlink_path = PathBuf::from(format!("{}_{}", generic_path.display(), std::process::id()));

    if fs::symlink_metadata(&symlink_path).is_ok() {
        let _ = fs::remove_file(&symlink_path);
    }
    if fs::symlink_metadata(&generic_path).is_ok() {
        let _ = fs::remove_file(&generic_path);
    }

    let OpenptyResult { master, slave } = openpty(None, None)?;
    let slave_name = ttyname(&slave)?;
    symlink(&slave_name, symlink_path)?;
    symlink(&slave_name, generic_path)?;
    println!("PTY path: {:?}", slave_name);

    let mut termios = tcgetattr(slave.as_fd())?;

    // 4. Transform configurations into absolute RAW mode
    // Disables echoing, line-buffering, and software flow control (XON/XOFF)
    termios.local_flags.remove(
        nix::sys::termios::LocalFlags::ECHO
            | nix::sys::termios::LocalFlags::ECHOE
            | nix::sys::termios::LocalFlags::ICANON
            | nix::sys::termios::LocalFlags::ISIG,
    );
    termios.input_flags.remove(
        nix::sys::termios::InputFlags::IXON
            | nix::sys::termios::InputFlags::IXOFF
            | nix::sys::termios::InputFlags::IXANY
            | nix::sys::termios::InputFlags::ICRNL,
    );
    termios
        .output_flags
        .remove(nix::sys::termios::OutputFlags::OPOST);

    cfsetspeed(&mut termios, BaudRate::B115200)?;

    tcsetattr(slave.as_fd(), SetArg::TCSANOW, &termios)?;

    // 7. Transition ownership directly into normal Rust I/O files
    let master_file = File::from(master);
    Ok((master_file, slave))
}

pub fn pty_to_hid(
    pty_reader: Arc<File>,
    hid_writer: Arc<File>,
    debug_level: u8,
) -> Result<(), Box<dyn std::error::Error + Send + Sync>> {
    let mut pty = pty_reader.as_ref();
    let mut hid = hid_writer.as_ref();
    let mut buffer = [0u8; 128];
    loop {
        match pty.read(&mut buffer) {
            Ok(0) => {
                println!("Client disconnected (EOF).");
                break Ok(());
            }
            Ok(bytes_read) => {
                if debug_level > 0 {
                    let ms = SystemTime::now()
                        .duration_since(UNIX_EPOCH)
                        .unwrap()
                        .as_millis();
                    let b = &buffer[..bytes_read];
                    let msg = match debug_level {
                        1 => format_readable(b),
                        2 => format!("{} : {}", ms, format_readable(b)),
                        _ => format!("{} : {} : {}", ms, format_readable(b), to_hex(b)),
                    };
                    println!("pty in: {}", msg);
                }

                let cmd = Cmd::SendCat {
                    bytes: &buffer[..bytes_read],
                };
                let mut hid_packet = [0u8; 65];
                // Byte 0 MUSS 0 sein für Linux hidraw (wird nicht an das Gerät übertragen)
                hid_packet[0] = 0x00;

                let mut cursor = minicbor::encode::write::Cursor::new(&mut hid_packet[1..]);
                minicbor::encode(&cmd, &mut cursor)?;
                hid.write_all(&hid_packet)?;
            }
            Err(e) => {
                // Check if the error code matches raw POSIX EIO (5)
                if e.raw_os_error() == Some(5) {
                    println!("Client disconnected. Waiting for a new connection connection...");
                    // Optional: Sleep briefly to prevent an aggressive spin-lock loop
                    std::thread::sleep(std::time::Duration::from_millis(100));
                    continue;
                } else {
                    // Return real runtime errors that aren't simple disconnects
                    return Err(Box::new(e));
                }
            }
        }
    }
}

fn to_hex(bytes: &[u8]) -> String {
    let mut hex = String::with_capacity(2 + bytes.len() * 2);
    hex.push_str("0x");
    for b in bytes {
        write!(hex, "{:02x}", b).unwrap();
    }
    hex
}

fn format_readable(bytes: &[u8]) -> String {
    let cleaned: String = bytes
        .iter()
        .map(|&b| {
            if b.is_ascii_graphic() || b == b' ' {
                b as char
            } else {
                '.'
            }
        })
        .collect();
    cleaned
}
