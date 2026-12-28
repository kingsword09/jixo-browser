use super::ring::{BYTES as RING_BYTES, CAPACITY, Kind, Overflow, Ring, RingError};
use std::{
    process::Command,
    time::{Duration, Instant},
};

#[test]
fn mapped_reader() {
    let Ok(name) = std::env::var("JIXO_RING_TEST_MAPPING") else {
        return;
    };
    let (_mapping, ptr, size) = PlatformMapping::open(&name).unwrap();
    assert_eq!(size, RING_BYTES);
    let ring = unsafe { &*ptr.cast::<Ring>() };
    assert_eq!(ring.validate(81), Err(RingError::StaleGeneration));
    let started = Instant::now();
    for i in 0..256u64 {
        loop {
            match ring.read(77) {
                Ok((sequence, kind, data)) => {
                    assert_eq!((sequence, kind, data.len()), (i, Kind::Video, CAPACITY));
                    assert_eq!(data[0], i as u8);
                    assert_eq!(data[CAPACITY - 1], i as u8);
                    break;
                }
                Err(RingError::Empty) if started.elapsed() < Duration::from_secs(30) => {
                    std::thread::yield_now()
                }
                other => panic!("bad read {other:?}"),
            }
        }
    }
    std::process::exit(23)
}
#[test]
fn cross_process_media_and_consumer_loss() {
    let (name, owner, ptr, size) = PlatformMapping::create(&crate::ipc::token().unwrap()).unwrap();
    unsafe { Ring::initialize_region(ptr, size, 77).unwrap() };
    let ring = unsafe { &*ptr.cast::<Ring>() };
    let mut child = Command::new(std::env::current_exe().unwrap())
        .args(["--exact", "ipc::mapping::mapped_reader"])
        .env("JIXO_RING_TEST_MAPPING", &name)
        .spawn()
        .unwrap();
    let started = Instant::now();
    let mut frame = vec![0; CAPACITY];
    for i in 0..256u64 {
        frame.fill(i as u8);
        assert_eq!(
            ring.write(
                77,
                &frame,
                Kind::Video,
                Overflow::Wait(Duration::from_secs(10))
            ),
            Ok(i)
        );
    }
    assert_eq!(child.wait().unwrap().code(), Some(23));
    assert_eq!(ring.consumed(), 256);
    eprintln!(
        "64 MiB native ring including process startup {:.2} MiB/s",
        64.0 / started.elapsed().as_secs_f64()
    );
    ring.close();
    drop(owner);
    assert!(PlatformMapping::open(&name).is_err());
}

#[cfg(target_os = "macos")]
struct PlatformMapping {
    pointer: *mut libc::c_void,
    length: usize,
    name: std::ffi::CString,
    owner: bool,
}

#[cfg(target_os = "macos")]
impl PlatformMapping {
    fn create(seed: &str) -> Result<(String, Self, *mut u8, usize), RingError> {
        use std::ffi::CString;
        let name =
            CString::new(format!("/jx-{}", &seed[..24])).map_err(|_| RingError::InvalidLayout)?;
        let file = unsafe {
            libc::shm_open(
                name.as_ptr(),
                libc::O_RDWR | libc::O_CREAT | libc::O_EXCL,
                0o600,
            )
        };
        if file < 0 {
            return Err(RingError::InvalidLayout);
        }
        if unsafe { libc::ftruncate(file, RING_BYTES as libc::off_t) } != 0 {
            unsafe {
                libc::close(file);
                libc::shm_unlink(name.as_ptr());
            }
            return Err(RingError::InvalidLayout);
        }
        let pointer = unsafe {
            libc::mmap(
                std::ptr::null_mut(),
                RING_BYTES,
                libc::PROT_READ | libc::PROT_WRITE,
                libc::MAP_SHARED,
                file,
                0,
            )
        };
        unsafe {
            libc::close(file);
        }
        if pointer == libc::MAP_FAILED {
            unsafe {
                libc::shm_unlink(name.as_ptr());
            }
            return Err(RingError::InvalidLayout);
        }
        let text = name
            .to_str()
            .map_err(|_| RingError::InvalidLayout)?
            .to_owned();
        Ok((
            text,
            Self {
                pointer,
                length: RING_BYTES,
                name,
                owner: true,
            },
            pointer.cast(),
            RING_BYTES,
        ))
    }

    fn open(text: &str) -> Result<(Self, *mut u8, usize), RingError> {
        use std::ffi::CString;
        let name = CString::new(text).map_err(|_| RingError::InvalidLayout)?;
        let file = unsafe { libc::shm_open(name.as_ptr(), libc::O_RDWR, 0) };
        if file < 0 {
            return Err(RingError::InvalidLayout);
        }
        let pointer = unsafe {
            libc::mmap(
                std::ptr::null_mut(),
                RING_BYTES,
                libc::PROT_READ | libc::PROT_WRITE,
                libc::MAP_SHARED,
                file,
                0,
            )
        };
        unsafe {
            libc::close(file);
        }
        if pointer == libc::MAP_FAILED {
            return Err(RingError::InvalidLayout);
        }
        Ok((
            Self {
                pointer,
                length: RING_BYTES,
                name,
                owner: false,
            },
            pointer.cast(),
            RING_BYTES,
        ))
    }
}

#[cfg(target_os = "macos")]
impl Drop for PlatformMapping {
    fn drop(&mut self) {
        unsafe {
            libc::munmap(self.pointer, self.length);
        }
        if self.owner {
            unsafe {
                libc::shm_unlink(self.name.as_ptr());
            }
        }
    }
}

#[cfg(target_os = "windows")]
struct PlatformMapping {
    handle: windows_sys::Win32::Foundation::HANDLE,
    pointer: windows_sys::Win32::System::Memory::MEMORY_MAPPED_VIEW_ADDRESS,
}

#[cfg(target_os = "windows")]
impl PlatformMapping {
    fn create(seed: &str) -> Result<(String, Self, *mut u8, usize), RingError> {
        use windows_sys::Win32::{
            Foundation::{CloseHandle, INVALID_HANDLE_VALUE},
            System::Memory::{CreateFileMappingW, FILE_MAP_WRITE, MapViewOfFile, PAGE_READWRITE},
        };
        let name = format!("Local\\jx-{}", &seed[..24]);
        let wide = name.encode_utf16().chain(Some(0)).collect::<Vec<_>>();
        let handle = unsafe {
            CreateFileMappingW(
                INVALID_HANDLE_VALUE,
                std::ptr::null(),
                PAGE_READWRITE,
                (RING_BYTES >> 32) as u32,
                RING_BYTES as u32,
                wide.as_ptr(),
            )
        };
        if handle.is_null() {
            return Err(RingError::InvalidLayout);
        }
        let pointer = unsafe { MapViewOfFile(handle, FILE_MAP_WRITE, 0, 0, RING_BYTES) };
        if pointer.Value.is_null() {
            unsafe {
                CloseHandle(handle);
            }
            return Err(RingError::InvalidLayout);
        }
        Ok((
            name,
            Self { handle, pointer },
            pointer.Value.cast(),
            RING_BYTES,
        ))
    }

    fn open(name: &str) -> Result<(Self, *mut u8, usize), RingError> {
        use windows_sys::Win32::{
            Foundation::CloseHandle,
            System::Memory::{FILE_MAP_WRITE, MapViewOfFile, OpenFileMappingW},
        };
        let wide = name.encode_utf16().chain(Some(0)).collect::<Vec<_>>();
        let handle = unsafe { OpenFileMappingW(FILE_MAP_WRITE, 0, wide.as_ptr()) };
        if handle.is_null() {
            return Err(RingError::InvalidLayout);
        }
        let pointer = unsafe { MapViewOfFile(handle, FILE_MAP_WRITE, 0, 0, RING_BYTES) };
        if pointer.Value.is_null() {
            unsafe {
                CloseHandle(handle);
            }
            return Err(RingError::InvalidLayout);
        }
        Ok((Self { handle, pointer }, pointer.Value.cast(), RING_BYTES))
    }
}

#[cfg(target_os = "windows")]
impl Drop for PlatformMapping {
    fn drop(&mut self) {
        use windows_sys::Win32::{Foundation::CloseHandle, System::Memory::UnmapViewOfFile};
        unsafe {
            UnmapViewOfFile(self.pointer);
            CloseHandle(self.handle);
        }
    }
}
