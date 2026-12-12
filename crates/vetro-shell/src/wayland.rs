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
use std::os::fd::{AsFd, FromRawFd, OwnedFd};
use std::time::Duration;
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
    fn write(&mut self, data: &[u8]) {
        let count = data.len().min(self.len);
        unsafe {
            std::ptr::copy_nonoverlapping(data.as_ptr(), self.ptr, count);
        }
    }
}

impl Drop for ShmBuffer {
    fn drop(&mut self) {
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
    pointer_position: (f32, f32),
    scale: f32,
    shm_format_ok: bool,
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
            pointer_position: (0.0, 0.0),
            scale: detect_scale(),
            shm_format_ok: false,
        };

        Ok(WaylandPlatform {
            conn,
            queue,
            state,
            next_id: 1,
        })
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
            SurfaceKind::Panel => "vetro-panel",
            SurfaceKind::Window => "vetro-window",
            SurfaceKind::Flyout => "vetro-flyout",
            SurfaceKind::Overlay => "vetro-overlay",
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
            Anchor::Center => zwlr_layer_surface_v1::Anchor::Bottom,
        };
        if spec.kind == SurfaceKind::Panel {
            anchor |= zwlr_layer_surface_v1::Anchor::Left | zwlr_layer_surface_v1::Anchor::Right;
        } else if spec.offset_x == 0.0 {
            // Centred flyouts: a lone Bottom anchor lets the compositor centre it.
        } else {
            anchor |= zwlr_layer_surface_v1::Anchor::Left;
        }
        layer_surface.set_anchor(anchor);
        if spec.kind == SurfaceKind::Panel && spec.exclusive > 0.0 {
            layer_surface.set_exclusive_zone(spec.exclusive.round() as i32);
        }
        if spec.margin_bottom != 0.0 {
            layer_surface.set_margin(0, 0, spec.margin_bottom.round() as i32, 0);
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
        if spec.kind == SurfaceKind::Panel || spec.kind == SurfaceKind::Window {
            layer_surface.set_keyboard_interactivity(
                zwlr_layer_surface_v1::KeyboardInteractivity::OnDemand,
            );
        }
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
        if let Some(surface) = self.state.surfaces.remove(&id.0) {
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
        // Let the compositor answer, then read what arrived. `read` returns
        // WouldBlock when the socket is empty, which is the exit condition; this
        // avoids depending on a pollable file descriptor from the backend.
        std::thread::sleep(timeout.min(Duration::from_millis(50)));
        if let Some(guard) = self.conn.prepare_read() {
            let _ = guard.read();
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
        None
    }
}

fn allocate_buffer(
    shm: &wl_shm::WlShm,
    qh: &QueueHandle<WlState>,
    width: u32,
    height: u32,
) -> Option<ShmBuffer> {
    let stride = width * 4;
    let len = (stride as usize) * (height as usize);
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
    wl_output::WlOutput,
    zwlr_layer_shell_v1::ZwlrLayerShellV1,
);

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
                        x: surface_x as f32 / state.scale,
                        y: surface_y as f32 / state.scale,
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
                        x: surface_x as f32 / state.scale,
                        y: surface_y as f32 / state.scale,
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
                        x: x / state.scale,
                        y: y / state.scale,
                        button: (button.saturating_sub(0x110)) as u8 + 1,
                        pressed,
                    });
                }
            }
            wl_pointer::Event::Axis { axis, value, .. } => {
                if let (Some(id), wayland_client::WEnum::Value(wl_pointer::Axis::VerticalScroll)) =
                    (state.pointer_surface, axis)
                {
                    let (x, y) = state.pointer_position;
                    state.events.push(PlatformEvent::Scroll {
                        id: SurfaceId(id),
                        x: x / state.scale,
                        y: y / state.scale,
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
                let id = state
                    .surfaces
                    .values()
                    .find(|entry| matches!(entry.kind, SurfaceKind::Panel | SurfaceKind::Window))
                    .map(|entry| entry.id);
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

use std::os::unix::io::AsRawFd;
