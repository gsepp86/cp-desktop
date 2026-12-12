//! The control socket: `vetro-open start`, a hotkey daemon, the settings window
//! and the power daemon all talk to the panel through one line of JSON.

use crate::platform::SurfaceId;
use std::io::{Read, Write};
use std::os::unix::net::{UnixListener, UnixStream};
use std::path::PathBuf;
use vetro_core::ipc::{Command, Event};

struct Client {
    stream: UnixStream,
    buffer: Vec<u8>,
}

pub struct IpcServer {
    listener: UnixListener,
    clients: Vec<Client>,
    path: PathBuf,
}

impl IpcServer {
    pub fn bind() -> std::io::Result<IpcServer> {
        let path = vetro_core::ipc::socket_path();
        if let Some(parent) = path.parent() {
            std::fs::create_dir_all(parent)?;
        }
        // A stale socket from a crashed panel would block the bind.
        let _ = std::fs::remove_file(&path);
        let listener = UnixListener::bind(&path)?;
        listener.set_nonblocking(true)?;
        Ok(IpcServer {
            listener,
            clients: Vec::new(),
            path,
        })
    }

    /// Commands that arrived since the last call, with the client to answer.
    pub fn poll(&mut self) -> Vec<(usize, Command)> {
        while let Ok((stream, _)) = self.listener.accept() {
            let _ = stream.set_nonblocking(true);
            self.clients.push(Client {
                stream,
                buffer: Vec::new(),
            });
        }
        let mut out = Vec::new();
        let mut chunk = [0u8; 8192];
        let mut closed = Vec::new();
        for (index, client) in self.clients.iter_mut().enumerate() {
            loop {
                match client.stream.read(&mut chunk) {
                    Ok(0) => {
                        closed.push(index);
                        break;
                    }
                    Ok(read) => {
                        client.buffer.extend_from_slice(&chunk[..read]);
                        while let Some(position) = client.buffer.iter().position(|byte| *byte == b'\n')
                        {
                            let line: Vec<u8> = client.buffer.drain(..=position).collect();
                            let text = String::from_utf8_lossy(&line);
                            match serde_json::from_str::<Command>(text.trim()) {
                                Ok(command) => out.push((index, command)),
                                Err(err) => eprintln!("vetro: bad ipc command: {err}"),
                            }
                        }
                    }
                    Err(err) if err.kind() == std::io::ErrorKind::WouldBlock => break,
                    Err(_) => {
                        closed.push(index);
                        break;
                    }
                }
            }
        }
        closed.sort_unstable();
        for index in closed.into_iter().rev() {
            self.clients.swap_remove(index);
        }
        out
    }

    pub fn respond(&mut self, client: usize, event: &Event) {
        if let Some(client) = self.clients.get_mut(client) {
            let line = serde_json::to_string(event).unwrap_or_else(|_| "{}".into());
            let _ = client.stream.write_all(format!("{line}\n").as_bytes());
        }
    }

    /// Tell every connected client (the settings window asks for this once).
    pub fn broadcast(&mut self, event: &Event) {
        if let Ok(line) = serde_json::to_string(event) {
            for client in &mut self.clients {
                let _ = client.stream.write_all(format!("{line}\n").as_bytes());
            }
        }
    }
}

impl Drop for IpcServer {
    fn drop(&mut self) {
        let _ = std::fs::remove_file(&self.path);
    }
}

/// Unused but handy when a surface closes: keeps the signature honest.
pub fn surface_tag(_id: SurfaceId) {}
