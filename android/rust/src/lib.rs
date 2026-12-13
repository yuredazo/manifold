mod json;

use jni::JNIEnv;
use jni::objects::{JByteArray, JClass, JObjectArray, JString};
use jni::sys::{jboolean, jbyteArray, jdouble, jint, jlong, jstring};
use json::{Parsed, address, device, device_from, field, flag, number, text};
use manifold_protocol::crypto::KeyPair;
use manifold_protocol::devices::{DeviceBook, Identity};
use manifold_protocol::endpoint::{Endpoint, Event};
use manifold_protocol::wire::Address;
use serde_json::{Value, json};
use std::panic::{AssertUnwindSafe, catch_unwind};
use std::sync::atomic::{AtomicI64, Ordering};
use std::sync::{Arc, Mutex};
use std::time::{SystemTime, UNIX_EPOCH};

const VIDEO: u8 = 1;
const AUDIO: u8 = 2;

struct Bridge {
    endpoint: Endpoint,
    now: Arc<AtomicI64>,
    saved: Arc<Mutex<Option<String>>>,
}

impl Bridge {
    // Every call hands back what it produced, so Kotlin never has to ask twice:
    // datagrams to send, then media to send, then video and audio that arrived, then the other events and any change to the book as JSON.
    fn output(&mut self) -> Vec<u8> {
        let mut out = Vec::new();
        for queue in [self.endpoint.take_outgoing(), self.endpoint.take_media()] {
            put_u32(&mut out, queue.len());
            for (to, bytes) in queue {
                put_text(&mut out, &to.host);
                out.extend_from_slice(&to.port.to_be_bytes());
                put_bytes(&mut out, &bytes);
            }
        }
        let mut media = Vec::new();
        let mut events = Vec::new();
        for event in self.endpoint.take_events() {
            match event {
                Event::Video(from, stream_id, fragment) => media.push((VIDEO, from.public_key, stream_id, 0, fragment)),
                Event::Audio(from, stream_id, timestamp, frame) => media.push((AUDIO, from.public_key, stream_id, timestamp, frame)),
                other => events.extend(json::event(&other)),
            }
        }
        put_u32(&mut out, media.len());
        for (kind, key, stream_id, timestamp, bytes) in media {
            out.push(kind);
            put_text(&mut out, &key);
            out.extend_from_slice(&stream_id.to_be_bytes());
            out.extend_from_slice(&timestamp.to_be_bytes());
            put_bytes(&mut out, &bytes);
        }
        let mut report = json!({ "events": events });
        if let Some(saved) = self.saved.lock().unwrap_or_else(|poisoned| poisoned.into_inner()).take() {
            report["book"] = json!({ "saved": saved, "devices": self.devices() });
        }
        put_bytes(&mut out, report.to_string().as_bytes());
        out
    }

    fn devices(&self) -> Vec<Value> {
        self.endpoint.book().devices().iter().map(device).collect()
    }

    fn command(&mut self, command: &Value) -> Parsed<()> {
        let endpoint = &mut self.endpoint;
        let key = || text(command, "publicKey");
        match text(command, "command")?.as_str() {
            "openPairing" => endpoint.open_pairing(number(command, "durationMs")?),
            "closePairing" => endpoint.close_pairing(),
            "pair" => endpoint.pair(address(&text(command, "address")?)?),
            "confirmPairing" => endpoint.confirm_pairing(flag(command, "accept")?),
            "cancelPairing" => endpoint.cancel_pairing(),
            "connect" => {
                let addresses = field(command, "addresses")?.as_array().ok_or("addresses is not a list")?.iter().map(|it| address(it.as_str().unwrap_or_default())).collect::<Parsed<Vec<Address>>>()?;
                if let Some(device) = endpoint.book().find(&key()?).cloned() {
                    endpoint.connect(&device, addresses);
                }
            }
            "disconnect" => endpoint.disconnect(&key()?),
            "unpair" => endpoint.unpair(&key()?),
            "send" => endpoint.send_to(&key()?, &json::control_from(field(command, "control")?)?),
            "put" => endpoint.book_mut().put(device_from(field(command, "device")?)?),
            // Android knows only some of a device's switches, so it changes the ones it names and leaves the rest as they are.
            "patch" => {
                let (receive, send) = (command.get("receive").and_then(Value::as_bool), command.get("send").and_then(Value::as_bool));
                endpoint.book_mut().update(&key()?, |known| {
                    let mut changed = known.clone();
                    changed.receive = receive.unwrap_or(known.receive);
                    changed.send = send.unwrap_or(known.send);
                    changed
                });
            }
            "reachedAt" => {
                let at = text(command, "address")?;
                endpoint.book_mut().update(&key()?, |known| known.reached_at(&at));
            }
            "alsoAt" => {
                let told: Vec<String> = field(command, "addresses")?.as_array().ok_or("addresses is not a list")?.iter().filter_map(|it| it.as_str().map(str::to_string)).collect();
                endpoint.book_mut().update(&key()?, |known| known.also_at(&told));
            }
            "remove" => endpoint.book_mut().remove(&key()?),
            other => return Err(format!("no command called {other}")),
        }
        Ok(())
    }
}

fn put_u32(out: &mut Vec<u8>, value: usize) {
    out.extend_from_slice(&(value as u32).to_be_bytes());
}

fn put_bytes(out: &mut Vec<u8>, bytes: &[u8]) {
    put_u32(out, bytes.len());
    out.extend_from_slice(bytes);
}

fn put_text(out: &mut Vec<u8>, text: &str) {
    out.extend_from_slice(&(text.len() as u16).to_be_bytes());
    out.extend_from_slice(text.as_bytes());
}

// A Rust panic must not cross into the JVM: it becomes an IllegalStateException, and the hub treats it like a dropped link.
fn guarded<'l, T>(env: &mut JNIEnv<'l>, fallback: T, body: impl FnOnce(&mut JNIEnv<'l>) -> Result<T, String>) -> T {
    let outcome = catch_unwind(AssertUnwindSafe(|| body(&mut *env)));
    let message = match outcome {
        Ok(Ok(value)) => return value,
        Ok(Err(message)) => message,
        Err(panic) => panic.downcast_ref::<&str>().map(|it| it.to_string()).or_else(|| panic.downcast_ref::<String>().cloned()).unwrap_or_else(|| "the native endpoint failed".into()),
    };
    let _ = env.throw_new("java/lang/IllegalStateException", message);
    fallback
}

fn bridge<'a>(handle: jlong) -> &'a mut Bridge {
    // SAFETY: handle came from create and is only used from the network thread until destroy.
    unsafe { &mut *(handle as *mut Bridge) }
}

fn wall_clock() -> i64 {
    SystemTime::now().duration_since(UNIX_EPOCH).map_or(0, |since| since.as_millis() as i64)
}

fn reply(env: &mut JNIEnv, handle: jlong) -> Result<jbyteArray, String> {
    let out = bridge(handle).output();
    Ok(env.byte_array_from_slice(&out).map_err(|error| error.to_string())?.into_raw())
}

fn string(env: &mut JNIEnv, value: &JString) -> Result<String, String> {
    Ok(env.get_string(value).map_err(|error| error.to_string())?.into())
}

fn bytes(env: &JNIEnv, value: &JByteArray) -> Result<Vec<u8>, String> {
    env.convert_byte_array(value).map_err(|error| error.to_string())
}

#[unsafe(no_mangle)]
pub extern "system" fn Java_dev_mkzk_manifold_hub_network_core_Core_create<'l>(
    mut env: JNIEnv<'l>,
    _: JClass<'l>,
    private_key: JByteArray<'l>,
    name: JString<'l>,
    stored: JString<'l>,
    now: jlong,
) -> jlong {
    guarded(&mut env, 0, |env| {
        let private: [u8; 32] = bytes(env, &private_key)?.try_into().map_err(|_| "the private key is not 32 bytes".to_string())?;
        let name = string(env, &name)?;
        let stored = if stored.is_null() { None } else { Some(string(env, &stored)?) };
        let saved = Arc::new(Mutex::new(None));
        let sink = saved.clone();
        let book = DeviceBook::new(stored.as_deref(), move |text| *sink.lock().unwrap_or_else(|poisoned| poisoned.into_inner()) = Some(text.to_string()));
        let clock = Arc::new(AtomicI64::new(now));
        let reading = clock.clone();
        let endpoint = Endpoint::new(Identity { keys: KeyPair::from_private(private), name }, book, move || reading.load(Ordering::Relaxed), wall_clock);
        Ok(Box::into_raw(Box::new(Bridge { endpoint, now: clock, saved })) as jlong)
    })
}

#[unsafe(no_mangle)]
pub extern "system" fn Java_dev_mkzk_manifold_hub_network_core_Core_destroy(_: JNIEnv, _: JClass, handle: jlong) {
    if handle != 0 {
        // SAFETY: handle came from create, and Kotlin forgets it after this call.
        drop(unsafe { Box::from_raw(handle as *mut Bridge) });
    }
}

#[unsafe(no_mangle)]
pub extern "system" fn Java_dev_mkzk_manifold_hub_network_core_Core_devices<'l>(mut env: JNIEnv<'l>, _: JClass<'l>, handle: jlong) -> jstring {
    guarded(&mut env, std::ptr::null_mut(), |env| {
        let list = Value::Array(bridge(handle).devices()).to_string();
        Ok(env.new_string(list).map_err(|error| error.to_string())?.into_raw())
    })
}

#[unsafe(no_mangle)]
pub extern "system" fn Java_dev_mkzk_manifold_hub_network_core_Core_datagram<'l>(
    mut env: JNIEnv<'l>,
    _: JClass<'l>,
    handle: jlong,
    now: jlong,
    host: JString<'l>,
    port: jint,
    datagram: JByteArray<'l>,
) -> jbyteArray {
    guarded(&mut env, std::ptr::null_mut(), |env| {
        let from = Address::new(string(env, &host)?, u16::try_from(port).map_err(|_| format!("port {port}"))?);
        let datagram = bytes(env, &datagram)?;
        let bridge = bridge(handle);
        bridge.now.store(now, Ordering::Relaxed);
        bridge.endpoint.on_datagram(from, &datagram);
        reply(env, handle)
    })
}

#[unsafe(no_mangle)]
pub extern "system" fn Java_dev_mkzk_manifold_hub_network_core_Core_tick<'l>(mut env: JNIEnv<'l>, _: JClass<'l>, handle: jlong, now: jlong) -> jbyteArray {
    guarded(&mut env, std::ptr::null_mut(), |env| {
        let bridge = bridge(handle);
        bridge.now.store(now, Ordering::Relaxed);
        bridge.endpoint.tick();
        reply(env, handle)
    })
}

#[unsafe(no_mangle)]
pub extern "system" fn Java_dev_mkzk_manifold_hub_network_core_Core_command<'l>(mut env: JNIEnv<'l>, _: JClass<'l>, handle: jlong, now: jlong, command: JString<'l>) -> jbyteArray {
    guarded(&mut env, std::ptr::null_mut(), |env| {
        let command: Value = serde_json::from_str(&string(env, &command)?).map_err(|error| error.to_string())?;
        let bridge = bridge(handle);
        bridge.now.store(now, Ordering::Relaxed);
        bridge.command(&command)?;
        reply(env, handle)
    })
}

#[unsafe(no_mangle)]
pub extern "system" fn Java_dev_mkzk_manifold_hub_network_core_Core_sendVideo<'l>(
    mut env: JNIEnv<'l>,
    _: JClass<'l>,
    handle: jlong,
    now: jlong,
    public_key: JString<'l>,
    stream_id: jint,
    fragments: JObjectArray<'l>,
) -> jbyteArray {
    guarded(&mut env, std::ptr::null_mut(), |env| {
        let key = string(env, &public_key)?;
        let count = env.get_array_length(&fragments).map_err(|error| error.to_string())?;
        let mut list = Vec::with_capacity(count as usize);
        for index in 0..count {
            let item = JByteArray::from(env.get_object_array_element(&fragments, index).map_err(|error| error.to_string())?);
            list.push(bytes(env, &item)?);
        }
        let bridge = bridge(handle);
        bridge.now.store(now, Ordering::Relaxed);
        bridge.endpoint.send_video(&key, stream_id as u16, &list);
        reply(env, handle)
    })
}

#[unsafe(no_mangle)]
pub extern "system" fn Java_dev_mkzk_manifold_hub_network_core_Core_sendAudio<'l>(
    mut env: JNIEnv<'l>,
    _: JClass<'l>,
    handle: jlong,
    now: jlong,
    public_key: JString<'l>,
    stream_id: jint,
    timestamp: jint,
    frame: JByteArray<'l>,
) -> jbyteArray {
    guarded(&mut env, std::ptr::null_mut(), |env| {
        let key = string(env, &public_key)?;
        let frame = bytes(env, &frame)?;
        let bridge = bridge(handle);
        bridge.now.store(now, Ordering::Relaxed);
        bridge.endpoint.send_audio(&key, stream_id as u16, timestamp, &frame);
        reply(env, handle)
    })
}

#[unsafe(no_mangle)]
pub extern "system" fn Java_dev_mkzk_manifold_hub_network_core_Core_rttMs<'l>(mut env: JNIEnv<'l>, _: JClass<'l>, handle: jlong, public_key: JString<'l>) -> jdouble {
    guarded(&mut env, -1.0, |env| Ok(bridge(handle).endpoint.rtt_ms(&string(env, &public_key)?).unwrap_or(-1.0)))
}

#[unsafe(no_mangle)]
pub extern "system" fn Java_dev_mkzk_manifold_hub_network_core_Core_isLinked<'l>(mut env: JNIEnv<'l>, _: JClass<'l>, handle: jlong, public_key: JString<'l>) -> jboolean {
    guarded(&mut env, 0, |env| Ok(bridge(handle).endpoint.is_linked(&string(env, &public_key)?) as jboolean))
}

#[unsafe(no_mangle)]
pub extern "system" fn Java_dev_mkzk_manifold_hub_network_core_Core_isDialing<'l>(mut env: JNIEnv<'l>, _: JClass<'l>, handle: jlong, public_key: JString<'l>) -> jboolean {
    guarded(&mut env, 0, |env| Ok(bridge(handle).endpoint.is_dialing(&string(env, &public_key)?) as jboolean))
}
