//! The way between the two: a line of JSON for each thing said. Neither waits for the other, since each has keys
//! to look at meanwhile.
use serde::{Serialize, de::DeserializeOwned};
use std::fs::File;
use std::io::{Error, ErrorKind, Read, Result, Write};
use std::os::windows::fs::OpenOptionsExt as _;
use std::os::windows::io::{AsRawHandle as _, FromRawHandle as _};
use std::path::Path;
use std::time::{Duration, Instant};
use windows::Win32::Foundation::{ERROR_PIPE_CONNECTED, HANDLE, HLOCAL, LocalFree};
use windows::Win32::Security::Authorization::{ConvertStringSecurityDescriptorToSecurityDescriptorW, SDDL_REVISION_1};
use windows::Win32::Security::{PSECURITY_DESCRIPTOR, SECURITY_ATTRIBUTES};
use windows::Win32::Storage::FileSystem::{FILE_FLAG_FIRST_PIPE_INSTANCE, PIPE_ACCESS_DUPLEX, SECURITY_IDENTIFICATION};
use windows::Win32::System::Pipes::{ConnectNamedPipe, CreateNamedPipeW, GetNamedPipeServerProcessId, PIPE_NOWAIT, PIPE_READMODE_BYTE, PIPE_REJECT_REMOTE_CLIENTS, PIPE_TYPE_BYTE, PIPE_WAIT, PeekNamedPipe, SetNamedPipeHandleState};
use windows::Win32::System::RemoteDesktop::ProcessIdToSessionId;
use windows::Win32::System::Threading::GetCurrentProcessId;
use windows::core::HSTRING;

/// Nothing that is said comes near it.
const LONGEST: usize = 4096;

/// One for each person who is signed in to this PC.
pub fn name() -> String {
    let mut session = 0;
    let _ = unsafe { ProcessIdToSessionId(GetCurrentProcessId(), &mut session) };
    format!(r"\\.\pipe\hearth-keys-{session}")
}

pub struct Lines {
    pipe: File,
    buffer: Vec<u8>,
}

/// The helper's end, open to programs of this person alone. An error when nobody came in that time.
pub fn listen(name: &str, sid: &str, until: Duration) -> Result<Lines> {
    // Without the label, only programs that run as administrator could write to it.
    let rules = HSTRING::from(format!("D:P(A;;GRGW;;;{sid})(A;;GA;;;SY)S:(ML;;NW;;;ME)"));
    let pipe = unsafe {
        let mut rights = PSECURITY_DESCRIPTOR::default();
        ConvertStringSecurityDescriptorToSecurityDescriptorW(&rules, SDDL_REVISION_1, &mut rights, None)?;
        let about = SECURITY_ATTRIBUTES { nLength: size_of::<SECURITY_ATTRIBUTES>() as u32, lpSecurityDescriptor: rights.0, bInheritHandle: false.into() };
        // The first of that name or none, so nothing else can be in between.
        let pipe = CreateNamedPipeW(&HSTRING::from(name), PIPE_ACCESS_DUPLEX | FILE_FLAG_FIRST_PIPE_INSTANCE, PIPE_TYPE_BYTE | PIPE_READMODE_BYTE | PIPE_NOWAIT | PIPE_REJECT_REMOTE_CLIENTS, 1, 4096, 4096, 0, Some(&about));
        let wrong = Error::last_os_error();
        LocalFree(Some(HLOCAL(rights.0)));
        if pipe.is_invalid() {
            return Err(wrong);
        }
        File::from_raw_handle(pipe.0)
    };
    let (handle, begun) = (HANDLE(pipe.as_raw_handle()), Instant::now());
    while unsafe { ConnectNamedPipe(handle, None) }.err().is_none_or(|e| e.code() != ERROR_PIPE_CONNECTED.to_hresult()) {
        if begun.elapsed() > until {
            return Err(ErrorKind::TimedOut.into());
        }
        std::thread::sleep(Duration::from_millis(20));
    }
    unsafe { SetNamedPipeHandleState(handle, Some(&(PIPE_READMODE_BYTE | PIPE_WAIT)), None, None) }?;
    Ok(Lines { pipe, buffer: vec![] })
}

/// The app's end. `program` is the only one it talks to.
pub fn open(name: &str, program: Option<&Path>) -> Result<Lines> {
    // It can't act in this person's name.
    let pipe = File::options().read(true).write(true).security_qos_flags(SECURITY_IDENTIFICATION.0).open(name)?;
    if let Some(program) = program {
        let mut pid = 0;
        unsafe { GetNamedPipeServerProcessId(HANDLE(pipe.as_raw_handle()), &mut pid) }?;
        if !super::place::program_of(pid).is_some_and(|p| p.as_os_str().eq_ignore_ascii_case(program)) {
            return Err(ErrorKind::PermissionDenied.into());
        }
    }
    Ok(Lines { pipe, buffer: vec![] })
}

impl Lines {
    pub fn say(&mut self, what: &impl Serialize) -> Result<()> {
        let mut line = serde_json::to_vec(what)?;
        line.push(b'\n');
        self.pipe.write_all(&line)
    }

    /// What has come since. An error once the other is gone, or says what it shouldn't.
    pub fn heard<T: DeserializeOwned>(&mut self) -> Result<Vec<T>> {
        let mut there = 0;
        unsafe { PeekNamedPipe(HANDLE(self.pipe.as_raw_handle()), None, 0, None, Some(&mut there), None) }?;
        if there > 0 {
            let mut new = vec![0; (there as usize).min(LONGEST)];
            let n = self.pipe.read(&mut new)?;
            self.buffer.extend_from_slice(&new[..n]);
        }
        let mut all = vec![];
        while let Some(end) = self.buffer.iter().position(|b| *b == b'\n') {
            let line: Vec<u8> = self.buffer.drain(..=end).collect();
            all.push(serde_json::from_slice(&line)?);
        }
        if self.buffer.len() > LONGEST { Err(ErrorKind::InvalidData.into()) } else { Ok(all) }
    }
}
