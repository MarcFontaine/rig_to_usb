use crate::glib::Bytes;
use crate::gst::glib;
use gstreamer as gst;
use gstreamer::prelude::*;
use gstreamer_webrtc::{WebRTCDataChannel, WebRTCDataChannelState};
use std::env;
use std::fs::File;
use std::io::{Read, Write};
use std::path::PathBuf;
use std::sync::{Arc, Mutex};
use std::thread;

use clap::{ArgAction, Parser};

use rig_to_usb_logic::hid_device::{open_hid_device, validate_hid_device};
use rig_to_usb_logic::version::VERSION;

type CatChannels = Arc<std::sync::Mutex<Vec<WebRTCDataChannel>>>;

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
    /// Debug-Level (-d, -dd, -ddd)
    #[arg(short, long, action = ArgAction::Count)]
    debug: u8,
    /// gstreamer Pipeline
    #[arg(short, long)]
    pipeline_str: String,
}

fn main() -> Result<(), Box<dyn std::error::Error>> {
    let args = Args::parse();

    let hid_file = open_hid_device(args.hid)?;
    let hid_reader = Arc::new(hid_file);
    let hid_writer = hid_reader.clone();

    let cat_receivers: CatChannels = Arc::new(Mutex::new(Vec::new()));

    gst::init()?;

    let pipeline = gst::parse::launch(&args.pipeline_str)?
        .dynamic_cast::<gst::Pipeline>()
        .map_err(|_| "Failed to cast parsed element to a Pipeline")?;

    pipeline.set_state(gst::State::Playing)?;

    let bus = pipeline.bus().expect("Pipeline must have a bus");

    let webrtc = pipeline
        .by_name("webrtc")
        .expect("Element webrtc not found");

    let cat_receivers_gst = cat_receivers.clone();
    setup_webrtcsink(&webrtc, hid_writer, cat_receivers_gst);

    let bus_for_hid = bus.clone();
    let _hid_handle = thread::spawn(move || {
        let res = hid_to_channels(hid_reader, &cat_receivers, args.debug);

        if let Err(ref e) = res {
            let msg = gst::message::Error::new(
                gst::LibraryError::Failed,
                &format!("HID-Reader-Thread terminated: {}", e),
            );
            let _ = bus_for_hid.post(msg);
        }

        res
    });

    for msg in bus.iter_timed(gst::ClockTime::NONE) {
        use gst::MessageView;

        match msg.view() {
            MessageView::Eos(..) => {
                println!("End of stream reached.");
                break;
            }
            MessageView::Error(err) => {
                eprintln!(
                    "Error received from element {:?}: {}",
                    err.src().map(|s| s.name()),
                    err.error()
                );
                eprintln!("Debugging information: {:?}", err.debug());
                break;
            }
            _ => {} // Ignore other messages
        }
    }

    pipeline.set_state(gst::State::Null)?;
    Ok(())
}

fn setup_webrtcsink(webrtcsink: &gst::Element, hid_writer: Arc<File>, cat_receivers: CatChannels) {
    webrtcsink.connect("consumer-added", false, move |args| {
        consumer_added(&hid_writer, &cat_receivers, args)
    });
    webrtcsink.connect("consumer-removed", false, move |args| {
        let peer_id: String = args[1].get().unwrap();
        println!("Consumer removed: Peer ID: {}", peer_id);
        None
    });
}

fn consumer_added(
    hid_writer: &Arc<File>,
    cat_receivers: &CatChannels,
    args: &[glib::Value],
) -> Option<glib::Value> {
    // The signal arguments provide: [webrtcsink, peer_id, webrtcbin]
    let peer_id: String = args[1].get().unwrap();
    let webrtcbin: gst::Element = args[2].get().unwrap();

    println!("New consumer added with Peer ID: {}", peer_id);

    // 2. Emit 'create-data-channel' on the underlying webrtcbin
    // Parameters: (channel-label, options-dict)

    let options = gst::Structure::builder("application/data-channel")
        .field("ordered", true)
        .field("max-retransmits", 0)
        .field("max-packet-lifetime", -1)
        .field("protocol", "my-custom-protocol")
        .build();

    let channel = webrtcbin.emit_by_name::<gstreamer_webrtc::WebRTCDataChannel>(
        "create-data-channel",
        &[&"remote-qth", &options],
    );
    println!(
        "Created data channel: {}: {}",
        peer_id,
        channel.label().as_deref().unwrap_or("unknown")
    );

    let value = hid_writer.clone();
    channel.connect_on_message_data(move |channel, data| {
        on_message_data(&value, webrtcbin.downgrade(), channel, data);
    });
    let channels_on_open = cat_receivers.clone();
    channel.connect_on_open(move |open_dc| {
        channels_on_open.lock().unwrap().push(open_dc.clone());
    });
    let channels_on_close = cat_receivers.clone();
    let id_close = peer_id.clone();
    channel.connect_on_close(move |closed_dc| {
        println!("Closed data channel for peer: {}", id_close);
        let mut list = channels_on_close.lock().unwrap();
        list.retain(|dc| dc != closed_dc);
    });
    None
}

fn on_message_data(
    hid_writer: &Arc<File>,
    webrtcbin_weak: glib::WeakRef<gst::Element>,
    _channel: &WebRTCDataChannel,
    data: Option<&glib::Bytes>,
) -> () {
    let mut hid = hid_writer.as_ref();

    if let Some(bytes) = data {
        let slice: &[u8] = bytes.as_ref();
        let mut hid_packet = [0u8; 65];
        let len = slice.len().min(64);
        hid_packet[1..1 + len].copy_from_slice(&slice[..len]);
        let res = hid.write_all(&hid_packet);
        if let Some(element) = webrtcbin_weak.upgrade()
            && let Err(err) = res
        {
            gst::element_error!(
                element,
                gst::LibraryError::Failed,
                ["HID write errro: {}", err]
            );
        }
    }
}

fn write_to_channels(channels: &CatChannels, msg: &Bytes) {
    let mut list = channels.lock().unwrap();
    list.retain(|dc| {
        if dc.ready_state() != WebRTCDataChannelState::Open {
            return false;
        }
        if dc.buffered_amount() > 10 * 64 {
            return true;
        }
        dc.send_data_full(Some(msg)).is_ok()
    });
}

pub fn hid_to_channels(
    hid_reader: Arc<File>,
    channels: &CatChannels,
    _debug_level: u8,
) -> Result<(), Box<dyn std::error::Error + Send + Sync>> {
    let mut hid_in = hid_reader.as_ref();
    const HID_REPORT_SIZE: usize = 64;
    let mut buf = [0u8; HID_REPORT_SIZE];

    loop {
        match hid_in.read(&mut buf) {
            Ok(0) => break,
            Ok(64) => {
                write_to_channels(&channels, &glib::Bytes::from(&buf));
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
