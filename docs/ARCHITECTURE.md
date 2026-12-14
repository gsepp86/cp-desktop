# Architecture

CP-Desktop (the crates still carry the old Vetro name) is four crates with a
strict direction of dependencies:

```
vetro-core ──► vetro-calendar ──► vetro-ui ──► vetro-shell
   │                                   ▲             │
   └───────────────────────────────────┘             │
                                                     ▼
                                            Wayland / X11
```

The build is green: `cargo check --workspace --all-targets` and
`cargo test --workspace` both pass on the CI image (Ubuntu, `libxkbcommon`,
`libwayland`, `libxcb`).

* **vetro-core** — `config.toml` (serde), design tokens (`theme.rs`), the XDG
  application catalog (`apps.rs`), the gesture recogniser (`gesture.rs`), the
  power ladder (`power.rs`), bilingual strings (`i18n.rs`) and the IPC vocabulary
  (`ipc.rs`). No display code, no `unsafe`.
* **vetro-calendar** — the event store with its day index, recurrence rules, the
  natural-language parser and the alarm heap.
* **vetro-ui** — immediate-mode drawing. `canvas.rs` wraps tiny-skia and fontdue;
  everything else is a function from state to pixels plus a list of hit regions.
  Nothing in here knows about Wayland or X11, so every surface can be rendered
  offscreen and tested.
* **vetro-shell** — `platform.rs` defines the only trait the shell uses;
  `x11.rs` and `wayland.rs` implement it; `app.rs` is the loop; `bin/` holds
  the seven binaries: `cpdesktop-panel`, `cpdesktop-settings`,
  `cpdesktop-calendar`, `cpdesktop-screensaver`, `cpdesktop-powerd`,
  `cpdesktop-store` and `cpdesktop-setup`.

## The frame

```
update()   clock, window list, idle/power, alarms, file watching, IPC
render()   for each surface: begin_frame → draw → end_frame → present
poll(t)    events, where t is 16 ms while something animates, else 200 ms
```

`Ui::begin_frame` resolves the hover from the previous frame's hit regions, moves
the hover animations and clears the hit list; `draw` re-registers them. Clicks are
resolved by press and release landing on the same region, which is what makes a
drag off a button cancel it.

## Surfaces

| Kind | Wayland | X11 |
|---|---|---|
| `Panel` | layer-shell, top layer, exclusive zone | `_NET_WM_WINDOW_TYPE_DOCK`, struts |
| `Flyout` | layer-shell overlay, anchor bottom | override-redirect popup, positioned by us |
| `Window` | layer-shell top layer (no `xdg-shell`) | normal window, WM decorated |
| `Overlay` | layer-shell overlay, fullscreen | override-redirect, fullscreen |

Sizes travel in logical pixels; the backends multiply by their scale. A Wayland
panel asks for width 0 and learns its real width from the configure event.

## Coordinate and colour spaces

`Canvas` takes logical pixels and multiplies by `scale` internally; its pixmap is
physical. tiny-skia stores premultiplied RGBA, which is what `wl_shm`
`Argb8888` wants on little-endian machines; the X11 backend converts to BGRX and
splits the upload into bands so a wide bar fits in one `PutImage` chain.

On platforms without per-surface alpha (`Platform::opaque`), the shell calls
`Canvas::flatten` before presenting.

## Gestures

`GestureRecognizer` takes `TouchSample`s and emits `GestureEvent`s once per
sequence: a swipe fires when the distance and velocity thresholds are crossed,
and a tap is a sequence that ended with under 12 px of travel and at least three
fingers. `action_for` maps the event and its finger count to a configurable
action. The mapping is unit tested against the Windows 11 behaviour.

Because X11 drivers consume trackpad gestures and Wayland only delivers them to
the compositor, the shell also accepts them over IPC (`Command::Gesture`), so a
small libinput bridge or a compositor plugin can drive the same engine.
