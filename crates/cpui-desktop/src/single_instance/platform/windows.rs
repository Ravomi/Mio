//! Windows: a named pipe is both the instance's name and its door. Only its first instance can
//! be made, so the process that makes it is the instance, and the system takes the name back when
//! the process ends, however it ends. Later launches open it and hand over their message.
//!
//! The pipe has the system's default security: the user's processes and administrators can write
//! to it, and others only read it. An elevated instance's pipe is not written to by a process
//! that is not elevated. It refuses clients on other machines.
//!
//! Scope: this module. Every `unsafe` block has a `// SAFETY:` comment.
#![allow(unsafe_code)] // Win32 calls

use std::fs::{File, OpenOptions};
use std::io::{self, Read, Write};
use std::os::windows::io::{AsRawHandle, FromRawHandle};
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc;
use std::thread::{self, JoinHandle};
use std::time::{Duration, Instant};

use windows::Win32::Foundation::{ERROR_PIPE_CONNECTED, HANDLE};
use windows::Win32::Storage::FileSystem::{FILE_FLAG_FIRST_PIPE_INSTANCE, PIPE_ACCESS_DUPLEX};
use windows::Win32::System::Pipes::{
    ConnectNamedPipe, CreateNamedPipeW, DisconnectNamedPipe, GetNamedPipeServerProcessId,
    PIPE_READMODE_BYTE, PIPE_REJECT_REMOTE_CLIENTS, PIPE_TYPE_BYTE, PIPE_WAIT, PeekNamedPipe,
};
use windows::Win32::UI::WindowsAndMessaging::AllowSetForegroundWindow;
use windows::core::PCWSTR;

use super::{Claim, Sent};
use crate::Error;
use crate::single_instance::message::{self, ACK, HEADER};
use crate::single_instance::{Shared, name};

/// How long either side waits on the other.
const WAIT: Duration = Duration::from_secs(2);
/// The pipe's buffers, in bytes: a command line fits.
const BUFFER: u32 = 64 * 1024;
/// `ERROR_ACCESS_DENIED`, which making the first instance of a pipe that exists gives, and
/// opening one this process may not write to, as an elevated instance's from a normal launch.
/// `ERROR_PIPE_BUSY` is what opening one all of whose instances are busy gives.
const DENIED: i32 = 5;
const BUSY: i32 = 231;

/// What this process keeps while it is the instance.
#[derive(Debug)]
pub(crate) struct Endpoint {
    name: String,
    closing: Arc<AtomicBool>,
    thread: Option<JoinHandle<()>>,
}

pub(crate) fn claim(id: &str, shared: &Arc<Shared>) -> Result<Claim, Error> {
    let name = pipe_name(id);
    let wide: Vec<u16> = name.encode_utf16().chain([0]).collect();
    // SAFETY: `wide` is NUL-terminated and outlives the call, and no security attributes are
    // passed, which asks for the default ones.
    let handle = unsafe {
        CreateNamedPipeW(
            PCWSTR(wide.as_ptr()),
            PIPE_ACCESS_DUPLEX | FILE_FLAG_FIRST_PIPE_INSTANCE,
            PIPE_TYPE_BYTE | PIPE_READMODE_BYTE | PIPE_WAIT | PIPE_REJECT_REMOTE_CLIENTS,
            1,
            BUFFER,
            BUFFER,
            0,
            None,
        )
    };
    if handle.is_invalid() {
        let error = io::Error::last_os_error();
        return match error.raw_os_error() {
            Some(DENIED | BUSY) => Ok(Claim::Taken),
            _ => Err(unavailable(&error)),
        };
    }
    // SAFETY: the call above made `handle`, which nothing else owns; the file closes it.
    let pipe = unsafe { File::from_raw_handle(handle.0) };
    let closing = Arc::new(AtomicBool::new(false));
    let thread = {
        let (shared, closing) = (shared.clone(), closing.clone());
        thread::Builder::new()
            .name("cpui-single-instance".into())
            .spawn(move || serve(pipe, &shared, &closing))
            .map_err(|error| unavailable(&error))?
    };
    Ok(Claim::Held(Endpoint {
        name,
        closing,
        thread: Some(thread),
    }))
}

impl Drop for Endpoint {
    fn drop(&mut self) {
        self.closing.store(true, Ordering::Release);
        // The thread waits for a client: one that connects wakes it, to see that it is to stop.
        let _ = OpenOptions::new().write(true).open(&self.name);
        if let Some(thread) = self.thread.take() {
            let _ = thread.join();
        }
    }
}

/// Takes what launches hand over until the endpoint closes. The pipe closes with `pipe`.
fn serve(mut pipe: File, shared: &Shared, closing: &AtomicBool) {
    let handle = HANDLE(pipe.as_raw_handle());
    while !closing.load(Ordering::Acquire) {
        // SAFETY: `handle` is the pipe's, open until `pipe` drops; no overlapped I/O is used.
        let connected = unsafe { ConnectNamedPipe(handle, None) };
        let connected = match connected {
            Ok(()) => true,
            // The client came between the pipe's making and this call.
            Err(error) => error.code() == ERROR_PIPE_CONNECTED.to_hresult(),
        };
        if closing.load(Ordering::Acquire) {
            break;
        }
        if connected {
            receive(&mut pipe, shared);
            hung_up(&pipe);
        } else {
            thread::sleep(Duration::from_millis(50));
        }
        // SAFETY: as above.
        let _ = unsafe { DisconnectNamedPipe(handle) };
    }
}

/// Reads one message from the client, queues it and answers. Anything else is let go.
fn receive(pipe: &mut File, shared: &Shared) {
    let deadline = Instant::now() + WAIT;
    let mut header = [0; HEADER];
    if read_by(pipe, &mut header, deadline).is_none() {
        return;
    }
    let Some(len) = message::body_len(&header) else {
        return;
    };
    let mut body = vec![0; len];
    if read_by(pipe, &mut body, deadline).is_none() {
        return;
    }
    if let Some(activation) = message::decode(&body) {
        shared.push(activation);
        let _ = pipe.write_all(&[ACK]);
    }
}

/// Fills `buf` from the pipe, taking only what is there, so that a client that stops writing
/// cannot hold the thread past `deadline`. `None` if it did, or hung up.
fn read_by(pipe: &mut File, buf: &mut [u8], deadline: Instant) -> Option<()> {
    let mut done = 0;
    while done < buf.len() {
        let available = available(pipe)?;
        if available == 0 {
            if Instant::now() >= deadline {
                return None;
            }
            thread::sleep(Duration::from_millis(1));
            continue;
        }
        let end = done + (buf.len() - done).min(available as usize);
        pipe.read_exact(&mut buf[done..end]).ok()?;
        done = end;
    }
    Some(())
}

/// How many bytes wait in the pipe to be read, or `None` once the client has hung up.
fn available(pipe: &File) -> Option<u32> {
    let mut available = 0_u32;
    // SAFETY: the handle is the pipe's, and the one pointer passed is to a live `u32`.
    let peeked = unsafe {
        PeekNamedPipe(
            HANDLE(pipe.as_raw_handle()),
            None,
            0,
            None,
            Some(&raw mut available),
            None,
        )
    };
    peeked.ok().map(|()| available)
}

/// Waits for the client to hang up, which it does once it has read the answer: disconnecting
/// sooner would drop the answer. A client that does not is let go after `WAIT`.
fn hung_up(pipe: &File) {
    let deadline = Instant::now() + WAIT;
    while available(pipe).is_some() && Instant::now() < deadline {
        thread::sleep(Duration::from_millis(1));
    }
}

pub(crate) fn forward(id: &str, message: &[u8]) -> Result<Sent, Error> {
    let name = pipe_name(id);
    let deadline = Instant::now() + WAIT;
    let pipe = loop {
        match OpenOptions::new().read(true).write(true).open(&name) {
            Ok(pipe) => break pipe,
            Err(error) if error.kind() == io::ErrorKind::NotFound => return Ok(Sent::Gone),
            // Another launch is handing over: wait for the pipe to be free.
            Err(error) if error.raw_os_error() == Some(BUSY) => {
                if Instant::now() >= deadline {
                    return Err(Error::Unreachable);
                }
                thread::sleep(Duration::from_millis(10));
            }
            // The instance runs with rights this process lacks: it is there, and cannot be told.
            Err(error) if error.raw_os_error() == Some(DENIED) => return Err(Error::Unreachable),
            Err(error) => return Err(unavailable(&error)),
        }
    };
    // The window the instance brings forward may only come to the front for a process this
    // launch has allowed; this one has the user's last input, and the instance does not.
    let mut server = 0_u32;
    // SAFETY: the handle is the pipe's, and the pointer is to a live `u32`.
    let known =
        unsafe { GetNamedPipeServerProcessId(HANDLE(pipe.as_raw_handle()), &raw mut server) };
    if known.is_ok() {
        // SAFETY: takes a process id and touches no memory.
        let _ = unsafe { AllowSetForegroundWindow(server) };
    }
    // A pipe has no timeouts: the exchange runs on its own thread, which a hung instance leaves
    // waiting, and this one gives up on it.
    let (done, answer) = mpsc::channel();
    let message = message.to_vec();
    thread::spawn(move || {
        let mut pipe = pipe;
        let mut ack = [0];
        let sent = pipe.write_all(&message).and_then(|()| pipe.read_exact(&mut ack));
        let _ = done.send(sent.is_ok() && ack[0] == ACK);
    });
    match answer.recv_timeout(WAIT) {
        Ok(true) => Ok(Sent::Done),
        _ => Err(Error::Unreachable),
    }
}

/// The pipe of `id`: pipes are shared by every user of the machine, so the user is in the name.
fn pipe_name(id: &str) -> String {
    let user = std::env::var_os("USERNAME").unwrap_or_default();
    format!(r"\\.\pipe\{}", name(id, &user))
}

fn unavailable(error: &io::Error) -> Error {
    Error::Unavailable(error.to_string())
}
