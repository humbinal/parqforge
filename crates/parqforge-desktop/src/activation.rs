//! A single GUI instance per Windows logon, using a local, logon-scoped pipe.

use std::{
    ffi::{OsString, c_void},
    fs::{File, OpenOptions},
    io::{self, Read, Write},
    mem::{size_of, size_of_val},
    os::windows::{
        ffi::{OsStrExt, OsStringExt},
        fs::OpenOptionsExt,
        io::{AsRawHandle, FromRawHandle, OwnedHandle},
    },
    path::{Path, PathBuf},
    ptr::null_mut,
    sync::mpsc::{SyncSender, sync_channel},
    thread,
    time::{Duration, Instant},
};

use windows_sys::Win32::{
    Foundation::{
        ERROR_ACCESS_DENIED, ERROR_NO_DATA, ERROR_PIPE_BUSY, ERROR_PIPE_CONNECTED,
        INVALID_HANDLE_VALUE, LocalFree,
    },
    Security::{
        Authorization::{
            ConvertSidToStringSidW, ConvertStringSecurityDescriptorToSecurityDescriptorW,
            SDDL_REVISION_1,
        },
        GetTokenInformation, SECURITY_ATTRIBUTES, TOKEN_GROUPS, TOKEN_QUERY, TokenLogonSid,
    },
    Storage::FileSystem::{
        FILE_FLAG_FIRST_PIPE_INSTANCE, PIPE_ACCESS_DUPLEX, SECURITY_IDENTIFICATION,
        SECURITY_SQOS_PRESENT,
    },
    System::{
        Pipes::{
            ConnectNamedPipe, CreateNamedPipeW, DisconnectNamedPipe, GetNamedPipeServerProcessId,
            PIPE_READMODE_MESSAGE, PIPE_REJECT_REMOTE_CLIENTS, PIPE_TYPE_MESSAGE, PeekNamedPipe,
        },
        Threading::{GetCurrentProcess, OpenProcessToken},
    },
    UI::WindowsAndMessaging::{AllowSetForegroundWindow, MB_ICONERROR, MessageBoxW},
};

const MAX_MESSAGE: usize = 1 + 2 * 32_767;
const TIMEOUT: Duration = Duration::from_secs(5);
const RETRY: Duration = Duration::from_millis(20);
const ACK: u8 = 1;

pub(crate) struct Request {
    pub path: Option<PathBuf>,
    pub handled: SyncSender<()>,
}

pub(crate) fn report_error(error: &str) {
    let title: Vec<_> = "ParqForge".encode_utf16().chain([0]).collect();
    let message: Vec<_> =
        format!("ParqForge could not start or reach the running application.\n\n{error}")
            .encode_utf16()
            .chain([0])
            .collect();
    unsafe { MessageBoxW(null_mut(), message.as_ptr(), title.as_ptr(), MB_ICONERROR) };
}

/// The first caller owns the pipe for the lifetime of its process. A later
/// caller waits for the running app to handle the request before exiting.
pub(crate) fn start(path: Option<&Path>) -> io::Result<Option<async_channel::Receiver<Request>>> {
    let sid = logon_sid()?;
    let name = PathBuf::from(format!(r"\\.\pipe\ParqForge.Activation.v1.{sid}"));
    let message = encode(path)?;
    let deadline = Instant::now() + TIMEOUT;
    loop {
        match create(&name, &sid) {
            Ok(pipe) => {
                let (tx, rx) = async_channel::bounded(16);
                thread::Builder::new()
                    .name("parqforge-activation".into())
                    .spawn(move || serve(pipe, tx))?;
                return Ok(Some(rx));
            }
            Err(error)
                if matches!(
                    error.raw_os_error().map(|code| code as u32),
                    Some(ERROR_ACCESS_DENIED | ERROR_PIPE_BUSY)
                ) =>
            {
                match forward(&name, &message) {
                    Ok(()) => return Ok(None),
                    Err(error) if Instant::now() >= deadline => return Err(error),
                    Err(_) => thread::sleep(RETRY),
                }
            }
            Err(error) => return Err(error),
        }
    }
}

struct LocalAllocation(*mut c_void);

impl Drop for LocalAllocation {
    fn drop(&mut self) {
        // The conversion APIs allocate these buffers with LocalAlloc.
        unsafe { LocalFree(self.0) };
    }
}

fn logon_sid() -> io::Result<String> {
    let mut handle = null_mut();
    // The pseudo process handle is borrowed. The returned token is owned.
    if unsafe { OpenProcessToken(GetCurrentProcess(), TOKEN_QUERY, &mut handle) } == 0 {
        return Err(io::Error::last_os_error());
    }
    let token = unsafe { OwnedHandle::from_raw_handle(handle) };
    let mut len = 0;
    unsafe {
        GetTokenInformation(
            token.as_raw_handle(),
            TokenLogonSid,
            null_mut(),
            0,
            &mut len,
        )
    };
    if len == 0 {
        return Err(io::Error::last_os_error());
    }
    let mut storage = vec![0_usize; (len as usize).div_ceil(size_of::<usize>())];
    let groups = storage.as_mut_ptr().cast::<TOKEN_GROUPS>();
    if unsafe {
        GetTokenInformation(
            token.as_raw_handle(),
            TokenLogonSid,
            groups.cast(),
            size_of_val(storage.as_slice()) as u32,
            &mut len,
        )
    } == 0
    {
        return Err(io::Error::last_os_error());
    }
    if unsafe { (*groups).GroupCount } != 1 {
        return Err(io::Error::other("expected one Windows logon SID"));
    }
    let mut wide = null_mut();
    if unsafe { ConvertSidToStringSidW((*groups).Groups[0].Sid, &mut wide) } == 0 {
        return Err(io::Error::last_os_error());
    }
    let _allocation = LocalAllocation(wide.cast());
    // Windows returns a NUL-terminated SID in decimal notation.
    let count = (0..)
        .take_while(|&index| unsafe { *wide.add(index) != 0 })
        .count();
    Ok(String::from_utf16_lossy(unsafe {
        std::slice::from_raw_parts(wide, count)
    }))
}

fn create(name: &Path, sid: &str) -> io::Result<File> {
    let name: Vec<u16> = name.as_os_str().encode_wide().chain([0]).collect();
    let dacl: Vec<u16> = format!("D:P(A;;GA;;;{sid})")
        .encode_utf16()
        .chain([0])
        .collect();
    let mut descriptor = null_mut();
    if unsafe {
        ConvertStringSecurityDescriptorToSecurityDescriptorW(
            dacl.as_ptr(),
            SDDL_REVISION_1,
            &mut descriptor,
            null_mut(),
        )
    } == 0
    {
        return Err(io::Error::last_os_error());
    }
    let descriptor = LocalAllocation(descriptor);
    let security = SECURITY_ATTRIBUTES {
        nLength: size_of::<SECURITY_ATTRIBUTES>() as u32,
        lpSecurityDescriptor: descriptor.0,
        bInheritHandle: 0,
    };
    let handle = unsafe {
        CreateNamedPipeW(
            name.as_ptr(),
            PIPE_ACCESS_DUPLEX | FILE_FLAG_FIRST_PIPE_INSTANCE,
            PIPE_TYPE_MESSAGE | PIPE_READMODE_MESSAGE | PIPE_REJECT_REMOTE_CLIENTS,
            1,
            1,
            MAX_MESSAGE as u32,
            0,
            &security,
        )
    };
    if handle == INVALID_HANDLE_VALUE {
        return Err(io::Error::last_os_error());
    }
    Ok(unsafe { File::from_raw_handle(handle) })
}

fn encode(path: Option<&Path>) -> io::Result<Vec<u8>> {
    let mut bytes = vec![u8::from(path.is_some())];
    if let Some(path) = path {
        for unit in path.as_os_str().encode_wide() {
            bytes.extend(unit.to_le_bytes());
        }
    }
    if bytes.len() > MAX_MESSAGE {
        return Err(io::Error::new(io::ErrorKind::InvalidInput, "path too long"));
    }
    Ok(bytes)
}

fn decode(bytes: &[u8]) -> io::Result<Option<PathBuf>> {
    match bytes {
        [0] => Ok(None),
        [1, data @ ..] if !data.is_empty() && data.len().is_multiple_of(2) => {
            let units: Vec<_> = data
                .as_chunks::<2>()
                .0
                .iter()
                .copied()
                .map(u16::from_le_bytes)
                .collect();
            if units.contains(&0) {
                return Err(io::Error::new(
                    io::ErrorKind::InvalidData,
                    "invalid activation path",
                ));
            }
            Ok(Some(PathBuf::from(OsString::from_wide(&units))))
        }
        _ => Err(io::Error::new(
            io::ErrorKind::InvalidData,
            "invalid activation message",
        )),
    }
}

// Wait for a complete pipe message with a bounded timeout. A client that
// connects and sends nothing must not hold up other launches indefinitely.
fn read(pipe: &mut File, limit: usize) -> io::Result<Vec<u8>> {
    let deadline = Instant::now() + TIMEOUT;
    loop {
        let mut available = 0;
        if unsafe {
            PeekNamedPipe(
                pipe.as_raw_handle(),
                null_mut(),
                0,
                null_mut(),
                &mut available,
                null_mut(),
            )
        } == 0
        {
            return Err(io::Error::last_os_error());
        }
        if available > 0 {
            if available as usize > limit {
                return Err(io::Error::new(
                    io::ErrorKind::InvalidData,
                    "activation message too long",
                ));
            }
            let mut bytes = vec![0; available as usize];
            let len = pipe.read(&mut bytes)?;
            bytes.truncate(len);
            return Ok(bytes);
        }
        if Instant::now() >= deadline {
            return Err(io::Error::new(
                io::ErrorKind::TimedOut,
                "activation timed out",
            ));
        }
        thread::sleep(RETRY);
    }
}

fn forward(name: &Path, message: &[u8]) -> io::Result<()> {
    let mut pipe = OpenOptions::new()
        .read(true)
        .write(true)
        .custom_flags(SECURITY_SQOS_PRESENT | SECURITY_IDENTIFICATION)
        .open(name)?;
    let mut pid = 0;
    // A shell-launched process can pass its right to foreground activation.
    if unsafe { GetNamedPipeServerProcessId(pipe.as_raw_handle(), &mut pid) } != 0 {
        unsafe { AllowSetForegroundWindow(pid) };
    }
    if pipe.write(message)? != message.len() {
        return Err(io::Error::new(
            io::ErrorKind::WriteZero,
            "incomplete activation message",
        ));
    }
    if read(&mut pipe, 1)? != [ACK] {
        return Err(io::Error::other("activation was not acknowledged"));
    }
    Ok(())
}

fn serve(mut pipe: File, tx: async_channel::Sender<Request>) {
    let handle = pipe.as_raw_handle();
    loop {
        // ConnectNamedPipe can report PIPE_CONNECTED if the client won the
        // race between creating the pipe and starting this listener.
        if unsafe { ConnectNamedPipe(handle, null_mut()) } == 0 {
            match io::Error::last_os_error()
                .raw_os_error()
                .map(|code| code as u32)
            {
                Some(ERROR_PIPE_CONNECTED) => {}
                Some(ERROR_NO_DATA) => {
                    unsafe { DisconnectNamedPipe(handle) };
                    continue;
                }
                _ => return,
            }
        }
        if let Ok(path) = read(&mut pipe, MAX_MESSAGE).and_then(|bytes| decode(&bytes)) {
            let (handled, ack) = sync_channel(1);
            if tx.send_blocking(Request { path, handled }).is_err() {
                return;
            }
            if ack.recv_timeout(TIMEOUT).is_ok() && pipe.write_all(&[ACK]).is_ok() {
                // DisconnectNamedPipe discards unread bytes. Leave the ACK
                // available until the client reads it and closes its handle.
                let _ = read(&mut pipe, 1);
            }
        }
        unsafe { DisconnectNamedPipe(handle) };
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn activation_preserves_windows_paths_as_utf16() {
        let path = PathBuf::from(OsString::from_wide(&[67, 58, 92, 0xd800, 0x4e2d]));
        let message = encode(Some(&path)).unwrap();
        assert_eq!(decode(&message).unwrap(), Some(path));
        assert_eq!(decode(&encode(None).unwrap()).unwrap(), None);
        assert!(decode(&[1, 5]).is_err());
        assert!(decode(&[1, 0, 0]).is_err());
    }

    #[test]
    fn pipe_has_one_owner_and_handles_successive_launches() {
        let sid = logon_sid().unwrap();
        let name = PathBuf::from(format!(
            r"\\.\pipe\ParqForge.Activation.Test.{}.{sid}",
            std::process::id(),
        ));
        let pipe = create(&name, &sid).unwrap();
        let duplicate = create(&name, &sid).unwrap_err();
        assert!(matches!(
            duplicate.raw_os_error().map(|code| code as u32),
            Some(ERROR_ACCESS_DENIED | ERROR_PIPE_BUSY)
        ));

        let (tx, rx) = async_channel::bounded(1);
        let (received, results) = std::sync::mpsc::channel();
        let server = thread::spawn(move || serve(pipe, tx));
        let receiver = thread::spawn(move || {
            for _ in 0..2 {
                let request = rx.recv_blocking().unwrap();
                received.send(request.path).unwrap();
                request.handled.send(()).unwrap();
            }
        });
        let source = PathBuf::from(r"D:\分区目录\part-0.parquet");
        forward(&name, &encode(Some(&source)).unwrap()).unwrap();
        assert_eq!(results.recv_timeout(TIMEOUT).unwrap(), Some(source));
        retry_for_test(&name, &[0]).unwrap();
        assert_eq!(results.recv_timeout(TIMEOUT).unwrap(), None);
        receiver.join().unwrap();

        // Closing the app receiver stops the listener on the next request.
        assert!(retry_for_test(&name, &[0]).is_err());
        server.join().unwrap();
    }

    fn retry_for_test(name: &Path, message: &[u8]) -> io::Result<()> {
        let deadline = Instant::now() + TIMEOUT;
        loop {
            match forward(name, message) {
                Err(error)
                    if error.raw_os_error() == Some(ERROR_PIPE_BUSY as i32)
                        && Instant::now() < deadline =>
                {
                    thread::sleep(RETRY);
                }
                result => return result,
            }
        }
    }
}
