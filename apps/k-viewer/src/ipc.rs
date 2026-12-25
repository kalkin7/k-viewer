//! Windows Single Instance IPC via named Mutex + Named Pipe (D11 / T21).

use std::path::PathBuf;
use std::sync::mpsc::{self, Receiver};

pub struct SingleInstanceGuard {
    #[cfg(windows)]
    mutex: windows_sys::Win32::Foundation::HANDLE,
    pub pipe_name: String,
}

#[cfg(windows)]
impl Drop for SingleInstanceGuard {
    fn drop(&mut self) {
        if !self.mutex.is_null() {
            unsafe {
                windows_sys::Win32::Foundation::CloseHandle(self.mutex);
            }
        }
    }
}

#[cfg(windows)]
fn to_wide_null(s: &str) -> Vec<u16> {
    use std::os::windows::ffi::OsStrExt;
    std::ffi::OsStr::new(s)
        .encode_wide()
        .chain(std::iter::once(0))
        .collect()
}

/// Acquire single-instance lock.
/// Returns `Some((guard, receiver))` if this process is the primary instance,
/// or `None` if an existing instance was notified with `forward_path` (if any).
pub fn acquire_or_forward(
    instance_name: &str,
    forward_path: Option<&PathBuf>,
) -> Option<(SingleInstanceGuard, Receiver<PathBuf>)> {
    #[cfg(windows)]
    {
        use windows_sys::Win32::Foundation::{
            CloseHandle, ERROR_ALREADY_EXISTS, ERROR_PIPE_CONNECTED, GetLastError,
            INVALID_HANDLE_VALUE,
        };
        use windows_sys::Win32::Storage::FileSystem::{
            CreateFileW, OPEN_EXISTING, PIPE_ACCESS_INBOUND, ReadFile, WriteFile,
        };
        use windows_sys::Win32::System::Pipes::{
            ConnectNamedPipe, CreateNamedPipeW, DisconnectNamedPipe, PIPE_READMODE_BYTE,
            PIPE_REJECT_REMOTE_CLIENTS, PIPE_TYPE_BYTE, PIPE_WAIT, WaitNamedPipeW,
        };
        use windows_sys::Win32::System::Threading::CreateMutexW;

        let mutex_name = to_wide_null(&format!("Local\\{instance_name}"));
        let pipe_name = format!(r"\\.\pipe\{instance_name}");
        let pipe_wide = to_wide_null(&pipe_name);

        let mutex = unsafe { CreateMutexW(std::ptr::null(), 0, mutex_name.as_ptr()) };
        if mutex.is_null() {
            // Fallback to running without single-instance gating if OS rejects mutex.
            let (_tx, rx) = mpsc::channel();
            return Some((
                SingleInstanceGuard {
                    mutex: std::ptr::null_mut(),
                    pipe_name,
                },
                rx,
            ));
        }

        let already_exists = unsafe { GetLastError() == ERROR_ALREADY_EXISTS };
        if already_exists {
            // Secondary instance: resolve relative path against secondary CWD before sending.
            let payload = match forward_path {
                Some(p) => {
                    let resolved = std::path::absolute(p).unwrap_or_else(|_| p.clone());
                    format!("{}\n", resolved.to_string_lossy())
                }
                None => "__ACTIVATE__\n".to_string(),
            };
            unsafe {
                let _ = WaitNamedPipeW(pipe_wide.as_ptr(), 1500);
                let handle = CreateFileW(
                    pipe_wide.as_ptr(),
                    windows_sys::Win32::Foundation::GENERIC_WRITE,
                    0,
                    std::ptr::null(),
                    OPEN_EXISTING,
                    0,
                    std::ptr::null_mut(),
                );
                if handle != INVALID_HANDLE_VALUE {
                    let bytes = payload.as_bytes();
                    let mut written: u32 = 0;
                    let _ = WriteFile(
                        handle,
                        bytes.as_ptr(),
                        bytes.len() as u32,
                        &mut written,
                        std::ptr::null_mut(),
                    );
                    CloseHandle(handle);
                }
                CloseHandle(mutex);
            }
            return None;
        }

        let (tx, rx) = mpsc::channel::<PathBuf>();
        let server_pipe_name = pipe_name.clone();
        std::thread::Builder::new()
            .name("k-viewer-ipc".into())
            .spawn(move || {
                let pipe_w = to_wide_null(&server_pipe_name);
                loop {
                    let pipe = unsafe {
                        CreateNamedPipeW(
                            pipe_w.as_ptr(),
                            PIPE_ACCESS_INBOUND,
                            PIPE_TYPE_BYTE
                                | PIPE_READMODE_BYTE
                                | PIPE_WAIT
                                | PIPE_REJECT_REMOTE_CLIENTS,
                            1,
                            4096,
                            4096,
                            0,
                            std::ptr::null(),
                        )
                    };
                    if pipe == INVALID_HANDLE_VALUE {
                        break;
                    }
                    let connected = unsafe { ConnectNamedPipe(pipe, std::ptr::null_mut()) };
                    if connected != 0 || unsafe { GetLastError() == ERROR_PIPE_CONNECTED } {
                        let mut buf = [0u8; 4096];
                        let mut read: u32 = 0;
                        let ok = unsafe {
                            ReadFile(
                                pipe,
                                buf.as_mut_ptr(),
                                buf.len() as u32,
                                &mut read,
                                std::ptr::null_mut(),
                            )
                        };
                        if ok != 0 && read > 0 {
                            let text = String::from_utf8_lossy(&buf[..read as usize]);
                            for line in text.lines() {
                                let trimmed = line.trim();
                                if !trimmed.is_empty() && trimmed != "__ACTIVATE__" {
                                    let _ = tx.send(PathBuf::from(trimmed));
                                } else if trimmed == "__ACTIVATE__" {
                                    let _ = tx.send(PathBuf::new());
                                }
                            }
                        }
                    }
                    unsafe {
                        DisconnectNamedPipe(pipe);
                        CloseHandle(pipe);
                    }
                }
            })
            .ok();

        Some((SingleInstanceGuard { mutex, pipe_name }, rx))
    }

    #[cfg(not(windows))]
    {
        let _ = (instance_name, forward_path);
        let (_tx, rx) = mpsc::channel();
        Some((
            SingleInstanceGuard {
                pipe_name: String::new(),
            },
            rx,
        ))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn t21_single_instance_ipc_handoff() {
        let name = format!("k-viewer-ipc-unit-{}", std::process::id());
        let (_guard, rx) = acquire_or_forward(&name, None).expect("primary instance");
        std::thread::sleep(std::time::Duration::from_millis(80));
        let sent_path = PathBuf::from("D:\\소설\\한글 소설.txt");
        let second = acquire_or_forward(&name, Some(&sent_path));
        assert!(
            second.is_none(),
            "secondary instance must hand off and return None"
        );
        let received = rx
            .recv_timeout(std::time::Duration::from_secs(2))
            .expect("primary must receive forwarded path");
        assert_eq!(received, sent_path);

        // Relative path forwarded from secondary is resolved to an absolute path.
        let rel = PathBuf::from("tests/fixtures/한글 소설.txt");
        let expected_abs = std::path::absolute(&rel).expect("abs");
        assert!(acquire_or_forward(&name, Some(&rel)).is_none());
        let received_rel = rx
            .recv_timeout(std::time::Duration::from_secs(2))
            .expect("receive relative path");
        assert_eq!(received_rel, expected_abs);
    }
}
