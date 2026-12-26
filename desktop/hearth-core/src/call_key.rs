//! One encryption key per call, whether the chat is encrypted or not (docs/API.md of hearth-server, "Encrypted calls").
//!
//! The first device in makes 32 random bytes and wraps them to every device of the chat's members; the server keeps the
//! wraps and can't open them. Whoever is in the call wraps the key for a device that has none yet. It doesn't need the
//! chats' group key, so a computer that was never let in to the encrypted chats can still call.

use std::time::Duration;

use serde::{Deserialize, Serialize};
use serde_json::json;

use crate::api::{escape, ApiClient};
use crate::e2ee::{b64, key_id_of, primitives::random_bytes, unwrap_for, wrap_for, E2ee, E2eeApi};
use crate::error::{Error, Result};
use crate::models::WrapDto;

const POLL: Duration = Duration::from_millis(500);
const POLLS: u32 = 20;

/// How the server says a call is encrypted. Missing: a server from before call keys.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(default, rename_all = "camelCase")]
pub struct CallEncryption {
    pub mode: String,
    pub key_id: Option<String>,
    pub wrap: Option<WrapDto>,
}

/// The key of a call this computer is in.
#[derive(Clone, PartialEq)]
pub struct CallKey {
    pub id: String,
    bytes: [u8; 32],
}

impl std::fmt::Debug for CallKey {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "CallKey({})", self.id)
    }
}

impl CallKey {
    fn new(bytes: [u8; 32]) -> CallKey {
        CallKey { id: key_id_of(&bytes), bytes }
    }
    fn fresh() -> CallKey {
        CallKey::new(random_bytes(32).try_into().expect("32 bytes"))
    }
    /// The text every client gives LiveKit.
    pub fn secret(&self) -> String {
        b64(&self.bytes)
    }
}

fn info(room: &str) -> String {
    format!("hearth:callwrap:{room}")
}

/// Opens a wrap made for this device. `None` when it isn't for it, for another call, or not the key it says it is.
fn open(secret: &[u8], room: &str, key_id: &str, wrap: &WrapDto) -> Option<CallKey> {
    let key = CallKey::new(unwrap_for(secret, wrap, &info(room))?.try_into().ok()?);
    (key.id == key_id).then_some(key)
}

#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(default, rename_all = "camelCase")]
pub struct KeyDevice {
    pub id: String,
    pub public_key: String,
}

/// The server's side of it; tests use a fake.
pub(crate) trait CallKeyApi {
    async fn devices(&self, room: &str) -> Result<Vec<KeyDevice>>;
    async fn current(&self, room: &str, key_device: &str) -> Result<CallEncryption>;
    async fn claim(&self, room: &str, key_device: &str, key_id: &str, wraps: Vec<serde_json::Value>) -> Result<CallEncryption>;
}

impl CallKeyApi for ApiClient {
    async fn devices(&self, room: &str) -> Result<Vec<KeyDevice>> {
        #[derive(Default, Deserialize)]
        #[serde(default)]
        struct Devices {
            devices: Vec<KeyDevice>,
        }
        Ok(self.get_json::<Devices>(&format!("api/rooms/{}/call/devices", escape(room))).await?.devices)
    }
    async fn current(&self, room: &str, key_device: &str) -> Result<CallEncryption> {
        self.get_json(&format!("api/rooms/{}/call/key?keyDevice={}", escape(room), escape(key_device))).await
    }
    async fn claim(&self, room: &str, key_device: &str, key_id: &str, wraps: Vec<serde_json::Value>) -> Result<CallEncryption> {
        self.post_json(&format!("api/rooms/{}/call/key", escape(room)), &json!({ "keyDevice": key_device, "keyId": key_id, "wraps": wraps })).await
    }
}

fn wrapped(key: &CallKey, room: &str, device: &KeyDevice) -> Option<serde_json::Value> {
    let w = wrap_for(&crate::e2ee::unb64(&device.public_key).ok()?, &key.bytes, &info(room)).ok()?;
    Some(json!({ "device": device.id, "eph": w.eph, "n": w.n, "ct": w.ct }))
}

/// Gets the key of a call: the one already held when it is still the right one, the one wrapped for this device, or a
/// new one when the call has none.
pub(crate) async fn obtain<A: E2eeApi>(api: &impl CallKeyApi, e2ee: &E2ee<A>, room: &str, first: CallEncryption, held: Option<CallKey>) -> Result<CallKey> {
    let me = e2ee.device_id();
    let secret = e2ee.secret()?;
    let mut now = first;
    for _ in 0..POLLS {
        match now.key_id.clone() {
            Some(id) => {
                if let Some(k) = held.as_ref().filter(|k| k.id == id) {
                    return Ok(k.clone());
                }
                if let Some(k) = now.wrap.as_ref().and_then(|w| open(&secret, room, &id, w)) {
                    return Ok(k);
                }
            }
            None => {
                let key = CallKey::fresh();
                let wraps = api.devices(room).await?.iter().filter_map(|d| wrapped(&key, room, d)).collect();
                now = api.claim(room, &me, &key.id, wraps).await?;
                if now.key_id.as_deref() == Some(key.id.as_str()) {
                    return Ok(key);
                }
                continue; // someone was quicker: theirs counts
            }
        }
        tokio::time::sleep(POLL).await;
        // One failed look is no reason to give up.
        if let Ok(next) = api.current(room, &me).await {
            now = next;
        }
    }
    Err(Error::Crypto("Couldn't get the key for this call. Try again.".into()))
}

/// Hands the key of a call this computer is in to one more device.
pub(crate) async fn hand_over(api: &impl CallKeyApi, my_device: &str, room: &str, key: &CallKey, to: &KeyDevice) -> Result<()> {
    if let Some(w) = wrapped(key, room, to) {
        api.claim(room, my_device, &key.id, vec![w]).await?;
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::e2ee::{primitives::public_from_private, MemoryKeyStore};
    use crate::models::{DeviceRegistration, E2eeDevice};
    use parking_lot::Mutex;
    use std::sync::Arc;

    struct NoServer;
    impl E2eeApi for NoServer {
        async fn e2ee_register_device(&self, _: &str, _: &str) -> Result<DeviceRegistration> {
            unreachable!()
        }
        async fn get_e2ee_devices(&self) -> Result<Vec<E2eeDevice>> {
            unreachable!()
        }
        async fn e2ee_wrap(&self, _: &str, _: &str, _: &str, _: &WrapDto) -> Result<()> {
            unreachable!()
        }
        async fn e2ee_wraps_of(&self, _: &str) -> Result<Vec<WrapDto>> {
            unreachable!()
        }
    }

    #[derive(Default)]
    struct Fake {
        devices: Mutex<Vec<KeyDevice>>,
        key: Mutex<Option<String>>,
        wraps: Mutex<Vec<(String, WrapDto)>>,
        looks: Mutex<u32>,
    }
    impl CallKeyApi for Fake {
        async fn devices(&self, _: &str) -> Result<Vec<KeyDevice>> {
            Ok(self.devices.lock().clone())
        }
        async fn current(&self, _: &str, key_device: &str) -> Result<CallEncryption> {
            *self.looks.lock() += 1;
            let wrap = self.wraps.lock().iter().find(|(d, _)| d == key_device).map(|(_, w)| w.clone());
            Ok(CallEncryption { mode: "call".into(), key_id: self.key.lock().clone(), wrap })
        }
        async fn claim(&self, room: &str, key_device: &str, key_id: &str, wraps: Vec<serde_json::Value>) -> Result<CallEncryption> {
            {
                let mut k = self.key.lock();
                if k.get_or_insert_with(|| key_id.to_string()).as_str() == key_id {
                    for w in wraps {
                        self.wraps.lock().push((w["device"].as_str().unwrap().into(), serde_json::from_value(w).unwrap()));
                    }
                }
            }
            self.current(room, key_device).await
        }
    }

    fn person(fake: &Fake, id: &str) -> E2ee<NoServer> {
        let e = E2ee::new(NoServer, Arc::new(MemoryKeyStore::new(id)));
        let public_key = b64(&public_from_private(&e.secret().unwrap()).unwrap());
        fake.devices.lock().push(KeyDevice { id: id.into(), public_key });
        e
    }
    fn start() -> CallEncryption {
        CallEncryption { mode: "call".into(), ..Default::default() }
    }

    #[tokio::test]
    async fn the_first_makes_the_key_and_the_next_opens_it() {
        let f = Fake::default();
        let (ann, bob) = (person(&f, "ann"), person(&f, "bob"));
        let made = obtain(&f, &ann, "r", start(), None).await.unwrap();
        // bob asked before ann's claim was in: his own loses
        let got = obtain(&f, &bob, "r", start(), None).await.unwrap();
        assert_eq!(made, got);
        assert_eq!(made.secret(), got.secret());
    }

    #[tokio::test(start_paused = true)]
    async fn a_device_nobody_knew_gets_the_key_from_the_call() {
        let f = Fake::default();
        let ann = person(&f, "ann");
        let made = obtain(&f, &ann, "r", start(), None).await.unwrap();
        let bob = person(&f, "bob");
        let first = f.current("r", "bob").await.unwrap();
        assert!(first.wrap.is_none());
        let to = f.devices.lock()[1].clone();
        let (got, handed) = tokio::join!(obtain(&f, &bob, "r", first, None), async {
            tokio::time::sleep(Duration::from_secs(2)).await;
            hand_over(&f, "ann", "r", &made, &to).await
        });
        handed.unwrap();
        assert_eq!(got.unwrap(), made);
    }

    #[tokio::test(start_paused = true)]
    async fn gives_up_when_nobody_hands_it_over() {
        let f = Fake::default();
        let ann = person(&f, "ann");
        obtain(&f, &ann, "r", start(), None).await.unwrap();
        let bob = person(&f, "bob");
        let first = f.current("r", "bob").await.unwrap();
        assert!(obtain(&f, &bob, "r", first, None).await.is_err());
        assert!(*f.looks.lock() >= POLLS);
    }

    #[tokio::test]
    async fn a_key_already_held_is_kept_only_while_it_is_the_calls_key() {
        let f = Fake::default();
        let ann = person(&f, "ann");
        let made = obtain(&f, &ann, "r", start(), None).await.unwrap();
        f.wraps.lock().clear();
        let now = f.current("r", "ann").await.unwrap();
        assert_eq!(obtain(&f, &ann, "r", now, Some(made.clone())).await.unwrap(), made);
        *f.key.lock() = None;
        assert_ne!(obtain(&f, &ann, "r", start(), Some(made.clone())).await.unwrap(), made);
    }

    #[test]
    fn a_wrap_opens_only_for_its_chat_and_as_the_key_it_names() {
        let secret = random_bytes(32);
        let to = KeyDevice { id: "d".into(), public_key: b64(&public_from_private(&secret).unwrap()) };
        let key = CallKey::fresh();
        let w: WrapDto = serde_json::from_value(wrapped(&key, "r", &to).unwrap()).unwrap();
        assert_eq!(open(&secret, "r", &key.id, &w), Some(key.clone()));
        assert_eq!(open(&secret, "other", &key.id, &w), None);
        assert_eq!(open(&secret, "r", "000000000000", &w), None);
        assert_eq!(open(&random_bytes(32), "r", &key.id, &w), None);
        // and a chat's group key can't be passed off as a call's
        assert!(crate::e2ee::unwrap(&secret, &w).is_none());
    }

    #[test]
    fn debug_never_shows_the_key() {
        let key = CallKey::fresh();
        assert!(!format!("{key:?}").contains(&key.secret()));
    }
}
