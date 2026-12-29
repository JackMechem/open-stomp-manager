//! Web Bluetooth, as much of `btleplug` as open-stomp-lib's BLE-MIDI link uses. A page can't scan: a device is "in
//! range" once the user has picked it in the browser's own list (the Connect button), until the page is closed.

use std::fmt;

#[derive(Debug)]
pub struct Error(String);
impl fmt::Display for Error {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.0)
    }
}
impl std::error::Error for Error {}
pub type Result<T> = std::result::Result<T, Error>;

pub mod api {
    use std::collections::{BTreeSet, HashMap};
    use std::future::Future;
    use std::pin::Pin;

    use futures_util::Stream;
    use uuid::Uuid;

    pub use super::Result;
    pub use super::platform::PeripheralId;

    #[derive(Default, Debug, Clone)]
    pub struct ScanFilter {
        pub services: Vec<Uuid>,
    }
    #[derive(Debug, Clone, Copy, PartialEq, Eq)]
    pub enum WriteType {
        WithResponse,
        WithoutResponse,
    }
    #[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord)]
    pub struct Characteristic {
        pub uuid: Uuid,
    }
    #[derive(Debug, Clone)]
    pub struct ValueNotification {
        pub uuid: Uuid,
        pub value: Vec<u8>,
    }
    #[derive(Debug, Clone, Default)]
    pub struct PeripheralProperties {
        pub local_name: Option<String>,
        pub services: Vec<Uuid>,
    }
    #[derive(Debug, Clone)]
    pub enum CentralEvent {
        DeviceDiscovered(PeripheralId),
        DeviceUpdated(PeripheralId),
        DeviceDisconnected(PeripheralId),
        RssiUpdate { id: PeripheralId, rssi: i16 },
        ServicesAdvertisement { id: PeripheralId, services: Vec<Uuid> },
        ServiceDataAdvertisement { id: PeripheralId, service_data: HashMap<Uuid, Vec<u8>> },
        ManufacturerDataAdvertisement { id: PeripheralId, manufacturer_data: HashMap<u16, Vec<u8>> },
    }

    type Events<T> = Pin<Box<dyn Stream<Item = T> + Send>>;

    pub trait Manager {
        type Adapter;
        fn adapters(&self) -> impl Future<Output = Result<Vec<Self::Adapter>>> + Send;
    }
    pub trait Central {
        type Peripheral;
        fn events(&self) -> impl Future<Output = Result<Events<CentralEvent>>> + Send;
        fn start_scan(&self, filter: ScanFilter) -> impl Future<Output = Result<()>> + Send;
        fn stop_scan(&self) -> impl Future<Output = Result<()>> + Send;
        fn peripheral(&self, id: &PeripheralId) -> impl Future<Output = Result<Self::Peripheral>> + Send;
    }
    pub trait Peripheral {
        fn id(&self) -> PeripheralId;
        fn mtu(&self) -> u16;
        fn properties(&self) -> impl Future<Output = Result<Option<PeripheralProperties>>> + Send;
        fn is_connected(&self) -> impl Future<Output = Result<bool>> + Send;
        fn connect(&self) -> impl Future<Output = Result<()>> + Send;
        fn disconnect(&self) -> impl Future<Output = Result<()>> + Send;
        fn discover_services(&self) -> impl Future<Output = Result<()>> + Send;
        fn characteristics(&self) -> BTreeSet<Characteristic>;
        fn subscribe(&self, c: &Characteristic) -> impl Future<Output = Result<()>> + Send;
        fn notifications(&self) -> impl Future<Output = Result<Events<ValueNotification>>> + Send;
        fn write(&self, c: &Characteristic, data: &[u8], t: WriteType) -> impl Future<Output = Result<()>> + Send;
    }
}

pub mod platform {
    use std::collections::BTreeSet;
    use std::pin::Pin;
    use std::time::Duration;

    use futures_util::Stream;
    use serde_json::{Value, json};
    use tokio::sync::mpsc::{UnboundedReceiver, unbounded_channel};
    use uuid::Uuid;
    use webhost::{Frame, ask, ask_json};

    use super::api::{self, CentralEvent, Characteristic, PeripheralProperties, ScanFilter, ValueNotification, WriteType};
    use super::{Error, Result};

    const SERVICE: &str = "03b80e5a-ede8-4b33-a751-6ce34ec4c700";
    const MIDI_IO: &str = "7772e5db-3868-4112-a1a9-f2669d106bf3";

    #[derive(Debug, Clone, PartialEq, Eq, Hash, PartialOrd, Ord)]
    pub struct PeripheralId(String);

    struct Receiver<T>(UnboundedReceiver<T>);
    impl<T> Stream for Receiver<T> {
        type Item = T;
        fn poll_next(mut self: Pin<&mut Self>, cx: &mut std::task::Context<'_>) -> std::task::Poll<Option<T>> {
            self.0.poll_recv(cx)
        }
    }

    fn devices() -> Vec<Value> {
        ask_json("ble_list", &json!(null)).ok().and_then(|v| v.as_array().cloned()).unwrap_or_default()
    }

    pub struct Manager;
    impl Manager {
        pub async fn new() -> Result<Manager> {
            Ok(Manager)
        }
    }
    impl api::Manager for Manager {
        type Adapter = Adapter;
        async fn adapters(&self) -> Result<Vec<Adapter>> {
            let there = ask_json("ble_available", &json!(null)).ok() == Some(Value::Bool(true));
            Ok(if there { vec![Adapter] } else { vec![] })
        }
    }

    pub struct Adapter;
    impl api::Central for Adapter {
        type Peripheral = Peripheral;
        /// The picked devices, "seen" once a second; and the ones that disconnect.
        async fn events(&self) -> Result<Pin<Box<dyn Stream<Item = CentralEvent> + Send>>> {
            let (tx, rx) = unbounded_channel();
            std::thread::spawn(move || {
                let mut up: BTreeSet<String> = BTreeSet::new();
                loop {
                    let mut now = BTreeSet::new();
                    for d in devices() {
                        let id = d["id"].as_str().unwrap_or_default().to_string();
                        if d["connected"] == true {
                            now.insert(id.clone());
                        }
                        if tx.send(CentralEvent::DeviceUpdated(PeripheralId(id))).is_err() {
                            return;
                        }
                    }
                    for gone in up.difference(&now) {
                        let _ = tx.send(CentralEvent::DeviceDisconnected(PeripheralId(gone.clone())));
                    }
                    up = now;
                    if tx.is_closed() {
                        return;
                    }
                    std::thread::sleep(Duration::from_secs(1));
                }
            });
            Ok(Box::pin(Receiver(rx)))
        }
        async fn start_scan(&self, _: ScanFilter) -> Result<()> {
            Ok(())
        }
        async fn stop_scan(&self) -> Result<()> {
            Ok(())
        }
        async fn peripheral(&self, id: &PeripheralId) -> Result<Peripheral> {
            Ok(Peripheral { id: id.clone() })
        }
    }

    #[derive(Clone)]
    pub struct Peripheral {
        id: PeripheralId,
    }
    impl Peripheral {
        fn me(&self) -> Option<Value> {
            devices().into_iter().find(|d| d["id"] == self.id.0.as_str())
        }
        fn ask(&self, op: &str) -> Result<()> {
            ask(op, &json!(self.id.0), &[]).map(|_| ()).map_err(Error)
        }
    }
    impl api::Peripheral for Peripheral {
        fn id(&self) -> PeripheralId {
            self.id.clone()
        }
        /// (a page isn't told the size agreed on: the module's usual one, which the pedal's packets fill too)
        fn mtu(&self) -> u16 {
            ask_json("ble_mtu", &json!(self.id.0)).ok().and_then(|v| v.as_u64()).unwrap_or(23) as u16
        }
        async fn properties(&self) -> Result<Option<PeripheralProperties>> {
            let service = Uuid::parse_str(SERVICE).expect("uuid");
            Ok(self.me().map(|d| PeripheralProperties { local_name: d["name"].as_str().map(str::to_owned), services: vec![service] }))
        }
        async fn is_connected(&self) -> Result<bool> {
            Ok(self.me().is_some_and(|d| d["connected"] == true))
        }
        async fn connect(&self) -> Result<()> {
            self.ask("ble_connect")
        }
        async fn disconnect(&self) -> Result<()> {
            self.ask("ble_disconnect")
        }
        /// (`ble_connect` finds the BLE-MIDI characteristic, or fails)
        async fn discover_services(&self) -> Result<()> {
            Ok(())
        }
        fn characteristics(&self) -> BTreeSet<Characteristic> {
            BTreeSet::from([Characteristic { uuid: Uuid::parse_str(MIDI_IO).expect("uuid") }])
        }
        async fn subscribe(&self, _: &Characteristic) -> Result<()> {
            Ok(())
        }
        async fn notifications(&self) -> Result<Pin<Box<dyn Stream<Item = ValueNotification> + Send>>> {
            let id = ask_json("ble_notify", &json!(self.id.0)).map_err(Error)?.as_i64().unwrap_or(-1) as i32;
            let (tx, rx) = unbounded_channel();
            std::thread::spawn(move || {
                let uuid = Uuid::parse_str(MIDI_IO).expect("uuid");
                let mut s = webhost::Stream::new(id);
                // (ends when the device disconnects)
                loop {
                    match s.read(-1) {
                        Frame::Data(value) => {
                            let _ = tx.send(ValueNotification { uuid, value });
                        }
                        Frame::Timeout => {}
                        Frame::Ended => return,
                    }
                }
            });
            Ok(Box::pin(Receiver(rx)))
        }
        async fn write(&self, _: &Characteristic, data: &[u8], _: WriteType) -> Result<()> {
            ask("ble_write", &json!(self.id.0), data).map(|_| ()).map_err(Error)
        }
    }
}
