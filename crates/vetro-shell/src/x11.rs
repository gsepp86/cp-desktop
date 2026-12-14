//! X11 backend, working on bare Xorg and inside XWayland.
//!
//! The panel becomes an EWMH dock with struts, flyouts become override-redirect
//! popups, and frames are pushed with `PutImage` split into bands so a wide bar
//! never exceeds the maximum request length.
//!
//! Trackpad gestures are *not* taken from XInput2: on X11 the libinput driver
//! consumes three- and four-finger swipes before a client can see them, so the
//! shell takes gestures over IPC instead (see `Command::Gesture`).

use crate::platform::{Anchor, Platform, PlatformEvent, SurfaceId, SurfaceKind, SurfaceSpec, WindowInfo};
use std::collections::HashMap;
use std::os::unix::io::AsRawFd;
use std::time::{Duration, Instant};
use tiny_skia::Pixmap;
use vetro_core::keys::{keysym_to_char, KeyPress};
use vetro_ui::Canvas;
use x11rb::connection::Connection;
use x11rb::protocol::screensaver::ConnectionExt as ScreenSaverExt;
use x11rb::protocol::xproto::{
    Atom, AtomEnum, ClientMessageEvent, ConnectionExt,
    CreateGCAux, CreateWindowAux, EventMask, Gcontext, GrabMode, ImageFormat, InputFocus,
    KeyButMask, PropMode,
    Window, WindowClass,
};
use x11rb::protocol::Event as XEvent;
use x11rb::rust_connection::RustConnection;
use x11rb::wrapper::ConnectionExt as WrapperExt;
use x11rb::{COPY_DEPTH_FROM_PARENT, COPY_FROM_PARENT};

struct Atoms {
    wm_protocols: Atom,
    wm_delete: Atom,
    wm_type: Atom,
    type_dock: Atom,
    type_popup: Atom,
    type_notification: Atom,
    wm_state: Atom,
    state_above: Atom,
    state_skip_taskbar: Atom,
    state_skip_pager: Atom,
    state_sticky: Atom,
    wm_desktop: Atom,
    strut: Atom,
    strut_partial: Atom,
    client_list: Atom,
    active_window: Atom,
    wm_name: Atom,
    utf8_string: Atom,
    close_window: Atom,
    wm_state_hidden: Atom,
}

struct SurfaceData {
    window: Window,
    kind: SurfaceKind,
    width: u32,
    height: u32,
}

pub struct X11Platform {
    conn: RustConnection,
    screen_num: usize,
    root: Window,
    depth: u8,
    gc: Gcontext,
    scale: f32,
    atoms: Atoms,
    surfaces: HashMap<u32, SurfaceData>,
    /// Window holding our keyboard grab (a flyout with a text field).
    grabbed: Option<Window>,
    next_id: u32,
    keysyms: Vec<u32>,
    keycode_min: u8,
    keysyms_per_keycode: u8,
    shifted: bool,
    ctrl: bool,
    alt: bool,
    started: Instant,
}

impl X11Platform {
    pub fn connect() -> Result<X11Platform, String> {
        let (conn, screen_num) = x11rb::connect(None).map_err(|e| format!("x11: {e}"))?;
        let root = conn.setup().roots[screen_num].root;
        let depth = conn.setup().roots[screen_num].root_depth;
        let gc = conn.generate_id().map_err(|e| e.to_string())?;
        conn.create_gc(gc, root, &CreateGCAux::new())
            .map_err(|e| e.to_string())?;

        let atoms = Atoms {
            wm_protocols: intern(&conn, b"WM_PROTOCOLS")?,
            wm_delete: intern(&conn, b"WM_DELETE_WINDOW")?,
            wm_type: intern(&conn, b"_NET_WM_WINDOW_TYPE")?,
            type_dock: intern(&conn, b"_NET_WM_WINDOW_TYPE_DOCK")?,
            type_popup: intern(&conn, b"_NET_WM_WINDOW_TYPE_POPUP_MENU")?,
            type_notification: intern(&conn, b"_NET_WM_WINDOW_TYPE_NOTIFICATION")?,
            wm_state: intern(&conn, b"_NET_WM_STATE")?,
            state_above: intern(&conn, b"_NET_WM_STATE_ABOVE")?,
            state_skip_taskbar: intern(&conn, b"_NET_WM_STATE_SKIP_TASKBAR")?,
            state_skip_pager: intern(&conn, b"_NET_WM_STATE_SKIP_PAGER")?,
            state_sticky: intern(&conn, b"_NET_WM_STATE_STICKY")?,
            wm_desktop: intern(&conn, b"_NET_WM_DESKTOP")?,
            strut: intern(&conn, b"_NET_WM_STRUT")?,
            strut_partial: intern(&conn, b"_NET_WM_STRUT_PARTIAL")?,
            client_list: intern(&conn, b"_NET_CLIENT_LIST")?,
            active_window: intern(&conn, b"_NET_ACTIVE_WINDOW")?,
            wm_name: intern(&conn, b"_NET_WM_NAME")?,
            utf8_string: intern(&conn, b"UTF8_STRING")?,
            close_window: intern(&conn, b"_NET_CLOSE_WINDOW")?,
            wm_state_hidden: intern(&conn, b"_NET_WM_STATE_HIDDEN")?,
        };

        let keycode_min = conn.setup().min_keycode;
        let max_keycode = conn.setup().max_keycode;
        let count = max_keycode.saturating_sub(keycode_min) + 1;
        let mapping = conn
            .get_keyboard_mapping(keycode_min, count)
            .map_err(|e| e.to_string())?
            .reply()
            .map_err(|e| e.to_string())?;

        Ok(X11Platform {
            conn,
            screen_num,
            root,
            depth,
            gc,
            scale: detect_scale(),
            atoms,
            surfaces: HashMap::new(),
            grabbed: None,
            next_id: 1,
            keysyms: mapping.keysyms,
            keycode_min,
            keysyms_per_keycode: mapping.keysyms_per_keycode,
            shifted: false,
            ctrl: false,
            alt: false,
            started: Instant::now(),
        })
    }

    fn intern_pixels(&self) -> u32 {
        self.conn.setup().roots[self.screen_num].white_pixel
    }

    fn screen_width_px(&self) -> u32 {
        self.conn.setup().roots[self.screen_num].width_in_pixels as u32
    }

    fn screen_height_px(&self) -> u32 {
        self.conn.setup().roots[self.screen_num].height_in_pixels as u32
    }

    fn change_atoms(&self, window: Window, property: Atom, values: &[Atom]) -> Result<(), String> {
        let mut data = Vec::with_capacity(values.len() * 4);
        for value in values {
            data.extend_from_slice(&value.to_ne_bytes());
        }
        self.conn
            .change_property(
                PropMode::REPLACE,
                window,
                property,
                AtomEnum::ATOM,
                32,
                values.len() as u32,
                &data,
            )
            .map_err(|e| e.to_string())?;
        Ok(())
    }

    fn change_cardinals(
        &self,
        window: Window,
        property: Atom,
        values: &[u32],
    ) -> Result<(), String> {
        let mut data = Vec::with_capacity(values.len() * 4);
        for value in values {
            data.extend_from_slice(&value.to_ne_bytes());
        }
        self.conn
            .change_property(
                PropMode::REPLACE,
                window,
                property,
                AtomEnum::CARDINAL,
                32,
                values.len() as u32,
                &data,
            )
            .map_err(|e| e.to_string())?;
        Ok(())
    }

    fn set_struts(&self, window: Window, height: u32, anchor: Anchor) {
        let mut strut = [0u32; 12];
        match anchor {
            Anchor::Bottom => {
                strut[3] = height;
                strut[11] = self.screen_width_px().saturating_sub(1);
            }
            Anchor::Top => {
                strut[2] = height;
                strut[9] = self.screen_width_px().saturating_sub(1);
            }
            Anchor::Center => return,
        }
        let _ = self.change_cardinals(window, self.atoms.strut, &strut);
        let _ = self.change_cardinals(window, self.atoms.strut_partial, &strut);
    }

    fn surface_for_window(&self, window: Window) -> Option<u32> {
        self.surfaces
            .iter()
            .find(|(_, data)| data.window == window)
            .map(|(id, _)| *id)
    }

    fn keysym_for(&self, keycode: u8) -> (u32, Option<char>) {
        let index = keycode.saturating_sub(self.keycode_min) as usize;
        let base = index * self.keysyms_per_keycode as usize;
        let offset = if self.shifted { 1 } else { 0 };
        let keysym = self
            .keysyms
            .get(base + offset)
            .or_else(|| self.keysyms.get(base))
            .copied()
            .unwrap_or(0);
        // Modifiers change the keysym, but shift already picked the shifted one.
        let plain = self
            .keysyms
            .get(base)
            .copied()
            .unwrap_or(keysym);
        let text = keysym_to_char(if self.ctrl { plain & 0x1f } else { keysym });
        (keysym, text)
    }

    fn property_cardinals(&self, window: Window, property: Atom) -> Vec<u32> {
        self.conn
            .get_property(false, window, property, AtomEnum::CARDINAL, 0, 32)
            .ok()
            .and_then(|cookie| cookie.reply().ok())
            .and_then(|reply| reply.value32().map(|values| values.collect()))
            .unwrap_or_default()
    }

    fn property_atoms(&self, window: Window, property: Atom) -> Vec<Atom> {
        self.conn
            .get_property(false, window, property, AtomEnum::ATOM, 0, 32)
            .ok()
            .and_then(|cookie| cookie.reply().ok())
            .and_then(|reply| reply.value32().map(|values| values.collect()))
            .unwrap_or_default()
    }

    fn property_string(&self, window: Window, property: Atom) -> Option<String> {
        let reply = self
            .conn
            .get_property(false, window, property, AtomEnum::ANY, 0, 1024)
            .ok()?
            .reply()
            .ok()?;
        if reply.value.is_empty() {
            None
        } else {
            Some(String::from_utf8_lossy(&reply.value).to_string())
        }
    }

    fn send_ewmh(&self, window: Window, message: Atom, data: [u32; 5]) -> Result<(), String> {
        let event = ClientMessageEvent::new(32, window, message, data);
        self.conn
            .send_event(
                false,
                self.root,
                EventMask::SUBSTRUCTURE_REDIRECT | EventMask::SUBSTRUCTURE_NOTIFY,
                event,
            )
            .map_err(|e| e.to_string())?;
        self.conn.flush().map_err(|e| e.to_string())?;
        Ok(())
    }
}

impl Platform for X11Platform {
    fn name(&self) -> &'static str {
        "x11"
    }

    /// X11 has no per-surface alpha without an ARGB visual plus a compositor, so
    /// the shell clears the frame over an opaque background before presenting.
    fn opaque(&self) -> bool {
        true
    }

    fn scale(&self) -> f32 {
        self.scale
    }

    fn create_surface(&mut self, spec: SurfaceSpec) -> Result<SurfaceId, String> {
        let id = self.next_id;
        self.next_id += 1;
        let window = self.conn.generate_id().map_err(|e| e.to_string())?;

        let width_px = if spec.width > 0.0 {
            (spec.width * self.scale).round().max(1.0) as u32
        } else {
            self.screen_width_px()
        };
        let height_px = (spec.height * self.scale).round().max(1.0) as u32;

        let (x, y) = match spec.kind {
            SurfaceKind::Panel => {
                let x = if spec.width > 0.0 {
                    ((self.screen_width_px().saturating_sub(width_px)) / 2) as i16
                } else {
                    0
                };
                let y = match spec.anchor {
                    Anchor::Bottom => self.screen_height_px().saturating_sub(height_px) as i16,
                    _ => 0,
                };
                (x, y)
            }
            SurfaceKind::Flyout => {
                let centre = self.screen_width_px() as f32 / 2.0 + spec.offset_x * self.scale;
                let x = (centre - width_px as f32 / 2.0)
                    .clamp(0.0, (self.screen_width_px().saturating_sub(width_px)) as f32)
                    as i16;
                let y = match spec.anchor {
                    Anchor::Top => (spec.margin_bottom * self.scale).max(0.0) as i16,
                    _ => (self.screen_height_px() as f32
                        - height_px as f32
                        - spec.margin_bottom * self.scale)
                        .max(0.0) as i16,
                };
                (x, y)
            }
            SurfaceKind::Window => (
                (self.screen_width_px().saturating_sub(width_px) / 2) as i16,
                (self.screen_height_px().saturating_sub(height_px) / 2) as i16,
            ),
            SurfaceKind::Overlay => (0, 0),
        };

        let override_redirect = matches!(spec.kind, SurfaceKind::Flyout | SurfaceKind::Overlay);
        let aux = CreateWindowAux::new()
            .background_pixel(self.intern_pixels())
            .override_redirect(if override_redirect { 1 } else { 0 })
            .event_mask(
                EventMask::EXPOSURE
                    | EventMask::BUTTON_PRESS
                    | EventMask::BUTTON_RELEASE
                    | EventMask::POINTER_MOTION
                    | EventMask::ENTER_WINDOW
                    | EventMask::LEAVE_WINDOW
                    | EventMask::KEY_PRESS
                    | EventMask::KEY_RELEASE
                    | EventMask::STRUCTURE_NOTIFY
                    | EventMask::FOCUS_CHANGE,
            );

        self.conn
            .create_window(
                COPY_DEPTH_FROM_PARENT,
                window,
                self.root,
                x,
                y,
                width_px.min(u16::MAX as u32) as u16,
                height_px.min(u16::MAX as u32) as u16,
                0,
                WindowClass::INPUT_OUTPUT,
                COPY_FROM_PARENT,
                &aux,
            )
            .map_err(|e| e.to_string())?;

        let title = spec.title.as_bytes();
        let _ = self.conn.change_property8(
            PropMode::REPLACE,
            window,
            self.atoms.wm_name,
            self.atoms.utf8_string,
            title,
        );
        let _ = self.conn.change_property8(
            PropMode::REPLACE,
            window,
            AtomEnum::WM_NAME,
            AtomEnum::STRING,
            title,
        );
        let _ = self.conn.change_property8(
            PropMode::REPLACE,
            window,
            AtomEnum::WM_CLASS,
            AtomEnum::STRING,
            b"vetro\0Vetro\0",
        );

        match spec.kind {
            SurfaceKind::Panel => {
                let _ = self.change_atoms(window, self.atoms.wm_type, &[self.atoms.type_dock]);
                let _ = self.change_atoms(
                    window,
                    self.atoms.wm_state,
                    &[
                        self.atoms.state_above,
                        self.atoms.state_skip_taskbar,
                        self.atoms.state_skip_pager,
                        self.atoms.state_sticky,
                    ],
                );
                let _ = self.change_cardinals(window, self.atoms.wm_desktop, &[0xFFFF_FFFF]);
                if spec.exclusive > 0.0 {
                    self.set_struts(window, height_px, spec.anchor);
                }
            }
            SurfaceKind::Flyout => {
                let _ = self.change_atoms(window, self.atoms.wm_type, &[self.atoms.type_popup]);
                let _ = self.change_atoms(window, self.atoms.wm_state, &[self.atoms.state_above]);
            }
            SurfaceKind::Overlay => {
                let _ =
                    self.change_atoms(window, self.atoms.wm_type, &[self.atoms.type_notification]);
            }
            SurfaceKind::Window => {
                let _ =
                    self.change_atoms(window, self.atoms.wm_protocols, &[self.atoms.wm_delete]);
            }
        }

        self.conn.map_window(window).map_err(|e| e.to_string())?;
        if spec.kind == SurfaceKind::Flyout && spec.keyboard {
            // Override-redirect popups get no focus from the WM: grab the
            // keyboard so Start search / quick-add typing reaches the flyout
            // instead of leaking into the app underneath. Released on close.
            if let Ok(cookie) = self.conn.grab_keyboard(
                true,
                window,
                x11rb::CURRENT_TIME,
                GrabMode::ASYNC,
                GrabMode::ASYNC,
            ) {
                let _ = cookie.reply();
            }
            self.grabbed = Some(window);
        } else if spec.kind == SurfaceKind::Window {
            let _ = self.conn.set_input_focus(
                InputFocus::PARENT,
                window,
                x11rb::CURRENT_TIME,
            );
        }
        let _ = self.conn.flush();
        self.surfaces.insert(
            id,
            SurfaceData {
                window,
                kind: spec.kind,
                width: width_px,
                height: height_px,
            },
        );
        Ok(SurfaceId(id))
    }

    fn destroy_surface(&mut self, id: SurfaceId) {
        if let Some(data) = self.surfaces.remove(&id.0) {
            if self.grabbed == Some(data.window) {
                let _ = self.conn.ungrab_keyboard(x11rb::CURRENT_TIME);
                self.grabbed = None;
            }
            let _ = self.conn.destroy_window(data.window);
            let _ = self.conn.flush();
        }
    }

    fn present(&mut self, id: SurfaceId, canvas: &Canvas) -> Result<(), String> {
        let Some(data) = self.surfaces.get(&id.0) else {
            return Ok(());
        };
        let width = canvas.pixmap().width();
        let height = canvas.pixmap().height();
        if width == 0 || height == 0 {
            return Ok(());
        }
        // tiny-skia is RGBA, X11 wants BGRX in a ZPixmap.
        let source = canvas.data();
        let mut converted = vec![0u8; source.len()];
        for pixel in (0..source.len()).step_by(4) {
            converted[pixel] = source[pixel + 2];
            converted[pixel + 1] = source[pixel + 1];
            converted[pixel + 2] = source[pixel];
            converted[pixel + 3] = 255;
        }

        let row_bytes = width as usize * 4;
        // The core protocol only guarantees 16 KiB requests without
        // BIG-REQUESTS; 60 KiB is safe on every server and keeps the number of
        // PutImage calls per frame small.
        const MAX_REQUEST: usize = 60_000;
        let rows_per_band = ((MAX_REQUEST.saturating_sub(2048)) / row_bytes.max(1)).max(1);
        let mut row_start = 0usize;
        while row_start < height as usize {
            let rows = (height as usize - row_start).min(rows_per_band);
            let start = row_start * row_bytes;
            let end = start + rows * row_bytes;
            let slice = &converted[start..end];
            self.conn
                .put_image(
                    ImageFormat::Z_PIXMAP,
                    data.window,
                    self.gc,
                    width as u16,
                    rows as u16,
                    0,
                    row_start as i16,
                    0,
                    self.depth,
                    slice,
                )
                .map_err(|e| e.to_string())?;
            row_start += rows;
        }
        self.conn.flush().map_err(|e| e.to_string())?;
        Ok(())
    }

    fn poll(&mut self, timeout: Duration) -> Result<Vec<PlatformEvent>, String> {
        // Events already buffered by x11rb (after synchronous replies) must
        // not wait for the socket to become readable again.
        let mut buffered = Vec::new();
        while let Some(event) = self.conn.poll_for_event().map_err(|e| e.to_string())? {
            self.translate(event, &mut buffered);
            if buffered.len() > 256 {
                break;
            }
        }
        if !buffered.is_empty() {
            return Ok(buffered);
        }
        let fd = self.conn.stream().as_raw_fd();
        let mut descriptor = libc::pollfd {
            fd,
            events: libc::POLLIN,
            revents: 0,
        };
        let millis = timeout.as_millis().min(1000) as i32;
        unsafe {
            libc::poll(&mut descriptor, 1, millis);
        }

        let mut events = Vec::new();
        if descriptor.revents & (libc::POLLERR | libc::POLLHUP) != 0 {
            events.push(PlatformEvent::Disconnected);
            return Ok(events);
        }
        while let Some(event) = self.conn.poll_for_event().map_err(|e| e.to_string())? {
            self.translate(event, &mut events);
            if events.len() > 256 {
                break;
            }
        }
        Ok(events)
    }

    fn idle(&mut self) -> Option<Duration> {
        let reply = self
            .conn
            .screensaver_query_info(self.root)
            .ok()?
            .reply()
            .ok()?;
        Some(Duration::from_millis(reply.ms_since_user_input as u64))
    }

    fn windows(&mut self) -> Vec<WindowInfo> {
        let reply = self
            .conn
            .get_property(
                false,
                self.root,
                self.atoms.client_list,
                AtomEnum::WINDOW,
                0,
                4096,
            )
            .ok()
            .and_then(|cookie| cookie.reply().ok());
        let Some(reply) = reply else {
            return Vec::new();
        };
        let Some(ids) = reply.value32() else {
            return Vec::new();
        };
        let active = self.active_window();
        let mut out = Vec::new();
        for id in ids {
            let title = self
                .property_string(id, self.atoms.wm_name)
                .or_else(|| self.property_string(id, u32::from(AtomEnum::WM_NAME)))
                .filter(|text| !text.is_empty())
                .unwrap_or_else(|| "Window".to_string());
            let class = self
                .property_string(id, u32::from(AtomEnum::WM_CLASS))
                .unwrap_or_default();
            // WM_CLASS is "instance\0class\0".
            let app_id = class
                .split('\0')
                .filter(|part| !part.is_empty())
                .next_back()
                .unwrap_or("")
                .to_string();
            let minimized = self
                .property_atoms(id, self.atoms.wm_state)
                .iter()
                .any(|atom| *atom == self.atoms.wm_state_hidden);
            out.push(WindowInfo {
                id: id as u64,
                title,
                app_id,
                active: active == Some(id as u64),
                minimized,
            });
            if out.len() >= 32 {
                break;
            }
        }
        out
    }

    fn active_window(&mut self) -> Option<u64> {
        let value = self
            .property_cardinals(self.root, self.atoms.active_window)
            .first()
            .copied()?;
        if value == 0 {
            None
        } else {
            Some(value as u64)
        }
    }

    fn focus_window(&mut self, window: u64) {
        let _ = self.send_ewmh(window as Window, self.atoms.active_window, [2, 0, 0, 0, 0]);
    }

    fn close_window(&mut self, window: u64) {
        let _ = self.send_ewmh(window as Window, self.atoms.close_window, [0, 0, 0, 0, 0]);
    }

    fn thumbnail(&mut self, window: u64, width: u32, height: u32) -> Option<Pixmap> {
        if width == 0 || height == 0 {
            return None;
        }
        let geometry = self.conn.get_geometry(window as Window).ok()?.reply().ok()?;
        if geometry.width == 0 || geometry.height == 0 {
            return None;
        }
        let image = self
            .conn
            .get_image(
                ImageFormat::Z_PIXMAP,
                window as Window,
                0,
                0,
                geometry.width,
                geometry.height,
                !0,
            )
            .ok()?
            .reply()
            .ok()?;
        let bytes_per_pixel =
            if image.data.len() >= geometry.width as usize * geometry.height as usize * 4 {
                4usize
            } else {
                3usize
            };
        let source_width = geometry.width as u32;
        let source_height = geometry.height as u32;
        let mut pixmap = Pixmap::new(width, height)?;
        let target = pixmap.data_mut();
        for y in 0..height {
            let source_y = (y as u64 * source_height as u64 / height as u64) as u32;
            for x in 0..width {
                let source_x = (x as u64 * source_width as u64 / width as u64) as u32;
                let index = ((source_y * source_width + source_x) as usize) * bytes_per_pixel;
                if index + 2 >= image.data.len() {
                    continue;
                }
                let target_index = ((y * width + x) as usize) * 4;
                target[target_index] = image.data[index + 2];
                target[target_index + 1] = image.data[index + 1];
                target[target_index + 2] = image.data[index];
                target[target_index + 3] = 255;
            }
        }
        Some(pixmap)
    }

    fn screen_size(&mut self) -> Option<(f32, f32)> {
        Some((
            self.screen_width_px() as f32 / self.scale,
            self.screen_height_px() as f32 / self.scale,
        ))
    }

    fn show_desktop(&mut self) {
        // EWMH: _NET_SHOWING_DESKTOP is a ClientMessage to the root window,
        // not a property write (writing the property is a no-op).
        if let Ok(atom) = intern(&self.conn, b"_NET_SHOWING_DESKTOP") {
            let _ = self.send_ewmh(self.root, atom, [1, 0, 0, 0, 0]);
        }
    }
}

impl X11Platform {
    fn translate(&mut self, event: XEvent, out: &mut Vec<PlatformEvent>) {
        match event {
            XEvent::ButtonPress(ev) => {
                let Some(id) = self.surface_for_window(ev.event) else {
                    return;
                };
                let x = ev.event_x as f32 / self.scale;
                let y = ev.event_y as f32 / self.scale;
                if ev.detail == 4 || ev.detail == 5 {
                    out.push(PlatformEvent::Scroll {
                        id: SurfaceId(id),
                        x,
                        y,
                        dy: if ev.detail == 4 { 1.0 } else { -1.0 },
                    });
                    return;
                }
                out.push(PlatformEvent::Button {
                    id: SurfaceId(id),
                    x,
                    y,
                    button: ev.detail as u8,
                    pressed: true,
                });
            }
            XEvent::ButtonRelease(ev) => {
                let Some(id) = self.surface_for_window(ev.event) else {
                    return;
                };
                out.push(PlatformEvent::Button {
                    id: SurfaceId(id),
                    x: ev.event_x as f32 / self.scale,
                    y: ev.event_y as f32 / self.scale,
                    button: ev.detail as u8,
                    pressed: false,
                });
            }
            XEvent::MotionNotify(ev) => {
                let Some(id) = self.surface_for_window(ev.event) else {
                    return;
                };
                out.push(PlatformEvent::Pointer {
                    id: SurfaceId(id),
                    x: ev.event_x as f32 / self.scale,
                    y: ev.event_y as f32 / self.scale,
                });
            }
            XEvent::KeyPress(ev) | XEvent::KeyRelease(ev) => {
                let pressed = matches!(event, XEvent::KeyPress(_));
                let Some(id) = self.surface_for_window(ev.event) else {
                    return;
                };
                self.shifted = ev.state.contains(KeyButMask::SHIFT);
                self.ctrl = ev.state.contains(KeyButMask::CONTROL);
                self.alt = ev.state.contains(KeyButMask::MOD1);
                let (keysym, text) = self.keysym_for(ev.detail);
                out.push(PlatformEvent::Key {
                    id: SurfaceId(id),
                    key: KeyPress {
                        keysym,
                        text: if pressed { text } else { None },
                        ctrl: self.ctrl,
                        shift: self.shifted,
                        alt: self.alt,
                        pressed,
                    },
                });
            }
            XEvent::LeaveNotify(ev) => {
                if let Some(id) = self.surface_for_window(ev.event) {
                    out.push(PlatformEvent::Leave { id: SurfaceId(id) });
                }
            }
            XEvent::Expose(ev) => {
                if let Some(id) = self.surface_for_window(ev.window) {
                    // Ask for a repaint by reporting a configure of the same size.
                    if let Some(data) = self.surfaces.get(&id) {
                        out.push(PlatformEvent::Configure {
                            id: SurfaceId(id),
                            width: data.width as f32 / self.scale,
                            height: data.height as f32 / self.scale,
                        });
                    }
                }
            }
            XEvent::ConfigureNotify(ev) => {
                if let Some(id) = self.surface_for_window(ev.window) {
                    if let Some(data) = self.surfaces.get_mut(&id) {
                        data.width = ev.width as u32;
                        data.height = ev.height as u32;
                    }
                    out.push(PlatformEvent::Configure {
                        id: SurfaceId(id),
                        width: ev.width as f32 / self.scale,
                        height: ev.height as f32 / self.scale,
                    });
                }
            }
            XEvent::FocusIn(ev) => {
                if let Some(id) = self.surface_for_window(ev.event) {
                    out.push(PlatformEvent::Focus {
                        id: SurfaceId(id),
                        focused: true,
                    });
                }
            }
            XEvent::FocusOut(ev) => {
                if let Some(id) = self.surface_for_window(ev.event) {
                    out.push(PlatformEvent::Focus {
                        id: SurfaceId(id),
                        focused: false,
                    });
                }
            }
            XEvent::ClientMessage(ev) => {
                let data = ev.data.as_data32();
                if ev.type_ == self.atoms.wm_protocols && data[0] == self.atoms.wm_delete {
                    if let Some(id) = self.surface_for_window(ev.window) {
                        out.push(PlatformEvent::CloseRequest { id: SurfaceId(id) });
                    }
                }
            }
            _ => {}
        }
    }
}

impl Drop for X11Platform {
    fn drop(&mut self) {
        for data in self.surfaces.values() {
            let _ = self.conn.destroy_window(data.window);
        }
        let _ = self.conn.free_gc(self.gc);
        let _ = self.conn.flush();
    }
}

fn intern(conn: &RustConnection, name: &[u8]) -> Result<Atom, String> {
    conn.intern_atom(false, name)
        .map_err(|e| e.to_string())?
        .reply()
        .map(|reply| reply.atom)
        .map_err(|e| e.to_string())
}

/// Fractional scaling from the environment.
fn detect_scale() -> f32 {
    for name in ["VETRO_SCALE", "GDK_SCALE"] {
        if let Ok(value) = std::env::var(name) {
            if let Ok(scale) = value.parse::<f32>() {
                if scale > 0.5 && scale < 8.0 {
                    return scale;
                }
            }
        }
    }
    1.0
}
