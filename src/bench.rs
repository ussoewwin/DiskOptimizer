//! Disk throughput benchmark engine.
//!
//! Single-threaded asynchronous Win32 I/O. Every workload keeps exactly Q
//! requests in flight on one thread (Q8, Q1, Q32, Q1) using `OVERLAPPED`
//! reads and writes with `FILE_FLAG_NO_BUFFERING`; completions are drained from
//! an I/O completion port and each freed slot is immediately re-armed, so the
//! device sees a constant queue depth for the whole measurement. No external
//! benchmark binary is invoked. The temporary file lives on the target drive
//! and is removed when the run ends.

#![allow(non_snake_case)]

use std::alloc::{alloc, dealloc, Layout};
use std::os::windows::ffi::OsStrExt;
use std::path::{Path, PathBuf};
use std::ptr::{null, null_mut};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::{channel, Receiver, Sender};
use std::sync::Arc;
use std::time::{Duration, Instant};

use windows_sys::Win32::Foundation::{
    CloseHandle, GENERIC_READ, GENERIC_WRITE, HANDLE, INVALID_HANDLE_VALUE, ERROR_IO_PENDING,
    ERROR_OPERATION_ABORTED, GetLastError,
};
use windows_sys::Win32::Storage::FileSystem::{
    CreateFileW, FlushFileBuffers, ReadFile, SetEndOfFile, SetFilePointerEx, WriteFile,
    CREATE_ALWAYS, FILE_ATTRIBUTE_NORMAL, FILE_BEGIN, FILE_FLAG_NO_BUFFERING, FILE_FLAG_OVERLAPPED,
    FILE_SHARE_READ, FILE_SHARE_WRITE, OPEN_EXISTING,
};
use windows_sys::Win32::System::IO::{
    CancelIoEx, CreateIoCompletionPort, GetQueuedCompletionStatus, OVERLAPPED,
};

/// The four workloads, in the order they are displayed: (queue depth, block, access pattern).
pub const TEST_COUNT: usize = 4;
pub const TEST_NAMES: [&str; TEST_COUNT] = ["SEQ1M Q8T1", "SEQ1M Q1T1", "RND4K Q32T1", "RND4K Q1T1"];
const TEST_QUEUE: [usize; TEST_COUNT] = [8, 1, 32, 1];
const TEST_BLOCK: [usize; TEST_COUNT] = [BLOCK_1M, BLOCK_1M, BLOCK_4K, BLOCK_4K];
const TEST_SEQUENTIAL: [bool; TEST_COUNT] = [true, true, false, false];

const BENCH_FILE: &str = "DiskOptimizerBench.tmp";
const BLOCK_4K: usize = 4096;
const BLOCK_1M: usize = 1024 * 1024;
const PREP_BLOCK: usize = 4 * 1024 * 1024;
const RESERVE_BYTES: u64 = 256 * 1024 * 1024;
const INFINITE: u32 = u32::MAX;
const WARMUP_DURATION: Duration = Duration::from_millis(500);
const MEASURE_DURATION: Duration = Duration::from_secs(5);
const COOLDOWN_DURATION: Duration = Duration::from_secs(3);
const PASS_INTERVAL: Duration = Duration::from_millis(1000);

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum TestSize {
    MiB256,
    MiB512,
    MiB1024,
    MiB2048,
}

impl TestSize {
    pub const ALL: [TestSize; 4] = [
        TestSize::MiB256,
        TestSize::MiB512,
        TestSize::MiB1024,
        TestSize::MiB2048,
    ];

    pub fn bytes(self) -> u64 {
        match self {
            TestSize::MiB256 => 256 * 1024 * 1024,
            TestSize::MiB512 => 512 * 1024 * 1024,
            TestSize::MiB1024 => 1024 * 1024 * 1024,
            TestSize::MiB2048 => 2048 * 1024 * 1024,
        }
    }

    pub fn label(self) -> &'static str {
        match self {
            TestSize::MiB256 => "256 MiB",
            TestSize::MiB512 => "512 MiB",
            TestSize::MiB1024 => "1 GiB",
            TestSize::MiB2048 => "2 GiB",
        }
    }

    pub fn from_label(value: &str) -> Option<Self> {
        let value = value.trim();
        Self::ALL
            .iter()
            .copied()
            .find(|size| size.label().eq_ignore_ascii_case(value))
    }
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Passes {
    One,
    Three,
    Five,
}

impl Passes {
    pub const ALL: [Passes; 3] = [Passes::One, Passes::Three, Passes::Five];

    pub fn count(self) -> u32 {
        match self {
            Passes::One => 1,
            Passes::Three => 3,
            Passes::Five => 5,
        }
    }

    pub fn label(self) -> &'static str {
        match self {
            Passes::One => "1",
            Passes::Three => "3",
            Passes::Five => "5",
        }
    }

    pub fn from_label(value: &str) -> Option<Self> {
        let value = value.trim();
        Self::ALL
            .iter()
            .copied()
            .find(|passes| passes.label().eq_ignore_ascii_case(value))
    }
}

#[derive(Clone, Copy, Default)]
pub struct BenchResult {
    pub read_mbps: f64,
    pub write_mbps: f64,
}

pub enum BenchEvent {
    Log(String),
    Progress(f32),
    Phase { index: usize, write: bool },
    Result {
        index: usize,
        read_mbps: f64,
        write_mbps: f64,
    },
    Finished {
        cancelled: bool,
        error: Option<String>,
    },
}

/// Extra bytes the caller should keep free for the temporary file.
pub fn reserve_bytes() -> u64 {
    RESERVE_BYTES
}

/// Start one benchmark run on `root` (a drive root such as `C:\`).
///
/// `tests` selects which of the four workloads to run; pass `0..TEST_COUNT`
/// for the All button, or a single index for a row click.
pub fn run(
    root: PathBuf,
    size: TestSize,
    passes: Passes,
    tests: Vec<usize>,
    cancel: Arc<AtomicBool>,
) -> Receiver<BenchEvent> {
    let (tx, rx) = channel();
    std::thread::spawn(move || {
        let path = root.join(BENCH_FILE);
        let _ = tx.send(BenchEvent::Log(format!("file: {}", path.display())));
        let outcome = run_inner(&path, size, passes, &tests, &cancel, &tx);
        let (cancelled, error) = match outcome {
            Ok(cancelled) => (cancelled, None),
            Err(error) => (cancel.load(Ordering::Relaxed), Some(error)),
        };
        let _ = tx.send(BenchEvent::Finished { cancelled, error });
    });
    rx
}

fn run_inner(
    path: &Path,
    size: TestSize,
    passes: Passes,
    tests: &[usize],
    cancel: &Arc<AtomicBool>,
    tx: &Sender<BenchEvent>,
) -> Result<bool, String> {
    if tests.is_empty() {
        return Err("no benchmark test selected".to_string());
    }

    let _ = std::fs::remove_file(path);
    let total_bytes = size.bytes();
    let pass_count = passes.count();
    let total_phases = (tests.len() as u32)
        .saturating_mul(pass_count)
        .saturating_mul(2)
        .max(1);
    let mut phase = 0u32;

    let _ = tx.send(BenchEvent::Log(format!(
        "preparing {} ({} MiB)",
        path.display(),
        total_bytes / (1024 * 1024)
    )));
    prepare_file(path, total_bytes, cancel, tx)?;
    if sleep_cancellable(COOLDOWN_DURATION, cancel) {
        let _ = std::fs::remove_file(path);
        return Ok(true);
    }

    let mut read_best = [0.0f64; TEST_COUNT];
    let mut write_best = [0.0f64; TEST_COUNT];
    let mut cancelled = false;

    // 1. Run all Read workloads first so Write SLC cache / GC pressure never degrades Read throughput.
    'reads: for &index in tests {
        if index >= TEST_COUNT {
            continue;
        }
        let queue = TEST_QUEUE[index];
        let block = TEST_BLOCK[index];
        let sequential = TEST_SEQUENTIAL[index];

        for pass in 0..pass_count {
            if cancel.load(Ordering::Relaxed) {
                cancelled = true;
                break 'reads;
            }

            phase = phase.saturating_add(1);
            let read_base = (phase.saturating_sub(1)) as f32 / total_phases as f32;
            let read_span = 1.0 / total_phases as f32;
            let _ = tx.send(BenchEvent::Phase { index, write: false });
            let _ = tx.send(BenchEvent::Log(format!(
                "{} read (pass {}/{})",
                TEST_NAMES[index],
                pass + 1,
                pass_count
            )));
            let (bytes, seconds, was_cancelled) = run_io(
                path,
                false,
                sequential,
                total_bytes,
                queue,
                block,
                cancel,
                &mut |fraction| {
                    let value =
                        (read_base + fraction.clamp(0.0, 1.0) * read_span).clamp(0.0, 1.0);
                    let _ = tx.send(BenchEvent::Progress(value));
                },
            )?;
            if was_cancelled {
                cancelled = true;
                break 'reads;
            }
            let read_mbps = throughput(bytes, seconds);
            if read_mbps > read_best[index] {
                read_best[index] = read_mbps;
            }
            push_result(tx, index, read_best[index], write_best[index]);
            let _ = tx.send(BenchEvent::Log(format!(
                "{} read {:.2} MB/s (Q{}, peak {:.2})",
                TEST_NAMES[index], read_mbps, queue, read_best[index]
            )));
        }
    }

    // Brief cooldown before Write workloads
    if !cancelled && sleep_cancellable(COOLDOWN_DURATION, cancel) {
        cancelled = true;
    }

    // 2. Run all Write workloads with short recovery intervals between passes.
    if !cancelled {
        'writes: for &index in tests {
            if index >= TEST_COUNT {
                continue;
            }
            let queue = TEST_QUEUE[index];
            let block = TEST_BLOCK[index];
            let sequential = TEST_SEQUENTIAL[index];

            for pass in 0..pass_count {
                if cancel.load(Ordering::Relaxed) {
                    cancelled = true;
                    break 'writes;
                }

                phase = phase.saturating_add(1);
                let write_base = (phase.saturating_sub(1)) as f32 / total_phases as f32;
                let write_span = 1.0 / total_phases as f32;
                let _ = tx.send(BenchEvent::Phase { index, write: true });
                let _ = tx.send(BenchEvent::Log(format!(
                    "{} write (pass {}/{})",
                    TEST_NAMES[index],
                    pass + 1,
                    pass_count
                )));
                let (bytes, seconds, was_cancelled) = run_io(
                    path,
                    true,
                    sequential,
                    total_bytes,
                    queue,
                    block,
                    cancel,
                    &mut |fraction| {
                        let value = (write_base + fraction.clamp(0.0, 1.0) * write_span)
                            .clamp(0.0, 1.0);
                        let _ = tx.send(BenchEvent::Progress(value));
                    },
                )?;
                if was_cancelled {
                    cancelled = true;
                    break 'writes;
                }
                let write_mbps = throughput(bytes, seconds);
                if write_mbps > write_best[index] {
                    write_best[index] = write_mbps;
                }
                push_result(tx, index, read_best[index], write_best[index]);
                let _ = tx.send(BenchEvent::Log(format!(
                    "{} write {:.2} MB/s (Q{}, peak {:.2})",
                    TEST_NAMES[index], write_mbps, queue, write_best[index]
                )));

                if sleep_cancellable(PASS_INTERVAL, cancel) {
                    cancelled = true;
                    break 'writes;
                }
            }
        }
    }

    let _ = std::fs::remove_file(path);
    if !cancelled {
        let _ = tx.send(BenchEvent::Progress(1.0));
    }
    Ok(cancelled)
}

fn sleep_cancellable(dur: Duration, cancel: &Arc<AtomicBool>) -> bool {
    let start = Instant::now();
    while start.elapsed() < dur {
        if cancel.load(Ordering::Relaxed) {
            return true;
        }
        std::thread::sleep(Duration::from_millis(100));
    }
    cancel.load(Ordering::Relaxed)
}

fn push_result(tx: &Sender<BenchEvent>, index: usize, read_mbps: f64, write_mbps: f64) {
    let _ = tx.send(BenchEvent::Result {
        index,
        read_mbps,
        write_mbps,
    });
}

fn throughput(bytes: u64, seconds: f64) -> f64 {
    if seconds <= 0.0 {
        0.0
    } else {
        bytes as f64 / 1_000_000.0 / seconds
    }
}

fn prepare_file(
    path: &Path,
    size: u64,
    cancel: &Arc<AtomicBool>,
    tx: &Sender<BenchEvent>,
) -> Result<(), String> {
    let handle = open(path, true, true, false)?;
    unsafe {
        if SetFilePointerEx(handle.0, size as i64, null_mut(), FILE_BEGIN) == 0 {
            return Err(last_error("SetFilePointerEx"));
        }
        if SetEndOfFile(handle.0) == 0 {
            return Err(last_error("SetEndOfFile"));
        }
    }

    let mut buffer = AlignedBuf::new(PREP_BLOCK);
    fill_pattern(buffer.as_mut_slice(), 0x21);
    let mut offset = 0u64;
    while offset < size {
        if cancel.load(Ordering::Relaxed) {
            return Ok(());
        }
        let length = (size - offset).min(PREP_BLOCK as u64) as usize;
        write_at(handle.0, offset, &buffer.as_slice()[..length])?;
        offset += length as u64;
        if offset.is_multiple_of(256 * 1024 * 1024) {
            let _ = tx.send(BenchEvent::Log(format!(
                "prepared {} MiB",
                offset / (1024 * 1024)
            )));
        }
    }
    flush(handle.0)?;
    Ok(())
}

/// One measurement phase: warms up for `WARMUP_DURATION`, then keeps `queue`
/// overlapped requests continuously in flight for `MEASURE_DURATION` (looping
/// cleanly across `total_bytes`), measuring steady-state throughput without
/// startup or ramp-down tail distortion.
#[allow(clippy::too_many_arguments)]
fn run_io(
    path: &Path,
    write: bool,
    sequential: bool,
    total_bytes: u64,
    queue: usize,
    block: usize,
    cancel: &Arc<AtomicBool>,
    on_progress: &mut dyn FnMut(f32),
) -> Result<(u64, f64, bool), String> {
    let block_u64 = block.max(BLOCK_4K) as u64;
    let total_blocks = (total_bytes / block_u64).max(1);
    let queue = queue.max(1).min(total_blocks as usize);
    let handle = open(path, write, false, true)?;
    let port = unsafe { CreateIoCompletionPort(handle.0, null_mut(), 0, 1) };
    if port.is_null() {
        return Err(last_error("CreateIoCompletionPort"));
    }
    let _port = HandleGuard(port);

    let mut slots: Box<[Slot]> = (0..queue)
        .map(|i| Slot::new(block, write, i as u8))
        .collect();
    let base = slots.as_ptr() as usize;
    let stride = std::mem::size_of::<Slot>();
    let mut seq_cursor = 0u64;
    let mut rng = XorShift::new(0x9E37_79B9_7F4A_7C15 ^ total_blocks ^ queue as u64);
    let mut cancel_sent = false;

    let next_offset = |seq_cursor: &mut u64, rng: &mut XorShift| -> u64 {
        if sequential {
            let offset = (*seq_cursor % total_blocks) * block_u64;
            *seq_cursor = seq_cursor.wrapping_add(1);
            offset
        } else {
            (rng.next() % total_blocks) * block_u64
        }
    };

    let warmup_start = Instant::now();
    let mut measuring = false;
    let mut measure_start = warmup_start;
    let mut stop_issuing = false;
    let mut done_bytes = 0u64;
    let mut measured_bytes = 0u64;
    let mut measured_secs = 0.0f64;
    let mut last_report = Instant::now();

    let mut outstanding = 0u64;
    for slot in slots.iter_mut() {
        let offset = next_offset(&mut seq_cursor, &mut rng);
        issue(&handle, slot, offset, write, block)?;
        outstanding += 1;
    }

    while outstanding > 0 {
        if !cancel_sent && cancel.load(Ordering::Relaxed) {
            unsafe {
                CancelIoEx(handle.0, null());
            }
            cancel_sent = true;
            stop_issuing = true;
        }
        let mut bytes = 0u32;
        let mut key = 0usize;
        let mut overlapped: *mut OVERLAPPED = null_mut();
        let ok = unsafe {
            GetQueuedCompletionStatus(port, &mut bytes, &mut key, &mut overlapped, INFINITE)
        };
        if overlapped.is_null() {
            return Err("GetQueuedCompletionStatus returned no overlapped".to_string());
        }
        outstanding -= 1;
        if ok == 0 {
            let err = unsafe { GetLastError() };
            if cancel_sent || err == ERROR_OPERATION_ABORTED {
                continue;
            }
            return Err(format!(
                "I/O completion failed: {}",
                std::io::Error::from_raw_os_error(err as i32)
            ));
        }
        if cancel_sent {
            continue;
        }

        let now = Instant::now();
        if !measuring {
            if now.duration_since(warmup_start) >= WARMUP_DURATION {
                measuring = true;
                measure_start = now;
                done_bytes = 0;
            }
        } else if !stop_issuing {
            done_bytes += bytes as u64;
            let elapsed = now.duration_since(measure_start);
            if elapsed >= MEASURE_DURATION {
                measured_bytes = done_bytes;
                measured_secs = elapsed.as_secs_f64();
                stop_issuing = true;
            } else if now.duration_since(last_report) >= Duration::from_millis(100) {
                last_report = now;
                on_progress((elapsed.as_secs_f32() / MEASURE_DURATION.as_secs_f32()).clamp(0.0, 1.0));
            }
        }

        if !stop_issuing {
            let index = (overlapped as usize).checked_sub(base).map(|d| d / stride);
            let slot = match index.and_then(|i| slots.get_mut(i)) {
                Some(slot) => slot,
                None => return Err("completion slot out of range".to_string()),
            };
            let offset = next_offset(&mut seq_cursor, &mut rng);
            issue(&handle, slot, offset, write, block)?;
            outstanding += 1;
        }
    }

    if !cancel_sent && measured_secs <= 0.0 {
        measured_bytes = done_bytes;
        measured_secs = measure_start.elapsed().as_secs_f64();
    }
    on_progress(1.0);

    if write && !cancel_sent {
        flush(handle.0)?;
    }
    Ok((measured_bytes, measured_secs, cancel_sent))
}

fn issue(handle: &FileHandle, slot: &mut Slot, offset: u64, write: bool, len: usize) -> Result<(), String> {
    slot.overlapped = OVERLAPPED::default();
    slot.overlapped.Anonymous.Anonymous.Offset = offset as u32;
    slot.overlapped.Anonymous.Anonymous.OffsetHigh = (offset >> 32) as u32;
    let ok = unsafe {
        if write {
            WriteFile(
                handle.0,
                slot.buffer.as_ptr(),
                len as u32,
                null_mut(),
                &mut slot.overlapped,
            )
        } else {
            ReadFile(
                handle.0,
                slot.buffer.as_mut_ptr(),
                len as u32,
                null_mut(),
                &mut slot.overlapped,
            )
        }
    };
    if ok == 0 {
        let err = unsafe { GetLastError() };
        if err != ERROR_IO_PENDING {
            return Err(format!(
                "{}: {}",
                if write { "WriteFile" } else { "ReadFile" },
                std::io::Error::from_raw_os_error(err as i32)
            ));
        }
    }
    Ok(())
}

fn open(path: &Path, write: bool, create: bool, overlapped: bool) -> Result<FileHandle, String> {
    let wide: Vec<u16> = path
        .as_os_str()
        .encode_wide()
        .chain(std::iter::once(0))
        .collect();
    let access = GENERIC_READ | if write { GENERIC_WRITE } else { 0 };
    // Unbuffered only. Write-through would force every request to media before
    // completion and collapse the queue-depth effect on writes.
    let mut flags = FILE_ATTRIBUTE_NORMAL | FILE_FLAG_NO_BUFFERING;
    if overlapped {
        flags |= FILE_FLAG_OVERLAPPED;
    }
    let disposition = if create { CREATE_ALWAYS } else { OPEN_EXISTING };
    let handle = unsafe {
        CreateFileW(
            wide.as_ptr(),
            access,
            FILE_SHARE_READ | FILE_SHARE_WRITE,
            null(),
            disposition,
            flags,
            null_mut(),
        )
    };
    if handle == INVALID_HANDLE_VALUE {
        Err(last_error("CreateFileW"))
    } else {
        Ok(FileHandle(handle))
    }
}

fn write_at(handle: HANDLE, offset: u64, buffer: &[u8]) -> Result<(), String> {
    set_pointer(handle, offset)?;
    let mut written = 0u32;
    let ok = unsafe {
        WriteFile(
            handle,
            buffer.as_ptr(),
            buffer.len() as u32,
            &mut written,
            null_mut(),
        )
    };
    if ok == 0 || written as usize != buffer.len() {
        Err(last_error("WriteFile"))
    } else {
        Ok(())
    }
}

fn set_pointer(handle: HANDLE, offset: u64) -> Result<(), String> {
    let ok = unsafe { SetFilePointerEx(handle, offset as i64, null_mut(), FILE_BEGIN) };
    if ok == 0 {
        Err(last_error("SetFilePointerEx"))
    } else {
        Ok(())
    }
}

fn flush(handle: HANDLE) -> Result<(), String> {
    let ok = unsafe { FlushFileBuffers(handle) };
    if ok == 0 {
        Err(last_error("FlushFileBuffers"))
    } else {
        Ok(())
    }
}

fn last_error(what: &str) -> String {
    format!("{}: {}", what, std::io::Error::last_os_error())
}

fn fill_pattern(buffer: &mut [u8], seed: u8) {
    for (index, byte) in buffer.iter_mut().enumerate() {
        *byte = (index as u8).wrapping_mul(31).wrapping_add(seed) ^ 0x5A;
    }
}

struct XorShift(u64);

impl XorShift {
    fn new(seed: u64) -> Self {
        XorShift(seed | 1)
    }

    fn next(&mut self) -> u64 {
        let mut x = self.0;
        x ^= x << 13;
        x ^= x >> 7;
        x ^= x << 17;
        self.0 = x;
        x
    }
}

struct FileHandle(HANDLE);

impl Drop for FileHandle {
    fn drop(&mut self) {
        unsafe {
            let _ = CloseHandle(self.0);
        }
    }
}

struct HandleGuard(HANDLE);

impl Drop for HandleGuard {
    fn drop(&mut self) {
        unsafe {
            let _ = CloseHandle(self.0);
        }
    }
}

/// One in-flight request: its own sector-aligned buffer and OVERLAPPED record.
struct Slot {
    overlapped: OVERLAPPED,
    buffer: AlignedBuf,
}

impl Slot {
    fn new(block: usize, write: bool, seed: u8) -> Self {
        let mut buffer = AlignedBuf::new(block);
        if write {
            fill_pattern(buffer.as_mut_slice(), seed);
        }
        Self {
            overlapped: OVERLAPPED::default(),
            buffer,
        }
    }
}

struct AlignedBuf {
    ptr: *mut u8,
    layout: Layout,
}

impl AlignedBuf {
    fn new(size: usize) -> Self {
        let layout = Layout::from_size_align(size, 4096).expect("valid benchmark buffer layout");
        let ptr = unsafe { alloc(layout) };
        if ptr.is_null() {
            std::alloc::handle_alloc_error(layout);
        }
        Self { ptr, layout }
    }

    fn as_ptr(&self) -> *const u8 {
        self.ptr
    }

    fn as_mut_ptr(&mut self) -> *mut u8 {
        self.ptr
    }

    fn as_slice(&self) -> &[u8] {
        unsafe { std::slice::from_raw_parts(self.ptr, self.layout.size()) }
    }

    fn as_mut_slice(&mut self) -> &mut [u8] {
        unsafe { std::slice::from_raw_parts_mut(self.ptr, self.layout.size()) }
    }
}

impl Drop for AlignedBuf {
    fn drop(&mut self) {
        unsafe {
            dealloc(self.ptr, self.layout);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn sizes_and_labels_round_trip() {
        for size in TestSize::ALL {
            assert_eq!(TestSize::from_label(size.label()), Some(size));
            assert!(size.bytes() >= 256 * 1024 * 1024);
        }
        for passes in Passes::ALL {
            assert_eq!(Passes::from_label(passes.label()), Some(passes));
            assert!(passes.count() >= 1);
        }
    }

    #[test]
    fn throughput_uses_decimal_megabytes() {
        assert!((throughput(1_000_000, 1.0) - 1.0).abs() < 1e-9);
        assert!((throughput(2_000_000, 2.0) - 1.0).abs() < 1e-9);
        assert_eq!(throughput(1_000_000, 0.0), 0.0);
    }

    #[test]
    fn workloads_match_their_queue_depth() {
        assert_eq!(TEST_QUEUE, [8, 1, 32, 1]);
        assert_eq!(TEST_BLOCK, [BLOCK_1M, BLOCK_1M, BLOCK_4K, BLOCK_4K]);
        assert_eq!(TEST_SEQUENTIAL, [true, true, false, false]);
    }

    #[test]
    fn xorshift_is_deterministic_and_nonzero() {
        let mut a = XorShift::new(42);
        let mut b = XorShift::new(42);
        for _ in 0..64 {
            let x = a.next();
            assert_eq!(x, b.next());
            assert_ne!(x, 0);
        }
    }
}
