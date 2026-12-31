//! WASAPI shared-mode input. Keep COM and all borrowed packet buffers on the
//! capture thread. The system audio option uses the default render endpoint.
use host::system::{AudioSource, AudioSourceKind};
use std::{
    ffi::c_void,
    ptr::{null, null_mut},
    sync::atomic::{AtomicBool, Ordering},
    time::Duration,
};
use sys::{
    call,
    windows::{Com, Guid},
};

const DEVICES: Guid = Guid::new(0xbcde0395_e52f_467c_8e3d_c4579291692e);
const ENUMERATOR: Guid = Guid::new(0xa95664d2_9614_4f35_a746_de8db63617e6);
const CLIENT: Guid = Guid::new(0x1cb9ad4c_dbfa_4c32_b178_c2f568a703b2);
const INPUT: Guid = Guid::new(0xc8adbd64_e71e_48a0_a4de_185c395cd317);

#[repr(C)]
struct WaveFormat {
    format: u16,
    channels: u16,
    rate: u32,
    bytes_per_sec: u32,
    align: u16,
    bits: u16,
    extra: u16,
}

#[derive(Default)]
pub struct Capture(AtomicBool);
impl Capture {
    pub fn stop(&self) {
        self.0.store(true, Ordering::Relaxed);
    }
    pub fn run(&self, source: &AudioSource, mut frame: impl FnMut(&[u8]) -> Result<(), String>) -> Result<(), String> {
        let flow = match source.kind {
            AudioSourceKind::Mic => 1,
            AudioSourceKind::System => 0,
            _ => return Err("Unsupported Windows input".into()),
        };
        let devices = Com::create(&DEVICES, &ENUMERATOR).ok_or("Windows audio service unavailable")?;
        let device = Com::out(|p| call!(devices,4,flow=>u32,0=>u32,p=>*mut *mut c_void)).ok_or("No default audio endpoint")?;
        let client = Com::out(|p| call!(device,3,&CLIENT=>*const Guid,0x17=>u32,null()=>*const c_void,p=>*mut *mut c_void))
            .ok_or("Could not open audio device")?;
        // AUTOCONVERTPCM | SRC_DEFAULT_QUALITY, plus LOOPBACK for render devices.
        let flags = 0x88000000u32 | if flow == 0 { 0x20000 } else { 0 };
        let format = WaveFormat { format: 1, channels: 1, rate: 16000, bytes_per_sec: 32000, align: 2, bits: 16, extra: 0 };
        if call!(client,3,0=>u32,flags=>u32,2_000_000=>i64,0=>i64,&format=>*const WaveFormat,null()=>*const Guid) < 0 {
            return Err("Device does not support shared 16 kHz capture".into());
        }
        let input = Com::out(|p| call!(client,14,&INPUT=>*const Guid,p=>*mut *mut c_void)).ok_or("No capture stream")?;
        if call!(client, 10) < 0 {
            return Err("Could not start Windows audio capture".into());
        }
        let mut pending = Vec::new();
        let outcome = (|| {
            while !self.0.load(Ordering::Relaxed) {
                let (mut data, mut count, mut state) = (null_mut::<u8>(), 0u32, 0u32);
                let hr = call!(input,3,&mut data=>*mut *mut u8,&mut count=>*mut u32,&mut state=>*mut u32,null_mut()=>*mut u64,null_mut()=>*mut u64);
                if hr < 0 {
                    return Err("Audio device disconnected".into());
                }
                if count == 0 {
                    std::thread::sleep(Duration::from_millis(8));
                    continue;
                }
                let bytes = count as usize * 2;
                if state & 2 != 0 {
                    pending.resize(pending.len() + bytes, 0);
                } else if !data.is_null() {
                    // SAFETY: GetBuffer returned count mono PCM16 frames. Copy before
                    // ReleaseBuffer; the driver retains ownership of the pointer.
                    pending.extend_from_slice(unsafe { std::slice::from_raw_parts(data, bytes) });
                }
                if call!(input,4,count=>u32) < 0 {
                    return Err("Could not release audio packet".into());
                }
                while pending.len() >= 1280 {
                    frame(&pending[..1280])?;
                    pending.drain(..1280);
                }
            }
            if !pending.is_empty() {
                frame(&pending)?;
            }
            Ok(())
        })();
        call!(client, 11);
        outcome
    }
}
