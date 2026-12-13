mod json;
mod streams;

use jni::JNIEnv;
use jni::objects::{JByteArray, JClass, JString};
use jni::sys::{jboolean, jbyteArray, jdouble, jint, jlong, jstring};
use json::{Parsed, address, device, device_from, field, flag, number, text};
use manifold_protocol::beacon::{self, Beacon};
use manifold_protocol::clipboard::{self, Assembler};
use manifold_protocol::control::Control;
use manifold_protocol::crypto::KeyPair;
use manifold_protocol::devices::{DeviceBook, Identity};
use manifold_protocol::endpoint::{Endpoint, Event};
use manifold_protocol::video::{Frame, split};
use manifold_protocol::wire::Address;
use serde_json::{Value, json};
use std::collections::HashMap;
use std::panic::{AssertUnwindSafe, catch_unwind};
use std::sync::atomic::{AtomicI64, Ordering};
use std::sync::{Arc, Mutex};
use std::time::{SystemTime, UNIX_EPOCH};
use streams::{Receiving, Sending};

type Stream = (String, u16);

struct Bridge {
    endpoint: Endpoint,
    now: Arc<AtomicI64>,
    // The streams' own clock, in nanoseconds, as the encoders and decoders count.
    now_ns: i64,
    saved: Arc<Mutex<Option<String>>>,
    sending: HashMap<Stream, Sending>,
    receiving: HashMap<Stream, Receiving>,
    copies: HashMap<Stream, Assembler>,
}

impl Bridge {
    // Every call hands back what it produced, so Kotlin never has to ask twice: datagrams to send, media to send, audio that
    // arrived, whole frames, what each received stream counted, then the other events and any change to the book as JSON.
    fn output(&mut self) -> Vec<u8> {
        let mut events = Vec::new();
        let mut audio = Vec::new();
        for event in self.endpoint.take_events() {
            match &event {
                Event::Video(from, stream_id, fragment) => {
                    if let Some(stream) = self.receiving.get_mut(&(from.public_key.clone(), *stream_id)) {
                        stream.fragment(fragment, self.now_ns);
                    }
                }
                Event::Audio(from, stream_id, timestamp, frame) => audio.push((from.public_key.clone(), *stream_id, *timestamp, frame.clone())),
                Event::Nack { device, stream_id, frame_id, indexes } => {
                    if let Some(stream) = self.sending.get_mut(&(device.public_key.clone(), *stream_id)) {
                        let fragments = stream.store.fragments(*frame_id, indexes);
                        if !fragments.is_empty() {
                            self.endpoint.send_video(&device.public_key, *stream_id, &fragments);
                        }
                    }
                }
                Event::StreamReport { device, stream_id, fragments, resend_requests, lost_frames, .. } => {
                    if let Some(stream) = self.sending.get_mut(&(device.public_key.clone(), *stream_id))
                        && let Some(kbps) = stream.rate.on_report(*fragments, *resend_requests, *lost_frames, self.now_ns)
                    {
                        events.push(json!({ "event": "bitrate", "publicKey": device.public_key, "streamId": stream_id, "kbps": kbps }));
                    }
                    events.extend(json::event(&event));
                }
                Event::Clipboard { device, stream_id, seq, part, count, data } => {
                    let assembler = self.copies.entry((device.public_key.clone(), *stream_id)).or_default();
                    if let Some(text) = assembler.add(*seq, *part, *count, data.clone()) {
                        events.push(json!({ "event": "copied", "publicKey": device.public_key, "streamId": stream_id, "text": text }));
                    }
                }
                other => events.extend(json::event(other)),
            }
        }
        let mut out = Vec::new();
        for queue in [self.endpoint.take_outgoing(), self.endpoint.take_media()] {
            put_u32(&mut out, queue.len());
            for (to, bytes) in queue {
                put_text(&mut out, &to.host);
                out.extend_from_slice(&to.port.to_be_bytes());
                put_bytes(&mut out, &bytes);
            }
        }
        put_u32(&mut out, audio.len());
        for (key, stream_id, timestamp, frame) in audio {
            put_text(&mut out, &key);
            out.extend_from_slice(&stream_id.to_be_bytes());
            out.extend_from_slice(&timestamp.to_be_bytes());
            put_bytes(&mut out, &frame);
        }
        let changed: Vec<(&Stream, &mut Receiving)> = self.receiving.iter_mut().filter(|(_, stream)| stream.changed()).collect();
        put_u32(&mut out, changed.len());
        for ((key, stream_id), stream) in changed {
            put_text(&mut out, key);
            out.extend_from_slice(&stream_id.to_be_bytes());
            let counts = std::mem::take(&mut stream.counts);
            for value in [counts.fragments, counts.bytes.min(u32::MAX as u64) as u32, counts.resends, counts.lost] {
                out.extend_from_slice(&value.to_be_bytes());
            }
            out.push(counts.keyframe_asked as u8);
            let frames = std::mem::take(&mut stream.frames);
            put_u32(&mut out, frames.len());
            for assembled in frames {
                out.extend_from_slice(&assembled.frame.id.to_be_bytes());
                out.extend_from_slice(&assembled.frame.timestamp.to_be_bytes());
                out.push(assembled.frame.keyframe as u8);
                out.extend_from_slice(&assembled.assembly_time.to_be_bytes());
                put_bytes(&mut out, &assembled.frame.encoded);
            }
        }
        let mut report = json!({ "events": events });
        if let Some(saved) = self.saved.lock().unwrap_or_else(|poisoned| poisoned.into_inner()).take() {
            report["book"] = json!({ "saved": saved, "devices": self.devices() });
        }
        put_bytes(&mut out, report.to_string().as_bytes());
        out
    }

    fn poll(&mut self) {
        for ((key, stream_id), stream) in &mut self.receiving {
            for (frame_id, indexes) in stream.poll(self.now_ns) {
                self.endpoint.send_to(key, &Control::Nack { stream_id: *stream_id, frame_id, indexes });
            }
        }
    }

    fn ask_for_keyframes(&mut self, now_ms: i64) {
        for ((key, stream_id), stream) in &mut self.receiving {
            if stream.keyframe_due(now_ms) {
                self.endpoint.send_to(key, &Control::KeyframeRequest(*stream_id));
            }
        }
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
            // Text over the limit is not sent at all, rather than cut.
            "copy" => {
                let (to, stream_id, seq) = (key()?, number(command, "streamId")? as u16, number(command, "seq")? as u32);
                for part in clipboard::parts(stream_id, seq, &text(command, "text")?).unwrap_or_default() {
                    endpoint.send_to(&to, &part);
                }
            }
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
        Ok(Box::into_raw(Box::new(Bridge { endpoint, now: clock, now_ns: 0, saved, sending: HashMap::new(), receiving: HashMap::new(), copies: HashMap::new() })) as jlong)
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
    now_ns: jlong,
    host: JString<'l>,
    port: jint,
    datagram: JByteArray<'l>,
) -> jbyteArray {
    guarded(&mut env, std::ptr::null_mut(), |env| {
        let from = Address::new(string(env, &host)?, u16::try_from(port).map_err(|_| format!("port {port}"))?);
        let datagram = bytes(env, &datagram)?;
        let bridge = bridge(handle);
        bridge.now.store(now, Ordering::Relaxed);
        bridge.now_ns = now_ns;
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
        bridge.ask_for_keyframes(now);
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
pub extern "system" fn Java_dev_mkzk_manifold_hub_network_core_Core_sendFrame<'l>(
    mut env: JNIEnv<'l>,
    _: JClass<'l>,
    handle: jlong,
    now: jlong,
    produced_ns: jlong,
    public_key: JString<'l>,
    stream_id: jint,
    id: jint,
    timestamp: jint,
    keyframe: jboolean,
    encoded: JByteArray<'l>,
) -> jbyteArray {
    guarded(&mut env, std::ptr::null_mut(), |env| {
        let key = string(env, &public_key)?;
        let frame = Frame { id, timestamp, keyframe: keyframe != 0, encoded: bytes(env, &encoded)? };
        let bridge = bridge(handle);
        bridge.now.store(now, Ordering::Relaxed);
        let stream_id = stream_id as u16;
        if let Some(stream) = bridge.sending.get_mut(&(key.clone(), stream_id)) {
            let fragments = split(&frame);
            stream.store.remember(frame.id, fragments.clone(), produced_ns);
            bridge.endpoint.send_video(&key, stream_id, &fragments);
        }
        reply(env, handle)
    })
}

#[unsafe(no_mangle)]
pub extern "system" fn Java_dev_mkzk_manifold_hub_network_core_Core_startSending<'l>(
    mut env: JNIEnv<'l>,
    _: JClass<'l>,
    handle: jlong,
    public_key: JString<'l>,
    stream_id: jint,
    min_kbps: jint,
    max_kbps: jint,
) {
    guarded(&mut env, (), |env| {
        let key = string(env, &public_key)?;
        bridge(handle).sending.insert((key, stream_id as u16), Sending::new(min_kbps.max(1) as u32, max_kbps.max(min_kbps).max(1) as u32));
        Ok(())
    })
}

#[unsafe(no_mangle)]
pub extern "system" fn Java_dev_mkzk_manifold_hub_network_core_Core_stopSending<'l>(mut env: JNIEnv<'l>, _: JClass<'l>, handle: jlong, public_key: JString<'l>, stream_id: jint) {
    guarded(&mut env, (), |env| {
        let key = string(env, &public_key)?;
        bridge(handle).sending.remove(&(key, stream_id as u16));
        Ok(())
    })
}

#[unsafe(no_mangle)]
pub extern "system" fn Java_dev_mkzk_manifold_hub_network_core_Core_watch<'l>(
    mut env: JNIEnv<'l>,
    _: JClass<'l>,
    handle: jlong,
    public_key: JString<'l>,
    stream_id: jint,
    decoding: jboolean,
) {
    guarded(&mut env, (), |env| {
        let key = string(env, &public_key)?;
        bridge(handle).receiving.insert((key, stream_id as u16), Receiving::new(decoding != 0));
        Ok(())
    })
}

#[unsafe(no_mangle)]
pub extern "system" fn Java_dev_mkzk_manifold_hub_network_core_Core_unwatch<'l>(mut env: JNIEnv<'l>, _: JClass<'l>, handle: jlong, public_key: JString<'l>, stream_id: jint) {
    guarded(&mut env, (), |env| {
        let key = string(env, &public_key)?;
        let bridge = bridge(handle);
        bridge.receiving.remove(&(key.clone(), stream_id as u16));
        bridge.copies.remove(&(key, stream_id as u16));
        Ok(())
    })
}

#[unsafe(no_mangle)]
pub extern "system" fn Java_dev_mkzk_manifold_hub_network_core_Core_needKeyframe<'l>(mut env: JNIEnv<'l>, _: JClass<'l>, handle: jlong, public_key: JString<'l>, stream_id: jint) {
    guarded(&mut env, (), |env| {
        let key = string(env, &public_key)?;
        if let Some(stream) = bridge(handle).receiving.get_mut(&(key, stream_id as u16)) {
            stream.buffer.needs_keyframe = true;
        }
        Ok(())
    })
}

#[unsafe(no_mangle)]
pub extern "system" fn Java_dev_mkzk_manifold_hub_network_core_Core_tune<'l>(
    mut env: JNIEnv<'l>,
    _: JClass<'l>,
    handle: jlong,
    public_key: JString<'l>,
    stream_id: jint,
    nack_interval_ns: jlong,
    max_wait_ns: jlong,
    keyframe_max_wait_ns: jlong,
) {
    guarded(&mut env, (), |env| {
        let key = string(env, &public_key)?;
        if let Some(stream) = bridge(handle).receiving.get_mut(&(key, stream_id as u16)) {
            stream.buffer.nack_interval = nack_interval_ns;
            stream.buffer.max_wait = max_wait_ns;
            stream.buffer.keyframe_max_wait = keyframe_max_wait_ns;
        }
        Ok(())
    })
}

#[unsafe(no_mangle)]
pub extern "system" fn Java_dev_mkzk_manifold_hub_network_core_Core_poll<'l>(mut env: JNIEnv<'l>, _: JClass<'l>, handle: jlong, now: jlong, now_ns: jlong) -> jbyteArray {
    guarded(&mut env, std::ptr::null_mut(), |env| {
        let bridge = bridge(handle);
        bridge.now.store(now, Ordering::Relaxed);
        bridge.now_ns = now_ns;
        bridge.poll();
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

#[unsafe(no_mangle)]
pub extern "system" fn Java_dev_mkzk_manifold_hub_network_core_Core_newPrivateKey<'l>(mut env: JNIEnv<'l>, _: JClass<'l>) -> jbyteArray {
    guarded(&mut env, std::ptr::null_mut(), |env| Ok(env.byte_array_from_slice(&KeyPair::generate().private).map_err(|error| error.to_string())?.into_raw()))
}

#[unsafe(no_mangle)]
pub extern "system" fn Java_dev_mkzk_manifold_hub_network_core_Core_publicKeyOf<'l>(mut env: JNIEnv<'l>, _: JClass<'l>, private_key: JByteArray<'l>) -> jbyteArray {
    guarded(&mut env, std::ptr::null_mut(), |env| {
        let private: [u8; 32] = bytes(env, &private_key)?.try_into().map_err(|_| "the private key is not 32 bytes".to_string())?;
        Ok(env.byte_array_from_slice(&KeyPair::from_private(private).public).map_err(|error| error.to_string())?.into_raw())
    })
}

#[unsafe(no_mangle)]
pub extern "system" fn Java_dev_mkzk_manifold_hub_network_core_Core_encodeBeacon<'l>(mut env: JNIEnv<'l>, _: JClass<'l>, id: JString<'l>, port: jint, name: JString<'l>) -> jbyteArray {
    guarded(&mut env, std::ptr::null_mut(), |env| {
        let found = Beacon { id: string(env, &id)?, port: u16::try_from(port).map_err(|_| format!("port {port}"))?, name: string(env, &name)? };
        Ok(env.byte_array_from_slice(&beacon::encode(&found)).map_err(|error| error.to_string())?.into_raw())
    })
}

#[unsafe(no_mangle)]
pub extern "system" fn Java_dev_mkzk_manifold_hub_network_core_Core_decodeBeacon<'l>(mut env: JNIEnv<'l>, _: JClass<'l>, datagram: JByteArray<'l>) -> jstring {
    guarded(&mut env, std::ptr::null_mut(), |env| {
        let Some(found) = beacon::decode(&bytes(env, &datagram)?) else { return Ok(std::ptr::null_mut()) };
        let text = json!({ "id": found.id, "port": found.port, "name": found.name }).to_string();
        Ok(env.new_string(text).map_err(|error| error.to_string())?.into_raw())
    })
}
