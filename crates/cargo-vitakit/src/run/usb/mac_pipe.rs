//! The way to vitacompanion on macOS. There is a serial port on macOS too, as on the other
//! systems, but no answer comes through it. So this uses the USB endpoints behind that port.

use std::{io, time};

use anyhow::Context as _;
use nusb::{
    MaybeFuture as _,
    io::{EndpointRead, EndpointWrite},
    transfer,
};
use vita_link::usb;

const SONY: u16 = 0x054c;
const VITACOMPANION: u16 = 0x1338;

/// The part of the USB device that carries the data of the serial port.
const DATA_INTERFACE: u8 = 1;
const TO_VITA: u8 = 0x02;
const FROM_VITA: u8 = 0x83;

/// `vita-link` sends at most this much at once.
const SENT_SIZE: usize = 64 * 1024;

/// One USB packet. macOS holds back what it received until this much has come, and the Vita often
/// waits for an answer before it sends more.
const RECEIVED_SIZE: usize = 512;

pub struct MacPipe {
    output: EndpointWrite<transfer::Bulk>,
    input: EndpointRead<transfer::Bulk>,
}

impl MacPipe {
    pub fn open() -> anyhow::Result<Self> {
        let vita = nusb::list_devices()
            .wait()?
            .find(|device| device.vendor_id() == SONY && device.product_id() == VITACOMPANION)
            .context("the PS Vita was unplugged")?;
        let interface = vita.open().wait()?.claim_interface(DATA_INTERFACE).wait()?;

        let output = interface.endpoint::<transfer::Bulk, transfer::Out>(TO_VITA)?;
        let input = interface.endpoint::<transfer::Bulk, transfer::In>(FROM_VITA)?;

        Ok(Self {
            output: output.writer(SENT_SIZE),
            input: input.reader(RECEIVED_SIZE),
        })
    }
}

impl io::Read for MacPipe {
    fn read(&mut self, buffer: &mut [u8]) -> io::Result<usize> {
        self.input.read(buffer)
    }
}

impl io::Write for MacPipe {
    /// Sends the data at once. It only waits for earlier data, so data is never sent twice after
    /// a wait that took too long.
    fn write(&mut self, data: &[u8]) -> io::Result<usize> {
        let sent_bytes = self.output.write(data)?;
        self.output.submit();

        Ok(sent_bytes)
    }

    fn flush(&mut self) -> io::Result<()> {
        self.output.flush()
    }
}

impl usb::Pipe for MacPipe {
    fn set_timeout(&mut self, limit: time::Duration) -> io::Result<()> {
        self.input.set_read_timeout(limit);
        self.output.set_write_timeout(limit);

        Ok(())
    }
}
