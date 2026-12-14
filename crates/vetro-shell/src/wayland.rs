//! Wayland backend: layer-shell surfaces plus `wl_shm` buffers.
//!
//! The panel is a keyboard-interactive layer surface with an exclusive zone; the
//! settings and calendar windows are ordinary `xdg`-less top-level layer surfaces
//! on the normal layer. Everything is drawn by `vetro-ui` into a pixel buffer, so
//! this file only deals with protocol plumbing.
//!
//! Two buffers per surface are kept and reused; a frame that finds both busy is
//! skipped, which is what every Wayland client does.

use crate::platform::{Anchor, Platform, PlatformEvent, SurfaceId, SurfaceKind, SurfaceSpec, WindowInfo};
use std::collections::HashMap;
use std::os::fd::{AsFd, FromRawFd, OwnedFd};use std::time::Duration;
use tiny_skia::Pixmap;
use vetro_core::keys::XkbMapper;
use vetro_ui::Canvas;
use wayland_client::globals::{registry_queue_init, GlobalList, GlobalListContents};
use wayland_client::protocol::{
    wl_buffer, wl_compositor, wl_keyboard, wl_output, wl_pointer, wl_registry, wl_seat, wl_shm,
    wl_shm_pool, wl_surface,
};
use wayland_client::{Connection, Dispatch, Proxy, QueueHandle};
use wayland_protocols_wlr::layer_shell::v1::client::{zwlr_layer_shell_v1, zwlr_layer_surface_v1};

struct ShmBuffer {
    buffer: wl_buffer::WlBuffer,
    ptr: *mut u8,
    len: usize,
    width: u32,
    height: u32,
    busy: bool,
    _file: OwnedFd,
}

impl ShmBuffer {
    /// Canvas pixels are RGBA; `Argb8888` in little-endian memory is BGRA,
    /// so red and blue swap while copying (same shuffle the X11 backend does).
    fn write(&mut self, data: &[u8]) {
        let count = data.len().min(self.len);
        let pixels = count / 4;
        unsafe {
            for index in 0..pixels {
                let src = data.as_ptr().add(index * 4);
                let dst = self.ptr.add(index * 4);
                *dst = *src.add(2);
                *dst.add(1) = *src.add(1);
                *dst.add(2) = *src;
                *dst.add(3) = *src.add(3);
            }
        }
    }
}

impl Drop for ShmBuffer {
    fn drop(&mut self) {
        // Destroy the protocol object too, or every resize leaks a wl_buffer
        // on the compositor side.
        self.buffer.destroy();
        unsafe {
            libc::munmap(self.ptr as *mut libc::c_void, self.len);
        }
    }
}

struct Surface {
    id: u32,
    window: wl_surface::WlSurface,
    layer: zwlr_layer_surface_v1::ZwlrLayerSurfaceV1,
    kind: SurfaceKind,
    /// Buffer size in physical pixels.
    width: u32,
    height: u32,
    /// Size in surface-local (logical) pixels, as the compositor asked.
    logical_width: u32,
    logical_height: u32,
    configured: bool,
    buffers: Vec<ShmBuffer>,
    current: usize,
}

pub struct WaylandPlatform {
    conn: Connection,
    queue: wayland_client::EventQueue<WlState>,
    state: WlState,
    next_id: u32,
}

pub struct WlState {
    compositor: wl_compositor::WlCompositor,
    layer_shell: zwlr_layer_shell_v1::ZwlrLayerShellV1,
    shm: wl_shm::WlShm,
    surfaces: HashMap<u32, Surface>,
    events: Vec<PlatformEvent>,
    pointer: Option<wl_pointer::WlPointer>,
    keyboard: Option<wl_keyboard::WlKeyboard>,
    keymap: Option<XkbMapper>,
    pointer_surface: Option<u32>,
    keyboard_surface: Option<u32>,
    pointer_position: (f32, f32),
    scale: f32,
    /// Largest output size reported by wl_output, in logical pixels.
    output_size: Option<(f32, f32)>,
}

impl WaylandPlatform {
    pub fn connect() -> Result<WaylandPlatform, String> {
        let conn = Connection::connect_to_env().map_err(|e| format!("wayland: {e}"))?;
        let (globals, queue): (GlobalList, wayland_client::EventQueue<WlState>) =
            registry_queue_init(&conn).map_err(|e| format!("wayland registry: {e}"))?;
        let qh = queue.handle();

        let compositor: wl_compositor::WlCompositor = globals
            .bind(&qh, 1..=6, ())
            .map_err(|e| format!("wl_compositor: {e}"))?;
        let shm: wl_shm::WlShm = globals
            .bind(&qh, 1..=1, ())
            .map_err(|e| format!("wl_shm: {e}"))?;
        let layer_shell: zwlr_layer_shell_v1::ZwlrLayerShellV1 = globals
            .bind(&qh, 1..=4, ())
            .map_err(|e| {
                format!(
                    "zwlr_layer_shell_v1 missing: {e}. Vetro's panel needs a wlroots-based \
                     compositor (Sway, Hyprland, river, Wayfire) or KDE Plasma's layer shell."
                )
            })?;
        let seat: wl_seat::WlSeat = globals
            .bind(&qh, 1..=7, ())
            .map_err(|e| format!("wl_seat: {e}"))?;
        let _ = globals.bind::<wl_output::WlOutput, _, _>(&qh, 1..=4, ());

        let pointer = seat.get_pointer(&qh, ());
        let keyboard = seat.get_keyboard(&qh, ());

        let state = WlState {
            compositor,
            layer_shell,
            shm,
            surfaces: HashMap::new(),
            events: Vec::new(),
            pointer: Some(pointer),
            keyboard: Some(keyboard),
            keymap: None,
            pointer_surface: None,
            keyboard_surface: None,
            pointer_position: (0.0, 0.0),
            scale: detect_scale(),
            output_size: None,
        };

        let mut platform = WaylandPlatform {
            conn,
            queue,
            state,
            next_id: 1,
        };
        // One roundtrip so wl_output mode events land before the shell asks
        // for the screen size.
        let _ = platform.queue.roundtrip(&mut platform.state);
        Ok(platform)
    }

    fn flush(&mut self) {
        let _ = self.conn.flush();
        let _ = self.queue.dispatch_pending(&mut self.state);
    }
}

impl Platform for WaylandPlatform {
    fn name(&self) -> &'static str {
        "wayland"
    }

    fn scale(&self) -> f32 {
        self.state.scale
    }

    fn create_surface(&mut self, spec: SurfaceSpec) -> Result<SurfaceId, String> {
        let id = self.next_id;
        self.next_id += 1;
        let qh = self.queue.handle();
        let window = self.state.compositor.create_surface(&qh, ());

        let layer = match spec.kind {
            SurfaceKind::Panel => zwlr_layer_shell_v1::Layer::Top,
            SurfaceKind::Flyout => zwlr_layer_shell_v1::Layer::Overlay,
            SurfaceKind::Overlay => zwlr_layer_shell_v1::Layer::Overlay,
            SurfaceKind::Window => zwlr_layer_shell_v1::Layer::Top,
        };
        let namespace = match spec.kind {
            SurfaceKind::Panel => "cpdesktop-panel",
            SurfaceKind::Window => "cpdesktop-window",
            SurfaceKind::Flyout => "cpdesktop-flyout",
            SurfaceKind::Overlay => "cpdesktop-overlay",
        };
        let layer_surface = self.state.layer_shell.get_layer_surface(
            &window,
            None,
            layer,
            namespace.to_string(),
            &qh,
            id,
        );

        let mut anchor = match spec.anchor {
            Anchor::Bottom => zwlr_layer_surface_v1::Anchor::Bottom,
            Anchor::Top => zwlr_layer_surface_v1::Anchor::Top,
            // No edge anchor: the compositor centres the surface. An overlay
            // instead anchors to every edge so it covers the whole output.
            Anchor::Center if spec.kind == SurfaceKind::Overlay => {
                zwlr_layer_surface_v1::Anchor::Top
                    | zwlr_layer_surface_v1::Anchor::Bottom
                    | zwlr_layer_surface_v1::Anchor::Left
                    | zwlr_layer_surface_v1::Anchor::Right
            }
            Anchor::Center => zwlr_layer_surface_v1::Anchor::empty(),
        };
        if spec.kind == SurfaceKind::Panel {
            anchor |= zwlr_layer_surface_v1::Anchor::Left | zwlr_layer_surface_v1::Anchor::Right;
        } else if spec.kind == SurfaceKind::Flyout && spec.offset_x != 0.0 {
            anchor |= zwlr_layer_surface_v1::Anchor::Left;
        }
        layer_surface.set_anchor(anchor);
        if spec.kind == SurfaceKind::Panel && spec.exclusive > 0.0 {
            layer_surface.set_exclusive_zone(spec.exclusive.round() as i32);
        }
        let edge_margin = spec.margin_bottom.round().max(0.0) as i32;
        let left_margin = if spec.offset_x != 0.0 {
            spec.margin_left.round().max(0.0) as i32
        } else {
            0
        };
        match spec.anchor {
            Anchor::Top => layer_surface.set_margin(edge_margin, 0, 0, left_margin),
            Anchor::Bottom => layer_surface.set_margin(0, 0, edge_margin, left_margin),
            Anchor::Center => layer_surface.set_margin(0, 0, 0, 0),
        }
        // Layer surface sizes are in surface-local (logical) pixels; zero asks
        // the compositor for the whole width, which is what the panel wants.
        let logical_width = if spec.width > 0.0 {
            spec.width.round().max(1.0) as u32
        } else {
            0
        };
        let logical_height = spec.height.round().max(1.0) as u32;
        layer_surface.set_size(logical_width, logical_height);
        // Flyouts with a text field (Start search, calendar quick-add,
        // assistant) must actually receive keys: Exclusive while open.
        // Preview popups ask for no keyboard so hovering never steals typing.
        let interactivity = match spec.kind {
            SurfaceKind::Flyout if spec.keyboard => {
                zwlr_layer_surface_v1::KeyboardInteractivity::Exclusive
            }
            SurfaceKind::Overlay => zwlr_layer_surface_v1::KeyboardInteractivity::Exclusive,
            SurfaceKind::Panel | SurfaceKind::Window => {
                zwlr_layer_surface_v1::KeyboardInteractivity::OnDemand
            }
            SurfaceKind::Flyout => zwlr_layer_surface_v1::KeyboardInteractivity::None,
        };
        layer_surface.set_keyboard_interactivity(interactivity);
        window.commit();

        let scale = self.state.scale;
        self.state.surfaces.insert(
            id,
            Surface {
                id,
                window,
                layer: layer_surface.clone(),
                kind: spec.kind,
                width: (logical_width as f32 * scale).round().max(1.0) as u32,
                height: (logical_height as f32 * scale).round().max(1.0) as u32,
                logical_width: logical_width.max(1),
                logical_height,
                configured: false,
                buffers: Vec::new(),
                current: 0,
            },
        );
        self.flush();
        Ok(SurfaceId(id))
    }

    fn destroy_surface(&mut self, id: SurfaceId) {
        if self.state.keyboard_surface == Some(id.0) {
            self.state.keyboard_surface = None;
        }
        if self.state.pointer_surface == Some(id.0) {
            self.state.pointer_surface = None;
        }
        if let Some(surface) = self.state.surfaces.remove(&id.0) {
            drop(surface.buffers);
            surface.layer.destroy();
            surface.window.destroy();
            self.flush();
        }
    }

    fn present(&mut self, id: SurfaceId, canvas: &Canvas) -> Result<(), String> {
        let scale = self.state.scale;
        let shm = self.state.shm.clone();
        let qh = self.queue.handle();
        let Some(surface) = self.state.surfaces.get_mut(&id.0) else {
            return Ok(());
        };
        if !surface.configured {
            return Ok(());
        }
        let width = canvas.pixmap().width();
        let height = canvas.pixmap().height();
        if width == 0 || height == 0 {
            return Ok(());
        }

        // (Re)build the buffer pool when the size changed.
        if surface.width != width || surface.height != height || surface.buffers.is_empty() {
            surface.width = width;
            surface.height = height;
            surface.buffers.clear();
            surface.current = 0;
            for _ in 0..2 {
                if let Some(buffer) = allocate_buffer(&shm, &qh, width, height) {
                    surface.buffers.push(buffer);
                }
            }
            if surface.buffers.is_empty() {
                return Err("cannot allocate a wl_shm buffer".into());
            }
        }

        let count = surface.buffers.len();
        let mut chosen = None;
        for offset in 0..count {
            let index = (surface.current + offset) % count;
            if !surface.buffers[index].busy {
                chosen = Some(index);
                break;
            }
        }
        let Some(index) = chosen else {
            // Both buffers are still in flight: drop this frame, the next one
            // will draw with fresh state.
            return Ok(());
        };

        {
            let buffer = &mut surface.buffers[index];
            buffer.write(canvas.data());
        }
        let data = &surface.buffers[index];
        surface.window.attach(Some(&data.buffer), 0, 0);
        surface.window.damage_buffer(0, 0, width as i32, height as i32);
        surface.window.set_buffer_scale(scale.max(1.0) as i32);
        surface.window.commit();
        surface.buffers[index].busy = true;
        surface.current = (index + 1) % count;
        self.flush();
        Ok(())
    }

    fn poll(&mut self, timeout: Duration) -> Result<Vec<PlatformEvent>, String> {
        self.flush();
        if self.state.events.is_empty() {
            // Sleep on the compositor socket for the caller's real timeout:
            // input wakes us immediately, and an idle panel does not redraw
            // twenty times a second just to check for events.
            use std::os::fd::AsRawFd;
            let fd = self.conn.backend().poll_fd().as_raw_fd();
            let mut descriptor = libc::pollfd {
                fd,
                events: libc::POLLIN,
                revents: 0,
            };
            let millis = timeout.as_millis().min(i32::MAX as u128) as i32;
            let ready = unsafe { libc::poll(&mut descriptor, 1, millis) };
            if ready < 0 {
                let err = std::io::Error::last_os_error();
                if err.kind() != std::io::ErrorKind::Interrupted {
                    return Err(format!("wayland poll: {err}"));
                }
            }
            if descriptor.revents & (libc::POLLERR | libc::POLLHUP) != 0 {
                self.state.events.push(PlatformEvent::Disconnected);
                return Ok(std::mem::take(&mut self.state.events));
            }
        }
        if let Some(guard) = self.conn.prepare_read() {
            match guard.read() {
                Ok(_) => {}
                Err(wayland_client::backend::WaylandError::Io(err))
                    if err.kind() == std::io::ErrorKind::WouldBlock => {}
                Err(_) => {
                    self.state.events.push(PlatformEvent::Disconnected);
                }
            }
        }
        self.flush();
        Ok(std::mem::take(&mut self.state.events))
    }

    fn idle(&mut self) -> Option<Duration> {
        // Without ext-idle-notify-v1 the compositor does not tell clients how
        // long the user has been away; the power daemon then stays out of the
        // way rather than guessing.
        None
    }

    fn windows(&mut self) -> Vec<WindowInfo> {
        // Listing windows needs zwlr_foreign_toplevel_management_v1, which is not
        // wired up yet: the panel shows pinned apps only on Wayland.
        Vec::new()
    }

    fn active_window(&mut self) -> Option<u64> {
        None
    }

    fn focus_window(&mut self, _window: u64) {}

    fn close_window(&mut self, _window: u64) {}

    fn thumbnail(&mut self, _window: u64, _width: u32, _height: u32) -> Option<Pixmap> {
        None
    }

    fn screen_size(&mut self) -> Option<(f32, f32)> {
        self.flush();
        self.state.output_size
    }
}

fn allocate_buffer(
    shm: &wl_shm::WlShm,
    qh: &QueueHandle<WlState>,
    width: u32,
    height: u32,
) -> Option<ShmBuffer> {
    let stride = width.checked_mul(4)?;
    let len = (stride as usize).checked_mul(height as usize)?;
    if len == 0 || len > 512 * 1024 * 1024 {
        return None;
    }
    let fd = unsafe { libc::memfd_create(b"vetro-shm\0".as_ptr() as *const libc::c_char, libc::MFD_CLOEXEC) };
    if fd < 0 {
        return None;
    }
    if unsafe { libc::ftruncate(fd, len as libc::off_t) } != 0 {
        unsafe { libc::close(fd) };
        return None;
    }
    let ptr = unsafe {
        libc::mmap(
            std::ptr::null_mut(),
            len,
            libc::PROT_READ | libc::PROT_WRITE,
            libc::MAP_SHARED,
            fd,
            0,
        )
    };
    if ptr == libc::MAP_FAILED {
        unsafe { libc::close(fd) };
        return None;
    }
    let file: OwnedFd = unsafe { OwnedFd::from_raw_fd(fd) };
    let pool = shm.create_pool(file.as_fd(), len as i32, qh, ());
    let buffer = pool.create_buffer(
        0,
        width as i32,
        height as i32,
        stride as i32,
        wl_shm::Format::Argb8888,
        qh,
        (),
    );
    pool.destroy();
    Some(ShmBuffer {
        buffer,
        ptr: ptr as *mut u8,
        len,
        width,
        height,
        busy: false,
        _file: file,
    })
}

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

// ---------------------------------------------------------------------------
// Protocol plumbing
// ---------------------------------------------------------------------------

/// Interfaces whose events the shell ignores.
macro_rules! ignore_events {
    ($($interface:ty),* $(,)?) => {
        $(
            impl Dispatch<$interface, ()> for WlState {
                fn event(
                    _state: &mut Self,
                    _proxy: &$interface,
                    _event: <$interface as Proxy>::Event,
                    _data: &(),
                    _conn: &Connection,
                    _qh: &QueueHandle<Self>,
                ) {
                }
            }
        )*
    };
}

ignore_events!(
    wl_compositor::WlCompositor,
    wl_surface::WlSurface,
    wl_shm::WlShm,
    wl_shm_pool::WlShmPool,
    wl_seat::WlSeat,
    zwlr_layer_shell_v1::ZwlrLayerShellV1,
);

impl Dispatch<wl_output::WlOutput, ()> for WlState {
    fn event(
        state: &mut Self,
        _proxy: &wl_output::WlOutput,
        event: wl_output::Event,
        _data: &(),
        _conn: &Connection,
        _qh: &QueueHandle<Self>,
    ) {
        if let wl_output::Event::Mode {
            flags,
            width,
            height,
            ..
        } = event
        {
            let current = matches!(
                flags,
                wayland_client::WEnum::Value(mode) if mode.contains(wl_output::Mode::Current)
            );
            if current && width > 0 && height > 0 {
                let size = (width as f32 / state.scale, height as f32 / state.scale);
                let bigger = state
                    .output_size
                    .map(|(w, h)| size.0 * size.1 > w * h)
                    .unwrap_or(true);
                if bigger {
                    state.output_size = Some(size);
                }
            }
        }
    }
}

impl Dispatch<wl_registry::WlRegistry, GlobalListContents> for WlState {
    fn event(
        _state: &mut Self,
        _proxy: &wl_registry::WlRegistry,
        _event: wl_registry::Event,
        _data: &GlobalListContents,
        _conn: &Connection,
        _qh: &QueueHandle<Self>,
    ) {
    }
}

impl Dispatch<wl_buffer::WlBuffer, ()> for WlState {
    fn event(
        state: &mut Self,
        proxy: &wl_buffer::WlBuffer,
        event: wl_buffer::Event,
        _data: &(),
        _conn: &Connection,
        _qh: &QueueHandle<Self>,
    ) {
        if let wl_buffer::Event::Release = event {
            for surface in state.surfaces.values_mut() {
                for buffer in surface.buffers.iter_mut() {
                    if buffer.buffer == *proxy {
                        buffer.busy = false;
                    }
                }
            }
        }
    }
}

impl Dispatch<zwlr_layer_surface_v1::ZwlrLayerSurfaceV1, u32> for WlState {
    fn event(
        state: &mut Self,
        proxy: &zwlr_layer_surface_v1::ZwlrLayerSurfaceV1,
        event: zwlr_layer_surface_v1::Event,
        data: &u32,
        _conn: &Connection,
        _qh: &QueueHandle<Self>,
    ) {
        match event {
            zwlr_layer_surface_v1::Event::Configure {
                serial,
                width,
                height,
            } => {
                proxy.ack_configure(serial);
                let scale = state.scale;
                if let Some(surface) = state.surfaces.get_mut(data) {
                    if width > 0 {
                        surface.logical_width = width;
                    }
                    if height > 0 {
                        surface.logical_height = height;
                    }
                    surface.width = (surface.logical_width as f32 * scale).round().max(1.0) as u32;
                    surface.height =
                        (surface.logical_height as f32 * scale).round().max(1.0) as u32;
                    surface.configured = true;
                    surface.buffers.clear();
                    state.events.push(PlatformEvent::Configure {
                        id: SurfaceId(*data),
                        width: surface.logical_width as f32,
                        height: surface.logical_height as f32,
                    });
                }
            }
            zwlr_layer_surface_v1::Event::Closed => {
                if state.keyboard_surface == Some(*data) {
                    state.keyboard_surface = None;
                }
                if state.pointer_surface == Some(*data) {
                    state.pointer_surface = None;
                }
                if let Some(surface) = state.surfaces.remove(data) {
                    drop(surface.buffers);
                    surface.layer.destroy();
                    surface.window.destroy();
                }
                state.events.push(PlatformEvent::CloseRequest {
                    id: SurfaceId(*data),
                });
            }
            _ => {}
        }
    }
}

impl Dispatch<wl_pointer::WlPointer, ()> for WlState {
    fn event(
        state: &mut Self,
        _proxy: &wl_pointer::WlPointer,
        event: wl_pointer::Event,
        _data: &(),
        _conn: &Connection,
        _qh: &QueueHandle<Self>,
    ) {
        match event {
            wl_pointer::Event::Enter {
                surface,
                surface_x,
                surface_y,
                ..
            } => {
                state.pointer_surface = state
                    .surfaces
                    .values()
                    .find(|entry| entry.window == surface)
                    .map(|entry| entry.id);
                state.pointer_position = (surface_x as f32, surface_y as f32);
                if let Some(id) = state.pointer_surface {
                    state.events.push(PlatformEvent::Pointer {
                        id: SurfaceId(id),
                        x: surface_x as f32,
                        y: surface_y as f32,
                    });
                }
            }
            wl_pointer::Event::Leave { .. } => {
                if let Some(id) = state.pointer_surface.take() {
                    state.events.push(PlatformEvent::Leave {
                        id: SurfaceId(id),
                    });
                }
            }
            wl_pointer::Event::Motion {
                surface_x,
                surface_y,
                ..
            } => {
                state.pointer_position = (surface_x as f32, surface_y as f32);
                if let Some(id) = state.pointer_surface {
                    state.events.push(PlatformEvent::Pointer {
                        id: SurfaceId(id),
                        x: surface_x as f32,
                        y: surface_y as f32,
                    });
                }
            }
            wl_pointer::Event::Button {
                button,
                state: button_state,
                ..
            } => {
                if let Some(id) = state.pointer_surface {
                    let pressed = matches!(button_state, wayland_client::WEnum::Value(wl_pointer::ButtonState::Pressed));
                    let (x, y) = state.pointer_position;
                    state.events.push(PlatformEvent::Button {
                        id: SurfaceId(id),
                        x,
                        y,
                        // evdev codes: BTN_LEFT 0x110, BTN_RIGHT 0x111,
                        // BTN_MIDDLE 0x112; X11 numbering is 1/3/2.
                        button: match button {
                            0x110 => 1,
                            0x112 => 2,
                            0x111 => 3,
                            other => (other.saturating_sub(0x110) as u8).saturating_add(1),
                        },
                        pressed,
                    });
                }
            }
            wl_pointer::Event::Axis { axis, value, .. } => {
                if value == 0.0 {
                    return;
                }
                if let (Some(id), wayland_client::WEnum::Value(wl_pointer::Axis::VerticalScroll)) =
                    (state.pointer_surface, axis)
                {
                    let (x, y) = state.pointer_position;
                    state.events.push(PlatformEvent::Scroll {
                        id: SurfaceId(id),
                        x,
                        y,
                        dy: if value > 0.0 { -1.0 } else { 1.0 },
                    });
                }
            }
            _ => {}
        }
    }
}

impl Dispatch<wl_keyboard::WlKeyboard, ()> for WlState {
    fn event(
        state: &mut Self,
        _proxy: &wl_keyboard::WlKeyboard,
        event: wl_keyboard::Event,
        _data: &(),
        _conn: &Connection,
        _qh: &QueueHandle<Self>,
    ) {
        match event {
            wl_keyboard::Event::Keymap { format, fd, size } => {
                let is_text = matches!(
                    format,
                    wayland_client::WEnum::Value(wl_keyboard::KeymapFormat::XkbV1)
                );
                if !is_text {
                    return;
                }
                use std::io::Read;
                let mut file = std::fs::File::from(fd);
                let mut bytes = vec![0u8; size.max(0) as usize];
                let text = if file.read_exact(&mut bytes).is_ok() {
                    String::from_utf8_lossy(&bytes).to_string()
                } else {
                    String::new()
                };
                if text.is_empty() {
                    return;
                }
                if let Some(mapper) = XkbMapper::from_keymap_string(&text) {
                    state.keymap = Some(mapper);
                }
            }
            wl_keyboard::Event::Enter { surface, .. } => {
                state.keyboard_surface = state
                    .surfaces
                    .values()
                    .find(|entry| entry.window == surface)
                    .map(|entry| entry.id);
                if let Some(id) = state.keyboard_surface {
                    state.events.push(PlatformEvent::Focus {
                        id: SurfaceId(id),
                        focused: true,
                    });
                }
            }
            wl_keyboard::Event::Leave { surface, .. } => {
                let left = state
                    .surfaces
                    .values()
                    .find(|entry| entry.window == surface)
                    .map(|entry| entry.id);
                if state.keyboard_surface == left {
                    state.keyboard_surface = None;
                }
                if let Some(id) = left {
                    state.events.push(PlatformEvent::Focus {
                        id: SurfaceId(id),
                        focused: false,
                    });
                }
            }
            wl_keyboard::Event::Key {
                key, state: key_state, ..
            } => {
                let pressed = matches!(
                    key_state,
                    wayland_client::WEnum::Value(wl_keyboard::KeyState::Pressed)
                );
                let key_press = match state.keymap.as_mut() {
                    Some(mapper) => mapper.handle(key, pressed),
                    None => return,
                };
                // Route to the surface the compositor gave keyboard focus;
                // before any Enter arrives, prefer the newest flyout, then a
                // window, then the panel (never an arbitrary HashMap entry).
                let id = state
                    .keyboard_surface
                    .filter(|id| state.surfaces.contains_key(id))
                    .or_else(|| {
                        [SurfaceKind::Flyout, SurfaceKind::Overlay, SurfaceKind::Window, SurfaceKind::Panel]
                            .iter()
                            .find_map(|kind| {
                                state
                                    .surfaces
                                    .values()
                                    .filter(|entry| entry.kind == *kind)
                                    .map(|entry| entry.id)
                                    .max()
                            })
                    });
                if let Some(id) = id {
                    state.events.push(PlatformEvent::Key {
                        id: SurfaceId(id),
                        key: key_press,
                    });
                }
            }
            _ => {}
        }
    }
}
