//! Compact BLE discovery beacon (`16`-byte Manufacturer Specific Data) for Wi-Fi TCP handoff.
//!
//! Security invariant: **never** advertises pairing PIN, QR token, or bearer credentials.
//! Phones use the advertised `(IPv4, port, ephemeral nonce)` solely as a discovery hint and
//! verify reachability via `GET /api/health` over direct Wi-Fi TCP before pairing or syncing.

use std::net::Ipv4Addr;
use std::sync::mpsc::{self, Sender};
use std::sync::{Arc, Mutex};

/// Bluetooth SIG reserved company ID for private/testing manufacturer data.
pub const BLE_COMPANY_ID: u16 = 0xFFFF;
/// Protocol magic bytes (`"OD"` = OrbitalDrop).
pub const BLE_MAGIC: [u8; 2] = [0x4F, 0x44];
/// Wire format version.
pub const BLE_VERSION: u8 = 0x01;
/// Exact legacy BLE advertisement payload length (well within 27-byte manufacturer data limit).
pub const BLE_PAYLOAD_LEN: usize = 16;

/// Flag bit: desktop TCP HTTP/WS server is actively listening.
pub const FLAG_HOST_LISTENING: u8 = 1 << 0;
/// Flag bit: Windows Mobile Hotspot direct AP is active.
pub const FLAG_HOTSPOT_ACTIVE: u8 = 1 << 1;

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct BleBeaconPacket {
    pub version: u8,
    pub flags: u8,
    pub ip: Ipv4Addr,
    pub port: u16,
    pub nonce: u32,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum BleBeaconStatus {
    Off,
    Starting,
    Advertising {
        ip: Ipv4Addr,
        port: u16,
        nonce: u32,
    },
    Unsupported(String),
    Error(String),
}

/// Computes CRC-16/CCITT-FALSE (poly `0x1021`, init `0xFFFF`).
pub fn crc16_ccitt(bytes: &[u8]) -> u16 {
    let mut crc: u16 = 0xFFFF;
    for &b in bytes {
        crc ^= (b as u16) << 8;
        for _ in 0..8 {
            if (crc & 0x8000) != 0 {
                crc = (crc << 1) ^ 0x1021;
            } else {
                crc <<= 1;
            }
        }
    }
    crc
}

/// Packs `(ip, port, nonce, flags)` into a CRC-16 protected 16-byte BLE payload.
pub fn build_beacon_payload(
    ip: Ipv4Addr,
    port: u16,
    nonce: u32,
    flags: u8,
) -> [u8; BLE_PAYLOAD_LEN] {
    let mut out = [0u8; BLE_PAYLOAD_LEN];
    out[0] = BLE_MAGIC[0];
    out[1] = BLE_MAGIC[1];
    out[2] = BLE_VERSION;
    out[3] = flags;
    out[4..8].copy_from_slice(&ip.octets());
    out[8..10].copy_from_slice(&port.to_be_bytes());
    out[10..14].copy_from_slice(&nonce.to_be_bytes());
    let crc = crc16_ccitt(&out[0..14]);
    out[14..16].copy_from_slice(&crc.to_be_bytes());
    out
}

/// Parses and CRC-verifies a 16-byte OrbitalDrop BLE beacon frame.
#[allow(dead_code)]
pub fn parse_beacon_payload(data: &[u8]) -> Option<BleBeaconPacket> {
    if data.len() != BLE_PAYLOAD_LEN {
        return None;
    }
    if data[0] != BLE_MAGIC[0] || data[1] != BLE_MAGIC[1] || data[2] != BLE_VERSION {
        return None;
    }
    let expected = crc16_ccitt(&data[0..14]);
    let actual = u16::from_be_bytes([data[14], data[15]]);
    if expected != actual {
        return None;
    }
    let ip = Ipv4Addr::new(data[4], data[5], data[6], data[7]);
    let port = u16::from_be_bytes([data[8], data[9]]);
    if port == 0 {
        return None;
    }
    let nonce = u32::from_be_bytes([data[10], data[11], data[12], data[13]]);
    Some(BleBeaconPacket {
        version: data[2],
        flags: data[3],
        ip,
        port,
        nonce,
    })
}

enum BleCmd {
    Publish {
        ip: Ipv4Addr,
        port: u16,
        nonce: u32,
        flags: u8,
    },
    Stop,
    Shutdown,
}

/// Thread-safe handle driving native WinRT BLE LE advertising without blocking the UI thread.
pub struct BleBeaconHandle {
    tx: Sender<BleCmd>,
    status: Arc<Mutex<BleBeaconStatus>>,
    current_key: Mutex<Option<(Ipv4Addr, u16, u32, u8)>>,
}

impl BleBeaconHandle {
    pub fn spawn() -> Self {
        let (tx, rx) = mpsc::channel::<BleCmd>();
        let status = Arc::new(Mutex::new(BleBeaconStatus::Off));
        let status_bg = Arc::clone(&status);

        std::thread::Builder::new()
            .name("orbitaldrop-ble".to_string())
            .spawn(move || run_ble_worker(rx, status_bg))
            .expect("spawn ble worker");

        Self {
            tx,
            status,
            current_key: Mutex::new(None),
        }
    }

    /// Publishes or refreshes the BLE beacon only when `(ip, port, nonce, flags)` changes.
    pub fn sync(&self, enabled: bool, ip: Ipv4Addr, port: u16, nonce: u32, flags: u8) {
        if !enabled {
            self.stop();
            return;
        }
        let next = (ip, port, nonce, flags);
        let mut guard = self.current_key.lock().unwrap_or_else(|e| e.into_inner());
        if *guard == Some(next) {
            return;
        }
        *guard = Some(next);
        drop(guard);
        if let Ok(mut st) = self.status.lock() {
            *st = BleBeaconStatus::Starting;
        }
        let _ = self.tx.send(BleCmd::Publish {
            ip,
            port,
            nonce,
            flags,
        });
    }

    pub fn stop(&self) {
        let mut guard = self.current_key.lock().unwrap_or_else(|e| e.into_inner());
        if guard.is_none() {
            return;
        }
        *guard = None;
        drop(guard);
        let _ = self.tx.send(BleCmd::Stop);
    }

    pub fn status(&self) -> BleBeaconStatus {
        self.status
            .lock()
            .map(|g| g.clone())
            .unwrap_or(BleBeaconStatus::Off)
    }
}

impl Drop for BleBeaconHandle {
    fn drop(&mut self) {
        let _ = self.tx.send(BleCmd::Shutdown);
    }
}

#[cfg(windows)]
fn run_ble_worker(rx: mpsc::Receiver<BleCmd>, status: Arc<Mutex<BleBeaconStatus>>) {
    use windows::Devices::Bluetooth::Advertisement::{
        BluetoothLEAdvertisement, BluetoothLEAdvertisementPublisher, BluetoothLEManufacturerData,
    };
    use windows::Devices::Bluetooth::BluetoothAdapter;
    use windows::Storage::Streams::DataWriter;

    let set_status = |next: BleBeaconStatus| {
        if let Ok(mut g) = status.lock() {
            *g = next;
        }
    };

    let check_support = || -> Result<bool, String> {
        let adapter_op = BluetoothAdapter::GetDefaultAsync().map_err(|e| e.to_string())?;
        let adapter = adapter_op.get().map_err(|e| e.to_string())?;
        let le_ok = adapter.IsLowEnergySupported().map_err(|e| e.to_string())?;
        let periph_ok = adapter
            .IsPeripheralRoleSupported()
            .map_err(|e| e.to_string())?;
        Ok(le_ok && periph_ok)
    };

    let mut active_pub: Option<BluetoothLEAdvertisementPublisher> = None;

    let stop_active = |p: &mut Option<BluetoothLEAdvertisementPublisher>| {
        if let Some(publisher) = p.take() {
            let _ = publisher.Stop();
        }
    };

    while let Ok(cmd) = rx.recv() {
        match cmd {
            BleCmd::Shutdown => {
                stop_active(&mut active_pub);
                set_status(BleBeaconStatus::Off);
                break;
            }
            BleCmd::Stop => {
                stop_active(&mut active_pub);
                set_status(BleBeaconStatus::Off);
            }
            BleCmd::Publish {
                ip,
                port,
                nonce,
                flags,
            } => {
                stop_active(&mut active_pub);

                match check_support() {
                    Ok(false) => {
                        set_status(BleBeaconStatus::Unsupported(
                            "Adapter lacks BLE peripheral role".to_string(),
                        ));
                        continue;
                    }
                    Err(e) => {
                        set_status(BleBeaconStatus::Unsupported(format!(
                            "Bluetooth unavailable: {e}"
                        )));
                        continue;
                    }
                    Ok(true) => {}
                }

                let payload = build_beacon_payload(ip, port, nonce, flags);
                let start_res = (|| -> windows::core::Result<BluetoothLEAdvertisementPublisher> {
                    let dw = DataWriter::new()?;
                    dw.WriteBytes(&payload)?;
                    let buf = dw.DetachBuffer()?;
                    let mfr = BluetoothLEManufacturerData::Create(BLE_COMPANY_ID, &buf)?;
                    let adv = BluetoothLEAdvertisement::new()?;
                    adv.ManufacturerData()?.Append(&mfr)?;
                    let publisher = BluetoothLEAdvertisementPublisher::Create(&adv)?;
                    publisher.Start()?;
                    Ok(publisher)
                })();

                match start_res {
                    Ok(publisher) => {
                        active_pub = Some(publisher);
                        set_status(BleBeaconStatus::Advertising { ip, port, nonce });
                    }
                    Err(e) => {
                        set_status(BleBeaconStatus::Error(format!("BLE start failed: {e}")));
                    }
                }
            }
        }
    }
}

#[cfg(not(windows))]
fn run_ble_worker(rx: mpsc::Receiver<BleCmd>, status: Arc<Mutex<BleBeaconStatus>>) {
    if let Ok(mut g) = status.lock() {
        *g = BleBeaconStatus::Unsupported("BLE beacon requires Windows 10/11".to_string());
    }
    while let Ok(cmd) = rx.recv() {
        if matches!(cmd, BleCmd::Shutdown) {
            break;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn round_trips_valid_16_byte_beacon_packet() {
        let ip = Ipv4Addr::new(192, 168, 1, 42);
        let bytes = build_beacon_payload(ip, 54321, 0xCAFE_BABE, FLAG_HOST_LISTENING);
        assert_eq!(bytes.len(), BLE_PAYLOAD_LEN);
        let parsed = parse_beacon_payload(&bytes).expect("valid packet must parse");
        assert_eq!(parsed.version, BLE_VERSION);
        assert_eq!(parsed.flags, FLAG_HOST_LISTENING);
        assert_eq!(parsed.ip, ip);
        assert_eq!(parsed.port, 54321);
        assert_eq!(parsed.nonce, 0xCAFE_BABE);
    }

    #[test]
    fn crc16_rejects_every_single_bit_flip_across_128_bits() {
        let base = build_beacon_payload(
            Ipv4Addr::new(10, 0, 0, 7),
            54321,
            0x1234_5678,
            FLAG_HOST_LISTENING | FLAG_HOTSPOT_ACTIVE,
        );
        assert!(parse_beacon_payload(&base).is_some());
        for byte_idx in 0..BLE_PAYLOAD_LEN {
            for bit in 0..8 {
                let mut mutated = base;
                mutated[byte_idx] ^= 1 << bit;
                assert!(
                    parse_beacon_payload(&mutated).is_none(),
                    "bit flip at byte {byte_idx} bit {bit} should fail CRC-16/header"
                );
            }
        }
    }

    #[test]
    fn rejects_wrong_length_magic_version_and_zero_port() {
        assert!(parse_beacon_payload(&[0u8; 15]).is_none());
        let zero_port = build_beacon_payload(Ipv4Addr::new(192, 168, 1, 5), 0, 1, 1);
        assert!(parse_beacon_payload(&zero_port).is_none());
        let mut bad_magic = build_beacon_payload(Ipv4Addr::new(192, 168, 1, 5), 54321, 1, 1);
        bad_magic[0] = b'X';
        let crc = crc16_ccitt(&bad_magic[0..14]);
        bad_magic[14..16].copy_from_slice(&crc.to_be_bytes());
        assert!(parse_beacon_payload(&bad_magic).is_none());
    }
}
