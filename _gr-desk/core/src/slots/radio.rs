//! Finding, pairing with and talking to a real camera.
//!
//! What the camera insists on, from the research credited in `slots`:
//! - It pairs only while its screen shows Execute Pairing, and both sides have
//!   to accept the same six digits.
//! - Asking again too soon locks pairing out, so nothing here retries.
//! - A Mac gets one connection out of a pairing. macOS connects from an address
//!   the camera then ignores, so the next visit has to pair again.

use super::{Control, Link, Stage, SERIAL, VISITOR};
use btleplug::api::{
    Central, CentralState, Characteristic, Manager as _, Peripheral as _, ScanFilter, WriteType,
};
use btleplug::platform::{Adapter, Manager, Peripheral};
use std::time::{Duration, Instant};
use tokio::runtime::Runtime;
use uuid::Uuid;

/// Ricoh's number in a Bluetooth advertisement.
const RICOH: u16 = 0x065F;

const SEARCH: Duration = Duration::from_secs(30);
const CONNECT: Duration = Duration::from_secs(20);
/// Reading six digits and pressing OK on both sides takes a while.
const PAIR: Duration = Duration::from_secs(90);
const ANSWER: Duration = Duration::from_secs(12);

#[derive(Debug, PartialEq)]
struct Advert {
    /// 7 is a GR IV and 8 a GR IV HDF; see `kind`.
    model: u8,
    on: bool,
}

/// `DA 01 <model> 02 <serial, 4 bytes> 03 <on>`
fn advert(data: &[u8]) -> Option<Advert> {
    match data {
        [0xDA, 1, model, 2, _, _, _, _, 3, on, ..] => Some(Advert { model: *model, on: *on != 0 }),
        _ => None,
    }
}

fn kind(model: u8) -> Result<(), &'static str> {
    match model {
        7 | 8 => Ok(()),
        9 => Err("The GR IV Monochrome has Image Controls of its own, which GR Desk does not know yet."),
        1 | 3 | 5 | 6 => {
            Err("The GR III and IIIx have no way to receive a recipe. It can be set on the camera by hand.")
        }
        _ => Err("The camera that answered is not a GR IV."),
    }
}

struct Radio {
    runtime: Runtime,
    camera: Peripheral,
}

impl Radio {
    fn find(&self, what: u128) -> Result<Characteristic, String> {
        let id = Uuid::from_u128(what);
        self.camera.characteristics().into_iter().find(|c| c.uuid == id).ok_or_else(|| {
            "The camera does not offer its Custom slots. Its firmware may be older than 1.04.".into()
        })
    }
}

impl Link for Radio {
    fn read(&self, what: u128) -> Result<Vec<u8>, String> {
        let c = self.find(what)?;
        self.runtime
            .block_on(async { tokio::time::timeout(ANSWER, self.camera.read(&c)).await })
            .map_err(|_| "The camera stopped answering.".to_string())?
            .map_err(|e| format!("The camera did not answer: {e}."))
    }

    fn write(&self, what: u128, value: &[u8]) -> Result<(), String> {
        let c = self.find(what)?;
        self.runtime
            .block_on(async {
                tokio::time::timeout(ANSWER, self.camera.write(&c, value, WriteType::WithResponse)).await
            })
            .map_err(|_| "The camera stopped answering.".to_string())?
            .map_err(|e| format!("The camera refused it: {e}."))
    }
}

impl Drop for Radio {
    fn drop(&mut self) {
        let _ = self
            .runtime
            .block_on(async { tokio::time::timeout(Duration::from_secs(3), self.camera.disconnect()).await });
    }
}

pub fn connect(tell: &dyn Fn(Stage), control: &Control) -> Result<Box<dyn Link>, String> {
    let runtime = tokio::runtime::Builder::new_multi_thread()
        .worker_threads(1)
        .enable_all()
        .build()
        .map_err(|e| e.to_string())?;
    tell(Stage::Searching);
    let camera = runtime.block_on(search(control))?;
    let name = runtime
        .block_on(camera.properties())
        .ok()
        .flatten()
        .and_then(|p| p.local_name)
        .unwrap_or_else(|| "RICOH GR IV".into());
    tell(Stage::Found { name });

    let link = Radio { runtime, camera };
    link.runtime.block_on(async {
        link.camera.connect_with_timeout(CONNECT).await.map_err(|_| no_answer())?;
        link.camera.discover_services_with_timeout(CONNECT).await.map_err(|_| no_answer())
    })?;
    if control.stopped() {
        return Err(String::new());
    }

    #[cfg(windows)]
    link.runtime
        .block_on(link.camera.properties())
        .ok()
        .flatten()
        .map_or(Ok(()), |p| windows_pairing::pair(p.address.into(), tell, control))?;
    #[cfg(not(windows))]
    tell(Stage::Pairing { code: None });

    // On a Mac this read is what brings up the system's own pairing window,
    // and it is answered once the person has accepted on both sides.
    let serial = link.find(SERIAL)?;
    link.runtime
        .block_on(async { tokio::time::timeout(PAIR, link.camera.read(&serial)).await })
        .ok()
        .and_then(Result::ok)
        .ok_or_else(not_paired)?;
    if control.stopped() {
        return Err(String::new());
    }
    tell(Stage::Reading);
    // The camera lists the computer under this name. It takes it only from a
    // device it has just paired with, so this comes last.
    link.write(VISITOR, b"GR Desk").map_err(|_| not_paired())?;
    Ok(Box::new(link))
}

async fn search(control: &Control) -> Result<Peripheral, String> {
    let no_radio = || "This computer has no Bluetooth, or it is switched off.".to_string();
    let manager = Manager::new().await.map_err(|_| no_radio())?;
    let adapter: Adapter =
        manager.adapters().await.map_err(|_| no_radio())?.into_iter().next().ok_or_else(no_radio)?;
    // macOS needs a moment before it says, and asks the person first.
    let asked = Instant::now();
    while !matches!(adapter.adapter_state().await, Ok(CentralState::PoweredOn)) {
        if control.stopped() {
            return Err(String::new());
        }
        if asked.elapsed() > Duration::from_secs(20) {
            return Err(
                "Bluetooth is off, or GR Desk is not allowed to use it. Check the system’s privacy settings."
                    .into(),
            );
        }
        tokio::time::sleep(Duration::from_millis(200)).await;
    }

    adapter
        .start_scan(ScanFilter::default())
        .await
        .map_err(|e| format!("Bluetooth could not search: {e}."))?;
    let started = Instant::now();
    let mut trouble = None;
    let found = loop {
        if control.stopped() {
            trouble = Some(String::new());
            break None;
        }
        if started.elapsed() > SEARCH {
            break None;
        }
        let mut match_ = None;
        for p in adapter.peripherals().await.unwrap_or_default() {
            let Ok(Some(about)) = p.properties().await else { continue };
            let Some(ad) = about.manufacturer_data.get(&RICOH).and_then(|d| advert(d)) else { continue };
            match (kind(ad.model), ad.on) {
                (Ok(()), true) => match_ = Some(p),
                (Ok(()), false) => {
                    trouble =
                        Some("The camera is off. Switch it on, start Execute Pairing and try again.".into());
                }
                (Err(why), _) => trouble = trouble.or(Some(why.to_string())),
            }
        }
        if match_.is_some() {
            break match_;
        }
        tokio::time::sleep(Duration::from_millis(400)).await;
    };
    let _ = adapter.stop_scan().await;
    found.ok_or_else(|| {
        trouble.unwrap_or_else(|| {
            "No GR IV was found. Switch the camera on and choose Execute Pairing on it.".into()
        })
    })
}

fn no_answer() -> String {
    "The camera was found but did not answer. If this computer is in the camera’s list of paired devices, delete it there. Remove the camera from this computer’s Bluetooth settings too, and try again.".into()
}

fn not_paired() -> String {
    "Pairing was not completed. The camera has to show Execute Pairing, and the code has to be accepted on both sides. Wait a few seconds before trying again.".into()
}

/// Windows leaves the comparing of codes to the app.
#[cfg(windows)]
mod windows_pairing {
    use super::super::{Control, Stage};
    use std::sync::mpsc;
    use std::time::Duration;
    use windows::Devices::Bluetooth::BluetoothLEDevice;
    use windows::Devices::Enumeration::{
        DeviceInformationCustomPairing, DevicePairingKinds, DevicePairingProtectionLevel,
        DevicePairingRequestedEventArgs, DevicePairingResultStatus,
    };
    use windows::Foundation::{Deferral, TypedEventHandler};

    struct Request {
        args: DevicePairingRequestedEventArgs,
        deferral: Deferral,
    }

    pub fn pair(address: u64, tell: &dyn Fn(Stage), control: &Control) -> Result<(), String> {
        run(address, tell, control).map_err(|e| if e.is_empty() { super::not_paired() } else { e })
    }

    fn run(address: u64, tell: &dyn Fn(Stage), control: &Control) -> Result<(), String> {
        let none = |_| String::new();
        let device =
            BluetoothLEDevice::FromBluetoothAddressAsync(address).and_then(|d| d.join()).map_err(none)?;
        let pairing = device.DeviceInformation().and_then(|i| i.Pairing()).map_err(none)?;
        if pairing.IsPaired().unwrap_or(false) {
            return Ok(());
        }
        tell(Stage::Pairing { code: None });
        let custom = pairing.Custom().map_err(none)?;
        let (send, requests) = mpsc::channel::<Request>();
        let token = custom
            .PairingRequested(&TypedEventHandler::<
                DeviceInformationCustomPairing,
                DevicePairingRequestedEventArgs,
            >::new(move |_, args| {
                if let Some(args) = args.as_ref() {
                    let _ = send.send(Request { args: args.clone(), deferral: args.GetDeferral()? });
                }
                Ok(())
            }))
            .map_err(none)?;
        let kinds = DevicePairingKinds::ConfirmOnly | DevicePairingKinds::ConfirmPinMatch;
        let pending = custom
            .PairWithProtectionLevelAsync(kinds, DevicePairingProtectionLevel::EncryptionAndAuthentication)
            .map_err(none)?;
        // The code arrives on another thread while the pairing waits.
        if let Ok(request) = requests.recv_timeout(Duration::from_secs(30)) {
            let code = request.args.Pin().map(|p| p.to_string_lossy()).ok().filter(|p| !p.is_empty());
            let accept = match &code {
                Some(_) => {
                    tell(Stage::Pairing { code });
                    control.ask()
                }
                None => true,
            };
            if accept {
                let _ = request.args.Accept();
            }
            let _ = request.deferral.Complete();
        }
        let status = pending.join().and_then(|r| r.Status()).map_err(none)?;
        let _ = custom.RemovePairingRequested(token);
        if status == DevicePairingResultStatus::Paired || status == DevicePairingResultStatus::AlreadyPaired {
            Ok(())
        } else {
            Err(String::new())
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_cameras_advertisement() {
        // As seen from a GR IV HDF that was switched off, with another serial.
        let off = [0xDA, 0x01, 0x08, 0x02, 0x87, 0xD6, 0x12, 0x00, 0x03, 0x00];
        assert_eq!(advert(&off), Some(Advert { model: 8, on: false }));
        assert_eq!(advert(&off[..9]), None);
        assert_eq!(advert(b"something else"), None);
        assert!(kind(7).is_ok() && kind(8).is_ok());
        assert!(kind(9).is_err() && kind(1).is_err() && kind(2).is_err());
    }
}
