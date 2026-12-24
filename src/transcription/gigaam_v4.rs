//! GigaAM v4 using audio.cpp's C ABI. Audio capture and stream scheduling
//! stay in the transcription engine. The DLL is an optional application asset.

use std::ffi::{CStr, CString, c_char, c_int, c_void};
use std::path::{Path, PathBuf};
use std::ptr::{NonNull, null, null_mut};
use std::sync::OnceLock;

use color_eyre::eyre::{Result, WrapErr, bail, ensure, eyre};
use libloading::os::windows::{
    LOAD_LIBRARY_SEARCH_DLL_LOAD_DIR, LOAD_LIBRARY_SEARCH_SYSTEM32, Library,
};
use transcribe_cpp::CancelToken;

use super::engine::{Partial, StreamFeed};
use super::transcript::{Transcript, TranscriptSegment};

type Handle = *mut c_void;
type Status = c_int;
type Free = unsafe extern "C" fn(Handle);

const SAMPLE_RATE: c_int = 16_000;
const CHUNK_SAMPLES: usize = 5_120;
const NO_TEXT: Status = 7; // AUDIOCPP_ERR_NOT_AVAILABLE
const MAX_TRANSCRIPT_WORDS: usize = 100_000;

#[repr(C)]
struct BackendConfig {
    backend: *const c_char,
    device: c_int,
    threads: c_int,
}

macro_rules! api {
    ($($name:ident: $signature:ty),+ $(,)?) => {
        struct Api {
            _library: Library,
            $($name: $signature),+
        }

        impl Api {
            fn open(path: &Path) -> Result<Self> {
                // Only load the optional DLL bundled beside the executable and
                // resolve its dependencies in that directory or System32.
                let library = unsafe {
                    Library::load_with_flags(
                        path,
                        LOAD_LIBRARY_SEARCH_DLL_LOAD_DIR | LOAD_LIBRARY_SEARCH_SYSTEM32,
                    )
                }.wrap_err("could not load the GigaAM v4 audio.cpp runtime")?;
                $(let $name = unsafe {
                    *library.get::<$signature>(concat!("audiocpp_", stringify!($name), "\0").as_bytes())?
                };)+
                Ok(Self { _library: library, $($name),+ })
            }
        }
    }
}

api! {
    abi_version: unsafe extern "C" fn() -> u32,
    last_error: unsafe extern "C" fn() -> *const c_char,
    registry_create: unsafe extern "C" fn(*const c_char, *mut Handle) -> Status,
    registry_free: Free,
    model_load: unsafe extern "C" fn(Handle, *const c_char, Handle, Handle, *mut Handle) -> Status,
    model_supports: unsafe extern "C" fn(Handle, *const c_char, *const c_char) -> c_int,
    model_free: Free,
    options_create: unsafe extern "C" fn() -> Handle,
    options_set: unsafe extern "C" fn(Handle, *const c_char, *const c_char) -> Status,
    options_free: Free,
    session_create: unsafe extern "C" fn(Handle, *const c_char, *const c_char, *const BackendConfig, Handle, *mut Handle) -> Status,
    session_free: Free,
    request_create: unsafe extern "C" fn() -> Handle,
    request_set_option: unsafe extern "C" fn(Handle, *const c_char, *const c_char) -> Status,
    request_free: Free,
    stream_start: unsafe extern "C" fn(Handle, Handle) -> Status,
    stream_push: unsafe extern "C" fn(Handle, *const f32, usize, c_int, c_int, i64, *mut Handle) -> Status,
    stream_finish: unsafe extern "C" fn(Handle, *mut Handle) -> Status,
    stream_reset: unsafe extern "C" fn(Handle) -> Status,
    event_as_result: unsafe extern "C" fn(Handle) -> Handle,
    event_free: Free,
    result_text: unsafe extern "C" fn(Handle, *mut *const c_char, *mut *const c_char) -> Status,
    result_word_count: unsafe extern "C" fn(Handle) -> usize,
    result_word: unsafe extern "C" fn(Handle, usize, *mut *const c_char, *mut i64, *mut i64, *mut f32) -> Status,
    result_free: Free,
}

fn runtime_path(vulkan: bool) -> Option<PathBuf> {
    let name = if vulkan {
        "audiocpp-vulkan.dll"
    } else {
        "audiocpp.dll"
    };
    Some(std::env::current_exe().ok()?.parent()?.join(name))
}

pub(super) fn available() -> bool {
    runtime_path(false).is_some_and(|path| path.is_file())
}

pub(super) fn vulkan_available() -> bool {
    runtime_path(true).is_some_and(|path| path.is_file())
}

fn runtime(vulkan: bool) -> Result<&'static Api> {
    // Keep the library loaded across model switches. It owns the backend registry
    // and may otherwise leave process-wide native state pointing into the DLL.
    static CPU: OnceLock<Api> = OnceLock::new();
    static VULKAN: OnceLock<Api> = OnceLock::new();
    let slot = if vulkan { &VULKAN } else { &CPU };
    if let Some(api) = slot.get() {
        return Ok(api);
    }
    let path = runtime_path(vulkan).ok_or_else(|| eyre!("could not locate the Hex executable"))?;
    let api = Api::open(&path)?;
    let abi = unsafe { (api.abi_version)() };
    ensure!(
        (0x000400..0x010000).contains(&abi),
        "unsupported audio.cpp ABI {abi:#x}"
    );
    Ok(slot.get_or_init(|| api))
}

impl Api {
    fn check(&self, status: Status) -> Result<()> {
        if status != 0 {
            let detail = read_string(unsafe { (self.last_error)() });
            match status {
                4 => return Err(transcribe_cpp::Error::Backend(detail).into()),
                5 => return Err(transcribe_cpp::Error::OutOfMemory(detail).into()),
                _ => bail!("audio.cpp ({status}): {detail}"),
            }
        }
        Ok(())
    }

    fn text(&self, result: Handle) -> Result<String> {
        let mut text = null();
        let status = unsafe { (self.result_text)(result, &mut text, null_mut()) };
        if status == NO_TEXT {
            return Ok(String::new());
        }
        self.check(status)?;
        Ok(read_string(text))
    }

    fn transcript(&self, result: Handle) -> Result<Transcript> {
        let text = self.text(result)?;
        let count = unsafe { (self.result_word_count)(result) };
        ensure!(
            count <= MAX_TRANSCRIPT_WORDS,
            "audio.cpp returned an invalid word count ({count})"
        );
        let mut words = Vec::with_capacity(count);
        for index in 0..count {
            let (mut text, mut start, mut end) = (null(), 0, 0);
            self.check(unsafe {
                (self.result_word)(result, index, &mut text, &mut start, &mut end, null_mut())
            })?;
            words.push(TranscriptSegment {
                start_ms: start.max(0) / 16,
                end_ms: end.max(start).max(0) / 16,
                text: read_string(text),
            });
        }
        let segments = words
            .first()
            .zip(words.last())
            .map(|(first, last)| TranscriptSegment {
                start_ms: first.start_ms,
                end_ms: last.end_ms,
                text: text.clone(),
            })
            .into_iter()
            .collect();
        Ok(Transcript {
            text,
            segments,
            words,
        })
    }
}

// Strings returned by the ABI are NUL-terminated and valid while their owning
// result lives, or until the next API call for the last-error detail.
fn read_string(ptr: *const c_char) -> String {
    if ptr.is_null() {
        String::new()
    } else {
        unsafe { CStr::from_ptr(ptr) }
            .to_string_lossy()
            .into_owned()
    }
}

struct OwnedHandle {
    raw: NonNull<c_void>,
    free: Free,
}

impl OwnedHandle {
    fn new(raw: Handle, free: Free) -> Result<Self> {
        let raw = NonNull::new(raw).ok_or_else(|| eyre!("audio.cpp returned an empty handle"))?;
        Ok(Self { raw, free })
    }

    fn raw(&self) -> Handle {
        self.raw.as_ptr()
    }
}

impl Drop for OwnedHandle {
    fn drop(&mut self) {
        unsafe { (self.free)(self.raw()) };
    }
}

pub(super) struct Model {
    api: &'static Api,
    // Dependents are destroyed before their owners.
    session: OwnedHandle,
    _model: OwnedHandle,
    _registry: OwnedHandle,
}

// A model moves from the preparation thread to the transcription engine. Its
// session is exclusively owned, and every operation on it needs &mut self.
unsafe impl Send for Model {}

impl Model {
    pub(super) fn load(path: &Path, vulkan_device: Option<c_int>) -> Result<Self> {
        let api = runtime(vulkan_device.is_some())?;
        let path = path
            .to_str()
            .ok_or_else(|| eyre!("GigaAM v4 requires a UTF-8 model path"))?;
        let path = CString::new(path)?;
        let mut registry = null_mut();
        api.check(unsafe { (api.registry_create)(null(), &mut registry) })?;
        let registry = OwnedHandle::new(registry, api.registry_free)?;
        let mut model = null_mut();
        api.check(unsafe {
            (api.model_load)(
                registry.raw(),
                path.as_ptr(),
                null_mut(),
                null_mut(),
                &mut model,
            )
        })
        .wrap_err("could not open GigaAM v4 weights")?;
        let model = OwnedHandle::new(model, api.model_free)?;
        ensure!(
            unsafe { (api.model_supports)(model.raw(), c"asr".as_ptr(), c"streaming".as_ptr()) }
                != 0,
            "this audio.cpp build cannot stream GigaAM v4"
        );

        let options = OwnedHandle::new(unsafe { (api.options_create)() }, api.options_free)?;
        api.check(unsafe {
            (api.options_set)(
                options.raw(),
                c"gigaam_asr.future_context_ms".as_ptr(),
                c"320".as_ptr(),
            )
        })?;
        let backend = BackendConfig {
            backend: if vulkan_device.is_some() {
                c"vulkan"
            } else {
                c"cpu"
            }
            .as_ptr(),
            device: vulkan_device.unwrap_or(0),
            threads: std::thread::available_parallelism().map_or(1, |n| n.get().min(8) as c_int),
        };
        let mut session = null_mut();
        api.check(unsafe {
            (api.session_create)(
                model.raw(),
                c"asr".as_ptr(),
                c"streaming".as_ptr(),
                &backend,
                options.raw(),
                &mut session,
            )
        })?;
        let session = OwnedHandle::new(session, api.session_free)?;
        Ok(Self {
            api,
            session,
            _model: model,
            _registry: registry,
        })
    }

    pub(super) fn stream<'a>(&'a mut self, cancel: &'a CancelToken) -> Result<Stream<'a>> {
        ensure!(!cancel.is_cancelled(), "transcription was abandoned");
        let request = OwnedHandle::new(
            unsafe { (self.api.request_create)() },
            self.api.request_free,
        )?;
        self.api.check(unsafe {
            (self.api.request_set_option)(
                request.raw(),
                c"return_timestamps".as_ptr(),
                c"true".as_ptr(),
            )
        })?;
        self.api
            .check(unsafe { (self.api.stream_start)(self.session.raw(), request.raw()) })?;
        Ok(Stream {
            model: self,
            cancel,
            received: 0,
            partial: Partial::default(),
        })
    }

    pub(super) fn transcribe(&mut self, pcm: &[f32]) -> Result<Transcript> {
        let cancel = super::gguf_session::job_cancel().unwrap_or_default();
        let mut stream = self.stream(&cancel)?;
        stream.push(pcm)?;
        stream.finish()
    }
}

pub(super) struct Stream<'a> {
    model: &'a mut Model,
    cancel: &'a CancelToken,
    received: i64,
    partial: Partial,
}

impl Stream<'_> {
    fn push(&mut self, pcm: &[f32]) -> Result<()> {
        let api = self.model.api;
        for chunk in pcm.chunks(CHUNK_SAMPLES) {
            ensure!(!self.cancel.is_cancelled(), "transcription was abandoned");
            let mut event = null_mut();
            api.check(unsafe {
                (api.stream_push)(
                    self.model.session.raw(),
                    chunk.as_ptr(),
                    chunk.len(),
                    SAMPLE_RATE,
                    1,
                    self.received,
                    &mut event,
                )
            })?;
            self.received += chunk.len() as i64;
            if !event.is_null() {
                let event = OwnedHandle::new(event, api.event_free)?;
                let result = unsafe { (api.event_as_result)(event.raw()) };
                // The event is a complete hypothesis and may revise its final word.
                if !result.is_null() {
                    self.partial.tentative = api.text(result)?;
                }
            }
        }
        Ok(())
    }

    fn finish(&mut self) -> Result<Transcript> {
        ensure!(!self.cancel.is_cancelled(), "transcription was abandoned");
        let api = self.model.api;
        let mut result = null_mut();
        api.check(unsafe { (api.stream_finish)(self.model.session.raw(), &mut result) })?;
        let result = OwnedHandle::new(result, api.result_free)?;
        api.transcript(result.raw())
    }
}

// PauseCap needs acoustic alignment. audio.cpp reports token emission frames,
// so leave text_start_ms and text_end_ms at None. A whole-clip retry drives
// the same GigaAM v4 stream.
impl StreamFeed for Stream<'_> {
    fn feed(&mut self, pcm: &[f32]) -> Result<(), String> {
        self.push(pcm).map_err(|error| format!("{error:#}"))
    }

    fn finalize(&mut self) -> Result<String, String> {
        self.finish()
            .map(|result| result.text)
            .map_err(|error| format!("{error:#}"))
    }

    fn partial(&self) -> Partial {
        self.partial.clone()
    }
}

impl Drop for Stream<'_> {
    fn drop(&mut self) {
        unsafe { (self.model.api.stream_reset)(self.model.session.raw()) };
    }
}
