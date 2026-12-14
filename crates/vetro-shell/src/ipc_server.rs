//! The control socket: a hotkey daemon, the settings window and the power
//! daemon all talk to the panel through one line of JSON.
//!
//! The socket is private: the directory is 0700, the socket 0600, only the
//! same uid may connect (SO_PEERCRED), a second panel cannot steal the
//! socket from a running one, and a flooding client is dropped instead of
//! freezing the panel.

use crate::platform::SurfaceId;
use std::io::{Read, Write};
use std::os::unix::fs::{FileTypeExt, MetadataExt, PermissionsExt};
use std::os::unix::net::{UnixListener, UnixStream};
use std::path::PathBuf;
use vetro_core::ipc::{Command, Event};

const MAX_CLIENTS: usize = 32;
const MAX_LINE: usize = 64 * 1024;
const MAX_READ_PER_POLL: usize = 64 * 1024;
const MAX_OUT_BUFFER: usize = 256 * 1024;
const MAX_COMMANDS_PER_POLL: usize = 128;

struct Client {
    id: u64,
    stream: UnixStream,
    buffer: Vec<u8>,
    out: Vec<u8>,
    dead: bool,
}

pub struct IpcServer {
    listener: UnixListener,
    clients: Vec<Client>,
    next_client: u64,
    path: PathBuf,
    /// (dev, ino) of the socket we bound, so Drop only removes our own.
    socket_id: (u64, u64),
}

impl IpcServer {
    pub fn bind() -> std::io::Result<IpcServer> {
        let path = vetro_core::ipc::socket_path();
        if let Some(parent) = path.parent() {
            std::fs::create_dir_all(parent)?;
            let _ = std::fs::set_permissions(parent, std::fs::Permissions::from_mode(0o700));
        }
        if path.exists() {
            // A live panel answers the connect: never steal its socket.
            if UnixStream::connect(&path).is_ok() {
                return Err(std::io::Error::new(
                    std::io::ErrorKind::AlreadyExists,
                    "another cpdesktop-panel is already running",
                ));
            }
            // Stale socket from a crashed panel: remove only an actual socket.
            let is_socket = std::fs::metadata(&path)
                .map(|meta| meta.file_type().is_socket())
                .unwrap_or(false);
            if is_socket {
                std::fs::remove_file(&path)?;
            } else {
                return Err(std::io::Error::new(
                    std::io::ErrorKind::AlreadyExists,
                    format!("{} exists and is not a socket", path.display()),
                ));
            }
        }
        let listener = UnixListener::bind(&path)?;
        let _ = std::fs::set_permissions(&path, std::fs::Permissions::from_mode(0o600));
        listener.set_nonblocking(true)?;
        let meta = std::fs::metadata(&path)?;
        Ok(IpcServer {
            listener,
            clients: Vec::new(),
            next_client: 1,
            path,
            socket_id: (meta.dev(), meta.ino()),
        })
    }

    /// Commands that arrived since the last call, with the client id to answer.
    pub fn poll(&mut self) -> Vec<(usize, Command)> {
        while let Ok((stream, _)) = self.listener.accept() {
            if self.clients.len() >= MAX_CLIENTS || !peer_is_self(&stream) {
                continue; // drop the connection
            }
            let _ = stream.set_nonblocking(true);
            let id = self.next_client;
            self.next_client += 1;
            self.clients.push(Client {
                id,
                stream,
                buffer: Vec::new(),
                out: Vec::new(),
                dead: false,
            });
        }

        let mut out = Vec::new();
        let mut chunk = [0u8; 8192];
        for client in self.clients.iter_mut() {
            // Flush queued replies first; a client that never reads is dropped
            // once its buffer grows past the cap.
            if !client.out.is_empty() {
                match client.stream.write(&client.out) {
                    Ok(written) => {
                        client.out.drain(..written);
                    }
                    Err(err) if err.kind() == std::io::ErrorKind::WouldBlock => {}
                    Err(_) => client.dead = true,
                }
                if client.out.len() > MAX_OUT_BUFFER {
                    client.dead = true;
                }
            }
            if client.dead {
                continue;
            }
            let mut budget = MAX_READ_PER_POLL;
            loop {
                if budget == 0 || out.len() >= MAX_COMMANDS_PER_POLL {
                    break;
                }
                let want = chunk.len().min(budget);
                match client.stream.read(&mut chunk[..want]) {
                    Ok(0) => {
                        client.dead = true;
                        break;
                    }
                    Ok(read) => {
                        budget -= read;
                        client.buffer.extend_from_slice(&chunk[..read]);
                        while let Some(position) =
                            client.buffer.iter().position(|byte| *byte == b'\n')
                        {
                            if position > MAX_LINE {
                                client.dead = true;
                                break;
                            }
                            let line: Vec<u8> = client.buffer.drain(..=position).collect();
                            let text = String::from_utf8_lossy(&line);
                            match serde_json::from_str::<Command>(text.trim()) {
                                Ok(command) => out.push((client.id as usize, command)),
                                Err(err) => eprintln!("vetro: bad ipc command: {err}"),
                            }
                            if out.len() >= MAX_COMMANDS_PER_POLL {
                                break;
                            }
                        }
                        if client.buffer.len() > MAX_LINE {
                            client.dead = true;
                            break;
                        }
                    }
                    Err(err) if err.kind() == std::io::ErrorKind::WouldBlock => break,
                    Err(_) => {
                        client.dead = true;
                        break;
                    }
                }
            }
        }
        self.clients.retain(|client| !client.dead);
        out
    }

    pub fn respond(&mut self, client: usize, event: &Event) {
        if let Some(client) = self
            .clients
            .iter_mut()
            .find(|entry| entry.id == client as u64)
        {
            queue(&mut client.out, event);
            flush_client(client);
        }
    }

    /// Tell every connected client (the settings window asks for this once).
    pub fn broadcast(&mut self, event: &Event) {
        for client in &mut self.clients {
            queue(&mut client.out, event);
            flush_client(client);
        }
        self.clients.retain(|client| !client.dead);
    }
}

fn queue(out: &mut Vec<u8>, event: &Event) {
    if let Ok(line) = serde_json::to_string(event) {
        out.extend_from_slice(line.as_bytes());
        out.push(b'\n');
    }
}

fn flush_client(client: &mut Client) {
    while !client.out.is_empty() {
        match client.stream.write(&client.out) {
            Ok(0) => break,
            Ok(written) => {
                client.out.drain(..written);
            }
            Err(err) if err.kind() == std::io::ErrorKind::WouldBlock => break,
            Err(_) => {
                client.dead = true;
                break;
            }
        }
    }
    if client.out.len() > MAX_OUT_BUFFER {
        client.dead = true;
    }
}

/// Only the same user may drive the panel (Quit, Lock, Apply, ...).
fn peer_is_self(stream: &UnixStream) -> bool {
    use std::os::unix::io::AsRawFd;
    #[repr(C)]
    struct Ucred {
        pid: libc::pid_t,
        uid: libc::uid_t,
        gid: libc::gid_t,
    }
    let mut cred = Ucred { pid: 0, uid: 0, gid: 0 };
    let mut len = std::mem::size_of::<Ucred>() as libc::socklen_t;
    let result = unsafe {
        libc::getsockopt(
            stream.as_raw_fd(),
            libc::SOL_SOCKET,
            libc::SO_PEERCRED,
            &mut cred as *mut Ucred as *mut libc::c_void,
            &mut len,
        )
    };
    if result != 0 {
        return false;
    }
    cred.uid == unsafe { libc::getuid() }
}

impl Drop for IpcServer {
    fn drop(&mut self) {
        // Remove the socket only if it is still the one we bound.
        if let Ok(meta) = std::fs::metadata(&self.path) {
            if (meta.dev(), meta.ino()) == self.socket_id {
                let _ = std::fs::remove_file(&self.path);
            }
        }
    }
}

/// Unused but handy when a surface closes: keeps the signature honest.
pub fn surface_tag(_id: SurfaceId) {}
