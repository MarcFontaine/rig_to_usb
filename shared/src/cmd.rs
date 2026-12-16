#[cfg(any(feature = "std-json", feature = "defmt"))]
use minicbor::{Decode, Encode};

#[cfg(feature = "defmt")]
pub use defmt::{error, info, warn};

#[cfg_attr(feature = "defmt", derive(defmt::Format))]
#[derive(Decode, Encode, Debug)]
#[cbor(flat)]
#[cfg_attr(feature = "std-json", derive(serde::Deserialize))]
#[cfg_attr(feature = "std-json", serde(rename_all = "lowercase"))]
pub enum Cmd<'a> {
    #[n(0)]
    StartBootLoader, // Keep StartBootLoader at n(0)
    #[n(1)]
    Panic,
    #[n(2)]
    Test,
    #[n(3)]
    Reset,
    #[n(4)]
    LED {
        #[n(0)]
        value: bool,
    },
    #[n(5)]
    LEDBlink {
        #[n(0)]
        interval: u16,
    },
    #[n(6)]
    RadioOn {
        #[n(0)]
        time: u32,
    },
    #[n(7)]
    RadioOff,
    #[n(8)]
    TxOn {
        #[n(0)]
        time: u32,
    },
    #[n(9)]
    TxOff,
    #[n(10)]
    MorseSpeed {
        #[n(0)]
        ditlen: u16,
    },
    #[n(11)]
    MorseSend {
        #[cbor(n(0), with = "minicbor::bytes")]
        txt: &'a [u8],
    },
    #[n(12)]
    MorseAppend {
        #[cbor(n(0), with = "minicbor::bytes")]
        txt: &'a [u8],
    },
    #[n(13)]
    SendCat {
        #[cbor(n(0), with = "minicbor::bytes")]
        bytes: &'a [u8],
    },
    #[n(14)]
    RadioKeepOn {
        #[n(0)]
        time: u32,
    },
    #[n(15)]
    StopMCU,
}
