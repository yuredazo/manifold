use manifold_protocol::audio::CHUNK_TICKS;
use std::collections::VecDeque;
use std::mem::ManuallyDrop;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex, mpsc};
use std::thread::JoinHandle;
use windows::Win32::Foundation::{CloseHandle, WAIT_OBJECT_0};
use windows::Win32::Media::Audio::*;
use windows::Win32::Media::MediaFoundation::*;
use windows::Win32::System::Com::{CLSCTX_INPROC_SERVER, COINIT_MULTITHREADED, CoCreateInstance, CoInitializeEx, CoTaskMemFree, StringFromIID};
use windows::Win32::System::Threading::{CreateEventW, WaitForSingleObject};
use windows::core::{HRESULT, IUnknown, Interface, Ref, Result, implement};

const RATE: u32 = 48_000;
const CHANNELS: u16 = 2;
// Past this much on top of the target the sound is cut back, so a stall never leaves it late for good.
const OVERFLOW_MS: usize = 150;
const MAX_HOLE_TICKS: i32 = 22_500;
const FADE_FRAMES: usize = 3_840;
const BLEND_FRAMES: usize = 240;

pub struct AacDecoder {
    transform: IMFTransform,
    output_size: u32,
}

impl AacDecoder {
    pub fn new() -> Result<Self> {
        unsafe { MFStartup(MF_VERSION, MFSTARTUP_LITE)? };
        let transform: IMFTransform = unsafe { CoCreateInstance(&CLSID_MSAACDecMFT, None, CLSCTX_INPROC_SERVER)? };
        unsafe {
            let input = MFCreateMediaType()?;
            input.SetGUID(&MF_MT_MAJOR_TYPE, &MFMediaType_Audio)?;
            input.SetGUID(&MF_MT_SUBTYPE, &MFAudioFormat_AAC)?;
            input.SetUINT32(&MF_MT_AUDIO_SAMPLES_PER_SECOND, RATE)?;
            input.SetUINT32(&MF_MT_AUDIO_NUM_CHANNELS, CHANNELS as u32)?;
            input.SetUINT32(&MF_MT_AAC_PAYLOAD_TYPE, 0)?;
            input.SetUINT32(&MF_MT_AAC_AUDIO_PROFILE_LEVEL_INDICATION, 0x29)?;
            // The part of HEAACWAVEINFO after WAVEFORMATEX, then the AudioSpecificConfig: AAC-LC, 48 kHz, two channels.
            input.SetBlob(&MF_MT_USER_DATA, &[0, 0, 0xFE, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0x11, 0x90])?;
            transform.SetInputType(0, &input, 0)?;
            let mut index = 0;
            loop {
                let media = transform.GetOutputAvailableType(0, index)?;
                if media.GetGUID(&MF_MT_SUBTYPE)? == MFAudioFormat_PCM && media.GetUINT32(&MF_MT_AUDIO_BITS_PER_SAMPLE)? == 16 {
                    transform.SetOutputType(0, &media, 0)?;
                    break;
                }
                index += 1;
            }
            let info = transform.GetOutputStreamInfo(0)?;
            transform.ProcessMessage(MFT_MESSAGE_NOTIFY_BEGIN_STREAMING, 0)?;
            Ok(Self { transform, output_size: info.cbSize.max(8192) })
        }
    }

    // The decoder runs a chunk behind, so what comes out has an older timestamp than what went in.
    pub fn decode(&mut self, timestamp: i32, frame: &[u8], out: &mut Vec<i16>) -> Result<Option<i32>> {
        let mut decoded = None;
        unsafe {
            let buffer = MFCreateMemoryBuffer(frame.len() as u32)?;
            let mut target = std::ptr::null_mut();
            buffer.Lock(&mut target, None, None)?;
            std::ptr::copy_nonoverlapping(frame.as_ptr(), target, frame.len());
            buffer.Unlock()?;
            buffer.SetCurrentLength(frame.len() as u32)?;
            let sample = MFCreateSample()?;
            sample.AddBuffer(&buffer)?;
            sample.SetSampleTime(timestamp as i64)?;
            if let Err(error) = self.transform.ProcessInput(0, &sample, 0)
                && error.code() != MF_E_NOTACCEPTING
            {
                return Err(error);
            }
            loop {
                let output = MFCreateSample()?;
                output.AddBuffer(&MFCreateMemoryBuffer(self.output_size)?)?;
                let mut buffers = [MFT_OUTPUT_DATA_BUFFER { dwStreamID: 0, pSample: ManuallyDrop::new(Some(output)), dwStatus: 0, pEvents: ManuallyDrop::new(None) }];
                let mut status = 0u32;
                let result = self.transform.ProcessOutput(0, &mut buffers, &mut status);
                let sample = ManuallyDrop::take(&mut buffers[0].pSample);
                ManuallyDrop::drop(&mut buffers[0].pEvents);
                match result {
                    Ok(()) => {
                        let Some(sample) = sample else { continue };
                        decoded = decoded.or(Some(sample.GetSampleTime()? as i32));
                        let pcm = sample.ConvertToContiguousBuffer()?;
                        let mut start = std::ptr::null_mut();
                        let mut length = 0u32;
                        pcm.Lock(&mut start, None, Some(&mut length))?;
                        out.extend_from_slice(std::slice::from_raw_parts(start as *const i16, length as usize / 2));
                        pcm.Unlock()?;
                    }
                    Err(error) if error.code() == MF_E_TRANSFORM_NEED_MORE_INPUT => return Ok(decoded),
                    Err(error) => return Err(error),
                }
            }
        }
    }
}

#[derive(Default)]
pub struct HoleFiller {
    last: Vec<i16>,
    ends_at: Option<i32>,
}

impl HoleFiller {
    pub fn fill(&mut self, timestamp: i32, pcm: &mut Vec<i16>) {
        let hole = self.ends_at.map_or(0, |ends_at| timestamp.wrapping_sub(ends_at));
        self.ends_at = Some(timestamp.wrapping_add(CHUNK_TICKS));
        if !self.last.is_empty() && (CHUNK_TICKS / 2..=MAX_HOLE_TICKS).contains(&hole) {
            let frames = hole as usize * 8 / 15;
            for (index, sample) in pcm.iter_mut().enumerate().take(BLEND_FRAMES * CHANNELS as usize) {
                let share = (index / CHANNELS as usize) as f32 / BLEND_FRAMES as f32;
                let echo = self.echo(frames * CHANNELS as usize + index) as f32;
                *sample = (*sample as f32 * share + echo * (1.0 - share)) as i16;
            }
            let filled: Vec<i16> = (0..frames * CHANNELS as usize).map(|index| self.echo(index)).collect();
            self.last = pcm.clone();
            pcm.splice(0..0, filled);
        } else {
            self.last = pcm.clone();
        }
    }

    // Runs backwards from where the sound stopped, then forwards again, because starting it over would jump and be heard as a click.
    fn echo(&self, index: usize) -> i16 {
        let channels = CHANNELS as usize;
        let (frame, frames) = (index / channels, self.last.len() / channels);
        let turn = frame % (2 * frames);
        let source = if turn < frames { frames - 1 - turn } else { turn - frames };
        let gain = 1.0 - frame.min(FADE_FRAMES) as f32 / FADE_FRAMES as f32;
        (self.last[source * channels + index % channels] as f32 * gain) as i16
    }
}

struct Queue {
    samples: VecDeque<i16>,
    // Silent until the target is buffered again, so an empty queue refills instead of crackling sample by sample.
    primed: bool,
    target: usize,
}

pub struct Speaker {
    queue: Arc<Mutex<Queue>>,
    stop: Arc<AtomicBool>,
    thread: Option<JoinHandle<()>>,
}

impl Speaker {
    pub fn new(target_ms: usize) -> Self {
        let target = target_ms * RATE as usize / 1000 * CHANNELS as usize;
        let queue = Arc::new(Mutex::new(Queue { samples: VecDeque::new(), primed: false, target }));
        let stop = Arc::new(AtomicBool::new(false));
        let (shared, stopping) = (queue.clone(), stop.clone());
        let thread = std::thread::Builder::new().name("speaker".into()).spawn(move || {
            if let Err(error) = render(&shared, &stopping) {
                eprintln!("speaker: {error}");
            }
        });
        Self { queue, stop, thread: thread.ok() }
    }

    pub fn push(&self, pcm: &[i16]) {
        let mut queue = self.queue.lock().unwrap();
        queue.samples.extend(pcm);
        let limit = queue.target + OVERFLOW_MS * RATE as usize / 1000 * CHANNELS as usize;
        if queue.samples.len() > limit {
            let excess = queue.samples.len() - queue.target;
            queue.samples.drain(..excess - excess % CHANNELS as usize);
        }
    }

    pub fn clear(&self) {
        let mut queue = self.queue.lock().unwrap();
        queue.samples.clear();
        queue.primed = false;
    }
}

impl Drop for Speaker {
    fn drop(&mut self) {
        self.stop.store(true, Ordering::Relaxed);
        if let Some(thread) = self.thread.take() {
            let _ = thread.join();
        }
    }
}

#[implement(IActivateAudioInterfaceCompletionHandler)]
struct Activated(mpsc::Sender<()>);

impl IActivateAudioInterfaceCompletionHandler_Impl for Activated_Impl {
    fn ActivateCompleted(&self, _: Ref<'_, IActivateAudioInterfaceAsyncOperation>) -> Result<()> {
        let _ = self.0.send(());
        Ok(())
    }
}

// Windows moves a stream opened this way when the default device or this app's own one changes. One opened on the
// device from GetDefaultAudioEndpoint stays where it started.
fn open_default_output() -> Result<IAudioClient> {
    unsafe {
        let (done, activated) = mpsc::channel();
        let handler: IActivateAudioInterfaceCompletionHandler = Activated(done).into();
        let path = StringFromIID(&DEVINTERFACE_AUDIO_RENDER)?;
        let operation = ActivateAudioInterfaceAsync(path, &IAudioClient::IID, None, &handler);
        CoTaskMemFree(Some(path.0 as *const _));
        let operation = operation?;
        let _ = activated.recv();
        let mut result = HRESULT::default();
        let mut client: Option<IUnknown> = None;
        operation.GetActivateResult(&mut result, &mut client)?;
        result.ok()?;
        client.ok_or(windows::core::Error::empty())?.cast()
    }
}

fn render(queue: &Mutex<Queue>, stop: &AtomicBool) -> Result<()> {
    unsafe {
        let _ = CoInitializeEx(None, COINIT_MULTITHREADED);
        let client = open_default_output()?;
        let format = WAVEFORMATEX {
            wFormatTag: 1,
            nChannels: CHANNELS,
            nSamplesPerSec: RATE,
            nAvgBytesPerSec: RATE * CHANNELS as u32 * 2,
            nBlockAlign: CHANNELS * 2,
            wBitsPerSample: 16,
            cbSize: 0,
        };
        let flags = AUDCLNT_STREAMFLAGS_EVENTCALLBACK | AUDCLNT_STREAMFLAGS_AUTOCONVERTPCM | AUDCLNT_STREAMFLAGS_SRC_DEFAULT_QUALITY;
        client.Initialize(AUDCLNT_SHAREMODE_SHARED, flags, 300_000, 0, &format, None)?;
        let event = CreateEventW(None, false, false, None)?;
        client.SetEventHandle(event)?;
        let output: IAudioRenderClient = client.GetService()?;
        let frames = client.GetBufferSize()?;
        client.Start()?;
        while !stop.load(Ordering::Relaxed) {
            if WaitForSingleObject(event, 200) != WAIT_OBJECT_0 {
                continue;
            }
            let free = frames - client.GetCurrentPadding()?;
            if free == 0 {
                continue;
            }
            let target = output.GetBuffer(free)? as *mut i16;
            let wanted = free as usize * CHANNELS as usize;
            let slots = std::slice::from_raw_parts_mut(target, wanted);
            let mut queue = queue.lock().unwrap();
            if !queue.primed && queue.samples.len() >= queue.target.max(wanted) {
                queue.primed = true;
            }
            let filled = if queue.primed { queue.samples.len().min(wanted) } else { 0 };
            for (slot, sample) in slots.iter_mut().zip(queue.samples.drain(..filled)) {
                *slot = sample;
            }
            slots[filled..].fill(0);
            if queue.primed && filled < wanted {
                queue.primed = false;
            }
            drop(queue);
            output.ReleaseBuffer(free, 0)?;
        }
        let _ = client.Stop();
        let _ = CloseHandle(event);
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn tone(first: usize) -> Vec<i16> {
        (first..first + 1024).flat_map(|frame| [(8_000.0 * (frame as f32 * 440.0 * std::f32::consts::TAU / RATE as f32).sin()) as i16, 0]).collect()
    }

    #[test]
    fn a_hole_is_filled_to_its_length_without_a_jump() {
        let mut holes = HoleFiller::default();
        let mut played = tone(0);
        holes.fill(0, &mut played);
        let mut next = tone(3 * 1024);
        holes.fill(3 * CHUNK_TICKS, &mut next);
        played.extend(next);

        assert_eq!(played.len(), 4 * 1024 * 2);
        let left: Vec<i32> = played.iter().step_by(2).map(|sample| *sample as i32).collect();
        assert!(left.windows(2).all(|pair| (pair[0] - pair[1]).abs() < 700), "a jump is heard as a click");
        assert!(left[1024..2048].iter().any(|sample| sample.abs() > 5_000), "the hole is not silent");
        assert!(played.iter().skip(1).step_by(2).all(|sample| *sample == 0), "the channels stay apart");
    }

    #[test]
    fn rounding_and_a_silent_sender_leave_the_sound_as_it_is() {
        let mut holes = HoleFiller::default();
        for timestamp in [0, 1_919, 3_840, 3_840 + CHUNK_TICKS + 90_000] {
            let mut pcm = tone(0);
            holes.fill(timestamp, &mut pcm);
            assert_eq!(pcm, tone(0));
        }
    }

    #[test]
    fn decoded_sound_keeps_the_timestamp_it_went_in_with() {
        unsafe { CoInitializeEx(None, COINIT_MULTITHREADED) }.ok().unwrap();
        let silence = [0x21, 0x10, 0x04, 0x60, 0x8c, 0x1c];
        let mut decoder = AacDecoder::new().unwrap();
        let decoded = [-1_920, 0, 7_680, 9_600].map(|timestamp| {
            let mut pcm = Vec::new();
            (decoder.decode(timestamp, &silence, &mut pcm).unwrap(), pcm.len())
        });
        assert_eq!(decoded, [(None, 0), (Some(-1_920), 2_048), (Some(0), 2_048), (Some(7_680), 2_048)]);
    }
}
