//! The microphone through WASAPI: 16 kHz mono float, as tinyasr needs it (Windows does the conversion).
//!
//! `windows-sys` has no COM interfaces, so the four that are needed are declared here: each is a
//! pointer to a table of function pointers, in the order of the C header (mmdeviceapi.h, audioclient.h).

use windows_sys::core::GUID;
use windows_sys::Win32::Media::Audio::{
    AUDCLNT_BUFFERFLAGS_SILENT, AUDCLNT_E_BUFFER_ERROR, AUDCLNT_SHAREMODE_SHARED,
    AUDCLNT_STREAMFLAGS_AUTOCONVERTPCM, AUDCLNT_STREAMFLAGS_SRC_DEFAULT_QUALITY, WAVEFORMATEX,
};
use windows_sys::Win32::System::Com::{CoCreateInstance, CoInitializeEx, CLSCTX_ALL};

type Hr = i32;
type Ptr = *mut core::ffi::c_void;

/// Why the microphone could not be used: what was being done, and the code Windows answered with.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct MicError {
    hr: u32,
    what: &'static str,
}

impl MicError {
    /// The same failure for the person at the computer, with what usually causes it and what to do.
    pub fn report(&self) -> String {
        if !crate::settings::EN.load(std::sync::atomic::Ordering::Relaxed) {
            return format!("میکروفون در دسترس نیست. اتصال میکروفون و دسترسی برنامه‌های دسکتاپ به آن را در تنظیمات ویندوز بررسی کنید. (0x{:08X})",self.hr);
        }
        let advice = match self.hr {
            0x8007_0005 => {
                "Windows keeps desktop programs from the microphone: Settings > Privacy & security > Microphone, \
                 turn on \"Microphone access\" and \"Let desktop apps access your microphone\"."
            }
            0x8007_0490 => {
                "Windows has no default microphone: connect one, or choose the input device in Settings > System > Sound > Input."
            }
            0x8889_0010 => "The Windows Audio service is not running: start it in services.msc.",
            0x8889_0004 => "The microphone was unplugged, switched off or disabled since this program started.",
            0x8889_000B => "Another program is using the microphone by itself (exclusive mode): close that program.",
            _ => "",
        };
        let advice = if advice.is_empty() {
            String::new()
        } else {
            format!("\n\n{advice}")
        };
        format!(
            "The microphone cannot be used: {} (0x{:08X}).{advice}",
            self.what, self.hr
        )
    }
}

impl std::fmt::Display for MicError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "{} (0x{:08X})", self.what, self.hr)
    }
}

#[repr(C)]
struct Unknown {
    _query_interface: unsafe extern "system" fn(Ptr, *const GUID, *mut Ptr) -> Hr,
    _add_ref: unsafe extern "system" fn(Ptr) -> u32,
    release: unsafe extern "system" fn(Ptr) -> u32,
}

#[repr(C)]
struct EnumeratorTable {
    unknown: Unknown,
    _enum_audio_endpoints: usize,
    get_default: unsafe extern "system" fn(*mut Enumerator, i32, i32, *mut *mut Device) -> Hr,
    _rest: [usize; 3],
}

#[repr(C)]
struct Enumerator {
    table: *const EnumeratorTable,
}

#[repr(C)]
struct DeviceTable {
    unknown: Unknown,
    activate: unsafe extern "system" fn(*mut Device, *const GUID, u32, Ptr, *mut Ptr) -> Hr,
    _rest: [usize; 3],
}

#[repr(C)]
struct Device {
    table: *const DeviceTable,
}

#[repr(C)]
struct ClientTable {
    unknown: Unknown,
    initialize: unsafe extern "system" fn(
        *mut Client,
        i32,
        u32,
        u64,
        u64,
        *const WAVEFORMATEX,
        *const GUID,
    ) -> Hr,
    _before_start: [usize; 6],
    start: unsafe extern "system" fn(*mut Client) -> Hr,
    stop: unsafe extern "system" fn(*mut Client) -> Hr,
    _before_service: [usize; 2], // Reset, SetEventHandle
    get_service: unsafe extern "system" fn(*mut Client, *const GUID, *mut Ptr) -> Hr,
}

#[repr(C)]
struct Client {
    table: *const ClientTable,
}

#[repr(C)]
struct CaptureTable {
    unknown: Unknown,
    get_buffer: unsafe extern "system" fn(
        *mut Capture,
        *mut *mut u8,
        *mut u32,
        *mut u32,
        *mut u64,
        *mut u64,
    ) -> Hr,
    release_buffer: unsafe extern "system" fn(*mut Capture, u32) -> Hr,
    _rest: usize,
}

#[repr(C)]
struct Capture {
    table: *const CaptureTable,
}

const CLSID_ENUMERATOR: GUID = GUID::from_u128(0xBCDE_0395_E52F_467C_8E3D_C457_9291_692E);
const IID_ENUMERATOR: GUID = GUID::from_u128(0xA956_64D2_9614_4F35_A746_DE8D_B636_17E6);
const IID_CLIENT: GUID = GUID::from_u128(0x1CB9_AD4C_DBFA_4C32_B178_C2F5_68A7_03B2);
const IID_CAPTURE: GUID = GUID::from_u128(0xC8AD_BD64_E71E_48A0_A4DE_185C_395C_D317);

/// Once, on the thread that uses the microphone.
pub fn init_com() {
    // SAFETY: plain Win32 call (COINIT_MULTITHREADED is 0); the result needs no handling here.
    unsafe { CoInitializeEx(std::ptr::null(), 0) };
}

pub struct Microphone {
    enumerator: *mut Enumerator,
    device: *mut Device,
    client: *mut Client,
    capture: *mut Capture,
}

impl Microphone {
    /// The default microphone, recording in shared mode; the stream runs until the value is dropped.
    pub fn open() -> Result<Microphone, MicError> {
        // SAFETY: every pointer is checked before it is used; the interface layouts are those of the C headers.
        unsafe {
            let mut enumerator: *mut Enumerator = std::ptr::null_mut();
            Self::check(
                CoCreateInstance(
                    &CLSID_ENUMERATOR,
                    std::ptr::null_mut(),
                    CLSCTX_ALL,
                    &IID_ENUMERATOR,
                    &mut enumerator as *mut _ as *mut Ptr,
                ),
                "no audio device enumerator",
            )?;
            let mut device: *mut Device = std::ptr::null_mut();
            Self::check(
                ((*(*enumerator).table).get_default)(
                    enumerator,
                    1, /* eCapture */
                    0, /* eConsole */
                    &mut device,
                ),
                "no default microphone",
            )?;
            let mut client: *mut Client = std::ptr::null_mut();
            Self::check(
                ((*(*device).table).activate)(
                    device,
                    &IID_CLIENT,
                    CLSCTX_ALL,
                    std::ptr::null_mut(),
                    &mut client as *mut _ as *mut Ptr,
                ),
                "the microphone cannot be opened",
            )?;
            let format = WAVEFORMATEX {
                wFormatTag: 3, // IEEE float
                nChannels: 1,
                nSamplesPerSec: 16_000,
                nAvgBytesPerSec: 64_000,
                nBlockAlign: 4,
                wBitsPerSample: 32,
                cbSize: 0,
            };
            // 200 ms of buffer; Windows converts whatever the device gives to this format
            let flags =
                AUDCLNT_STREAMFLAGS_AUTOCONVERTPCM | AUDCLNT_STREAMFLAGS_SRC_DEFAULT_QUALITY;
            Self::check(
                ((*(*client).table).initialize)(
                    client,
                    AUDCLNT_SHAREMODE_SHARED,
                    flags,
                    2_000_000,
                    0,
                    &format,
                    std::ptr::null(),
                ),
                "the microphone does not take this format",
            )?;
            let mut capture: *mut Capture = std::ptr::null_mut();
            Self::check(
                ((*(*client).table).get_service)(
                    client,
                    &IID_CAPTURE,
                    &mut capture as *mut _ as *mut Ptr,
                ),
                "the microphone capture service is missing",
            )?;
            Self::check(
                ((*(*client).table).start)(client),
                "the microphone did not start",
            )?;
            Ok(Microphone {
                enumerator,
                device,
                client,
                capture,
            })
        }
    }

    fn check(hr: Hr, what: &'static str) -> Result<(), MicError> {
        if hr < 0 {
            Err(MicError {
                hr: hr as u32,
                what,
            })
        } else {
            Ok(())
        }
    }

    /// Appends the audio that arrived since the last call.
    pub fn read(&mut self, out: &mut Vec<f32>) -> Result<(), MicError> {
        // SAFETY: the stream is running; each buffer is released right after it is read.
        unsafe {
            loop {
                let (mut data, mut frames, mut flags) = (std::ptr::null_mut::<u8>(), 0u32, 0u32);
                let hr = ((*(*self.capture).table).get_buffer)(
                    self.capture,
                    &mut data,
                    &mut frames,
                    &mut flags,
                    std::ptr::null_mut(),
                    std::ptr::null_mut(),
                );
                if hr == AUDCLNT_E_BUFFER_ERROR || (hr >= 0 && frames == 0) {
                    return Ok(()); // nothing new yet
                }
                Self::check(hr, "the microphone stopped")?;
                if flags & AUDCLNT_BUFFERFLAGS_SILENT as u32 == 0 {
                    out.extend_from_slice(std::slice::from_raw_parts(
                        data as *const f32,
                        frames as usize,
                    ));
                } else {
                    out.resize(out.len() + frames as usize, 0.0);
                }
                Self::check(
                    ((*(*self.capture).table).release_buffer)(self.capture, frames),
                    "the microphone buffer was not released",
                )?;
            }
        }
    }
}

impl Drop for Microphone {
    fn drop(&mut self) {
        // SAFETY: the interfaces are released in the reverse order of their creation.
        unsafe {
            let _ = ((*(*self.client).table).stop)(self.client);
            ((*(*self.capture).table).unknown.release)(self.capture as Ptr);
            ((*(*self.client).table).unknown.release)(self.client as Ptr);
            ((*(*self.device).table).unknown.release)(self.device as Ptr);
            ((*(*self.enumerator).table).unknown.release)(self.enumerator as Ptr);
        }
    }
}
