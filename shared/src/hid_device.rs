use std::fmt::Write as _;
use std::fs::File;
use std::fs::OpenOptions;
use std::io;
use std::io::{Read, Write};
use std::path::PathBuf;
use std::sync::Arc;

use crate::hid_report::HIDReport;

const HID_REPORT_SIZE: usize = 64;

pub fn open_hid_device(hid_path: PathBuf) -> Result<File, io::Error> {
    let hid_file = OpenOptions::new().read(true).write(true).open(hid_path)?;
    Ok(hid_file)
}

pub fn hid_to_pty(
    hid_reader: Arc<File>,
    pty_writer: Arc<File>,
    debug_level: u8,
) -> Result<(), Box<dyn std::error::Error + Send + Sync>> {
    let mut hid_in = hid_reader.as_ref();
    let mut pty_out = pty_writer.as_ref();
    let mut buf = [0u8; HID_REPORT_SIZE];

    loop {
        match hid_in.read(&mut buf) {
            Ok(0) => break,
            Ok(64) => {
                let mut decoder = minicbor::Decoder::new(&buf);
                let hid_report = decoder.decode::<HIDReport>()?;
                if let Some(skipped) = hid_report.cat_rx_skipped {
                    pty_out.write_all(skipped)?;
                };
                if let Some(msg) = hid_report.cat_rx_msg {
                    pty_out.write_all(msg)?;
                    if debug_level > 0 {
                        println!("hid in: {}: {}", format_readable(msg), to_hex(msg));
                    }
                };
                let _ = pty_out.flush();
            }
            Ok(n) => {
                eprintln!("[Error] Reading from HID less than 64 bytes : {}", n);
            }
            Err(e) => {
                eprintln!("[Error] Reading from HID: {}", e);
                break;
            }
        }
    }
    Ok(())
}

pub fn validate_hid_device(s: &str) -> Result<PathBuf, String> {
    let path = PathBuf::from(s);

    if !path.exists() {
        return Err(format!("'{}' : Device not found.", s));
    }

    OpenOptions::new()
        .read(true)
        .write(true)
        .open(&path)
        .map_err(|e| format!("'{} : Permissions denied : {}", s, e))?;

    Ok(path)
}

pub fn to_hex(bytes: &[u8]) -> String {
    let mut hex = String::with_capacity(2 + bytes.len() * 2);
    hex.push_str("0x");
    for b in bytes {
        write!(hex, "{:02x}", b).unwrap();
    }
    hex
}

pub fn format_readable(bytes: &[u8]) -> String {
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
