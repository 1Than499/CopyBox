use std::collections::HashMap;
use std::ffi::CString;
use std::io::Write;
use std::os::fd::{AsFd, AsRawFd, FromRawFd, OwnedFd};
use std::ptr;
use std::sync::{mpsc, Arc};
use std::time::{Duration, Instant};

use copybox_core::database::DatabaseService;
use copybox_core::settings::SettingsManager;
use copybox_linux::input_hooks::evdev_code_to_vk_and_char;
use copybox_linux::single_instance::IpcCommand;
use copybox_linux::util::{format_uri_list, parse_uri_list, ExternalDragPayload, ResizeEdge};
use wayland_client::protocol::{
    wl_buffer, wl_compositor, wl_data_device, wl_data_device_manager, wl_data_offer,
    wl_data_source, wl_keyboard, wl_output, wl_pointer, wl_registry, wl_seat, wl_shm, wl_shm_pool,
    wl_surface,
};
use wayland_client::{delegate_noop, event_created_child, Connection, Dispatch, Proxy, QueueHandle, WEnum};
use wayland_protocols::xdg::shell::client::{xdg_surface, xdg_toplevel, xdg_wm_base};
use wayland_protocols::wp::text_input::zv3::client::{
    zwp_text_input_manager_v3, zwp_text_input_v3,
};
use wayland_protocols_wlr::layer_shell::v1::client::{zwlr_layer_shell_v1, zwlr_layer_surface_v1};

use crate::gfx::{SkiaSurface, ThumbCache};
use crate::linux_host::driver::{HostDirective, LinuxAppDriver, LinuxClipboardMode};
use crate::linux_host::subwindows::{self, QueueHudSpec, SubWindowCommand};

fn create_shm_fd(size: usize) -> Result<OwnedFd, String> {
    let name = CString::new("copybox-wl-shm").map_err(|e| e.to_string())?;
    let raw_fd = unsafe { libc::syscall(libc::SYS_memfd_create, name.as_ptr(), 0u32) as i32 };
    let fd = if raw_fd >= 0 {
        unsafe { OwnedFd::from_raw_fd(raw_fd) }
    } else {
        let dir = std::env::var("XDG_RUNTIME_DIR").unwrap_or_else(|_| "/tmp".to_string());
        let path = format!("{dir}/copybox-shm-{}", std::process::id());
        let c_path = CString::new(path).map_err(|e| e.to_string())?;
        let f = unsafe { libc::open(c_path.as_ptr(), libc::O_RDWR | libc::O_CREAT | libc::O_EXCL, 0o600) };
        if f < 0 {
            return Err("Failed to create Wayland shm backing file".to_string());
        }
        unsafe {
            libc::unlink(c_path.as_ptr());
            OwnedFd::from_raw_fd(f)
        }
    };
    let rc = unsafe { libc::ftruncate(std::os::fd::AsRawFd::as_raw_fd(&fd), size as libc::off_t) };
    if rc != 0 {
        return Err("ftruncate failed for Wayland shm buffer".to_string());
    }
    Ok(fd)
}

struct ShmBuffer {
    id: u64,
    fd: OwnedFd,
    map_ptr: *mut u8,
    size: usize,
    width: u32,
    height: u32,
    pool: wl_shm_pool::WlShmPool,
    buffer: wl_buffer::WlBuffer,
}

impl ShmBuffer {
    fn new(
        id: u64,
        shm: &wl_shm::WlShm,
        qh: &QueueHandle<WaylandState>,
        width: u32,
        height: u32,
    ) -> Result<Self, String> {
        let w = width.max(1);
        let h = height.max(1);
        let stride = (w * 4) as i32;
        let size = (w as usize) * (h as usize) * 4;
        let fd = create_shm_fd(size)?;
        let map_ptr = unsafe {
            libc::mmap(
                ptr::null_mut(),
                size,
                libc::PROT_READ | libc::PROT_WRITE,
                libc::MAP_SHARED,
                fd.as_raw_fd(),
                0,
            )
        };
        if map_ptr == libc::MAP_FAILED {
            return Err("mmap failed for Wayland shm buffer".to_string());
        }
        let pool = shm.create_pool(fd.as_fd(), size as i32, qh, ());
        let buffer = pool.create_buffer(
            0,
            w as i32,
            h as i32,
            stride,
            wl_shm::Format::Argb8888,
            qh,
            id,
        );
        Ok(Self {
            id,
            fd,
            map_ptr: map_ptr as *mut u8,
            size,
            width: w,
            height: h,
            pool,
            buffer,
        })
    }

    fn as_mut_slice(&mut self) -> &mut [u8] {
        unsafe { std::slice::from_raw_parts_mut(self.map_ptr, self.size) }
    }
}

impl Drop for ShmBuffer {
    fn drop(&mut self) {
        self.buffer.destroy();
        self.pool.destroy();
        unsafe {
            let _ = libc::munmap(self.map_ptr as *mut libc::c_void, self.size);
        }
        let _ = &self.fd;
    }
}

fn read_fd_with_timeout(fd: OwnedFd, max_bytes: usize, timeout_ms: i32) -> Vec<u8> {
    let raw = fd.as_raw_fd();
    unsafe {
        let flags = libc::fcntl(raw, libc::F_GETFL);
        if flags >= 0 {
            let _ = libc::fcntl(raw, libc::F_SETFL, flags | libc::O_NONBLOCK);
        }
    }
    let deadline = Instant::now() + Duration::from_millis(timeout_ms.max(100) as u64);
    let mut out = Vec::new();
    let mut tmp = [0u8; 8192];
    loop {
        if out.len() >= max_bytes {
            break;
        }
        let rem = deadline.saturating_duration_since(Instant::now());
        if rem.is_zero() {
            break;
        }
        let mut pfd = libc::pollfd {
            fd: raw,
            events: libc::POLLIN,
            revents: 0,
        };
        let rc = unsafe { libc::poll(&mut pfd, 1, rem.as_millis().min(200) as i32) };
        if rc < 0 {
            let err = std::io::Error::last_os_error();
            if err.kind() == std::io::ErrorKind::Interrupted {
                continue;
            }
            break;
        }
        if rc == 0 {
            continue;
        }
        let n = unsafe {
            libc::read(
                raw,
                tmp.as_mut_ptr() as *mut libc::c_void,
                tmp.len().min(max_bytes - out.len()),
            )
        };
        if n > 0 {
            out.extend_from_slice(&tmp[..n as usize]);
        } else if n == 0 {
            break;
        } else {
            let err = std::io::Error::last_os_error();
            if matches!(
                err.kind(),
                std::io::ErrorKind::WouldBlock | std::io::ErrorKind::Interrupted
            ) {
                continue;
            }
            break;
        }
    }
    out
}

enum WaylandShell {
    Layer(zwlr_layer_surface_v1::ZwlrLayerSurfaceV1),
    Xdg(xdg_surface::XdgSurface, xdg_toplevel::XdgToplevel),
}

impl WaylandShell {
    fn destroy(self) {
        match self {
            Self::Layer(ls) => ls.destroy(),
            Self::Xdg(xs, tl) => {
                tl.destroy();
                xs.destroy();
            }
        }
    }
}

fn configure_layer_geometry(
    layer_surface: &zwlr_layer_surface_v1::ZwlrLayerSurfaceV1,
    driver: &LinuxAppDriver,
) -> (u32, u32) {
    let s = &driver.state.settings_mgr.settings;
    let is_top = s.is_sidebar_top_dock();
    let is_left = s.dock_edge.eq_ignore_ascii_case("Left");

    if is_top {
        let w = 920u32;
        let h = 320u32;
        layer_surface.set_anchor(zwlr_layer_surface_v1::Anchor::Top);
        layer_surface.set_size(w, h);
        layer_surface.set_margin(8, 0, 0, 0);
        (w, h)
    } else {
        let w = if s.uses_minimal_layout() {
            340u32
        } else {
            s.sidebar_width_dip.clamp(280, 560) as u32
        };
        let anchor = if is_left {
            zwlr_layer_surface_v1::Anchor::Left
                | zwlr_layer_surface_v1::Anchor::Top
                | zwlr_layer_surface_v1::Anchor::Bottom
        } else {
            zwlr_layer_surface_v1::Anchor::Right
                | zwlr_layer_surface_v1::Anchor::Top
                | zwlr_layer_surface_v1::Anchor::Bottom
        };
        layer_surface.set_anchor(anchor);
        layer_surface.set_size(w, 0);
        layer_surface.set_margin(12, 8, 12, 8);
        (w, 720)
    }
}

struct WaylandHudOverlay {
    surface: wl_surface::WlSurface,
    layer_surface: zwlr_layer_surface_v1::ZwlrLayerSurfaceV1,
    shm_slots: [Option<ShmBuffer>; 2],
    spec: QueueHudSpec,
    expires_at: Option<Instant>,
    configured: bool,
    drawn: bool,
}

impl WaylandHudOverlay {
    fn destroy(mut self) {
        self.shm_slots = [None, None];
        self.layer_surface.destroy();
        self.surface.destroy();
    }
}

fn map_resize_edge_to_xdg(edge: ResizeEdge) -> xdg_toplevel::ResizeEdge {
    match edge {
        ResizeEdge::Top => xdg_toplevel::ResizeEdge::Top,
        ResizeEdge::Bottom => xdg_toplevel::ResizeEdge::Bottom,
        ResizeEdge::Left => xdg_toplevel::ResizeEdge::Left,
        ResizeEdge::Right => xdg_toplevel::ResizeEdge::Right,
        ResizeEdge::TopLeft => xdg_toplevel::ResizeEdge::TopLeft,
        ResizeEdge::TopRight => xdg_toplevel::ResizeEdge::TopRight,
        ResizeEdge::BottomLeft => xdg_toplevel::ResizeEdge::BottomLeft,
        ResizeEdge::BottomRight => xdg_toplevel::ResizeEdge::BottomRight,
    }
}

fn pick_preferred_drop_mime(mimes: &[String]) -> Option<&str> {
    for cand in [
        "text/uri-list",
        "image/png",
        "text/plain;charset=utf-8",
        "UTF8_STRING",
    ] {
        if let Some(m) = mimes.iter().find(|s| s.as_str() == cand) {
            return Some(m.as_str());
        }
    }
    None
}

struct WaylandState {
    compositor: Option<wl_compositor::WlCompositor>,
    shm: Option<wl_shm::WlShm>,
    wm_base: Option<xdg_wm_base::XdgWmBase>,
    layer_shell: Option<zwlr_layer_shell_v1::ZwlrLayerShellV1>,
    text_input_mgr: Option<zwp_text_input_manager_v3::ZwpTextInputManagerV3>,
    text_input: Option<zwp_text_input_v3::ZwpTextInputV3>,
    data_device_mgr: Option<wl_data_device_manager::WlDataDeviceManager>,
    data_device: Option<wl_data_device::WlDataDevice>,
    last_pointer_press_serial: u32,
    active_drag_sources: HashMap<u64, ExternalDragPayload>,
    next_drag_id: u64,
    offer_mimes: HashMap<wayland_client::backend::ObjectId, Vec<String>>,
    active_drop_offer: Option<(wl_data_offer::WlDataOffer, String)>,
    pending_drop_offers: HashMap<u64, wl_data_offer::WlDataOffer>,
    next_drop_id: u64,
    drop_tx: mpsc::Sender<(u64, Option<ExternalDragPayload>)>,
    drop_rx: mpsc::Receiver<(u64, Option<ExternalDragPayload>)>,
    buf_released: HashMap<u64, bool>,
    next_buf_id: u64,
    hud_overlay: Option<WaylandHudOverlay>,
    output_scales: HashMap<u32, i32>,
    preferred_scale: Option<i32>,
    buffer_scale: i32,
    ime_pending_commit: Option<String>,
    ime_enabled: bool,
    seat: Option<wl_seat::WlSeat>,
    pointer: Option<wl_pointer::WlPointer>,
    keyboard: Option<wl_keyboard::WlKeyboard>,
    configured: bool,
    closed: bool,
    width: u32,
    height: u32,
    pointer_x: f32,
    pointer_y: f32,
    mod_ctrl: bool,
    mod_alt: bool,
    mod_shift: bool,
    mod_super: bool,
    mod_caps: bool,
    pending_dir: HostDirective,
    driver: LinuxAppDriver,
}

delegate_noop!(WaylandState: ignore wl_compositor::WlCompositor);
delegate_noop!(WaylandState: ignore wl_shm::WlShm);
delegate_noop!(WaylandState: ignore wl_shm_pool::WlShmPool);
delegate_noop!(WaylandState: ignore zwlr_layer_shell_v1::ZwlrLayerShellV1);
delegate_noop!(WaylandState: ignore zwp_text_input_manager_v3::ZwpTextInputManagerV3);
delegate_noop!(WaylandState: ignore wl_data_device_manager::WlDataDeviceManager);

impl WaylandState {
    #[inline]
    fn surface_to_dip(&self, surface_coord: f64) -> f32 {
        let eff = self.driver.effective_scale().max(0.75);
        (surface_coord as f32) * (self.buffer_scale.max(1) as f32) / eff
    }

    fn recompute_scale(&mut self) {
        let next = self
            .preferred_scale
            .or_else(|| self.output_scales.values().copied().max())
            .unwrap_or(1)
            .clamp(1, 3);
        if next != self.buffer_scale {
            self.buffer_scale = next;
            self.driver.monitor_dpi_scale = next as f32;
            self.driver.dirty = true;
            if let Some(ref mut hud) = self.hud_overlay {
                hud.drawn = false;
            }
        }
    }
}

impl Dispatch<wl_buffer::WlBuffer, u64> for WaylandState {
    fn event(
        state: &mut Self,
        _: &wl_buffer::WlBuffer,
        event: wl_buffer::Event,
        id: &u64,
        _: &Connection,
        _: &QueueHandle<Self>,
    ) {
        if let wl_buffer::Event::Release = event {
            state.buf_released.insert(*id, true);
        }
    }
}

impl Dispatch<wl_surface::WlSurface, ()> for WaylandState {
    fn event(
        state: &mut Self,
        _: &wl_surface::WlSurface,
        event: wl_surface::Event,
        _: &(),
        _: &Connection,
        _: &QueueHandle<Self>,
    ) {
        if let wl_surface::Event::PreferredBufferScale { factor } = event {
            state.preferred_scale = Some(factor.clamp(1, 3));
            state.recompute_scale();
        }
    }
}

impl Dispatch<wl_output::WlOutput, u32> for WaylandState {
    fn event(
        state: &mut Self,
        _: &wl_output::WlOutput,
        event: wl_output::Event,
        global_name: &u32,
        _: &Connection,
        _: &QueueHandle<Self>,
    ) {
        if let wl_output::Event::Scale { factor } = event {
            state.output_scales.insert(*global_name, factor.clamp(1, 3));
            state.recompute_scale();
        }
    }
}

impl Dispatch<wl_data_offer::WlDataOffer, ()> for WaylandState {
    fn event(
        state: &mut Self,
        offer: &wl_data_offer::WlDataOffer,
        event: wl_data_offer::Event,
        _: &(),
        _: &Connection,
        _: &QueueHandle<Self>,
    ) {
        if let wl_data_offer::Event::Offer { mime_type } = event {
            state
                .offer_mimes
                .entry(offer.id())
                .or_default()
                .push(mime_type);
        }
    }
}

impl Dispatch<wl_data_device::WlDataDevice, ()> for WaylandState {
    event_created_child!(WaylandState, wl_data_device::WlDataDevice, [
        wl_data_device::EVT_DATA_OFFER_OPCODE => (wl_data_offer::WlDataOffer, ()),
    ]);

    fn event(
        state: &mut Self,
        _: &wl_data_device::WlDataDevice,
        event: wl_data_device::Event,
        _: &(),
        _: &Connection,
        _: &QueueHandle<Self>,
    ) {
        match event {
            wl_data_device::Event::Selection { id } => {
                // Destroy selection offers immediately so `offer_mimes` never leaks.
                if let Some(offer) = id {
                    state.offer_mimes.remove(&offer.id());
                    offer.destroy();
                }
            }
            wl_data_device::Event::Enter {
                serial,
                id: Some(offer),
                ..
            } => {
                if let Some((old, _)) = state.active_drop_offer.take() {
                    state.offer_mimes.remove(&old.id());
                    old.destroy();
                }
                let best = state
                    .offer_mimes
                    .get(&offer.id())
                    .and_then(|m| pick_preferred_drop_mime(m))
                    .map(|s| s.to_string());
                if let Some(ref mime) = best {
                    offer.accept(serial, Some(mime.clone()));
                    offer.set_actions(
                        wl_data_device_manager::DndAction::Copy,
                        wl_data_device_manager::DndAction::Copy,
                    );
                    state.active_drop_offer = Some((offer, mime.clone()));
                } else {
                    offer.accept(serial, None);
                    state.offer_mimes.remove(&offer.id());
                    offer.destroy();
                }
            }
            wl_data_device::Event::Leave => {
                if let Some((offer, _)) = state.active_drop_offer.take() {
                    state.offer_mimes.remove(&offer.id());
                    offer.destroy();
                }
            }
            wl_data_device::Event::Drop => {
                if let Some((offer, mime)) = state.active_drop_offer.take() {
                    state.offer_mimes.remove(&offer.id());
                    let mut fds = [0i32; 2];
                    if unsafe { libc::pipe2(fds.as_mut_ptr(), libc::O_CLOEXEC) } == 0 {
                        let read_fd = unsafe { OwnedFd::from_raw_fd(fds[0]) };
                        let write_fd = unsafe { OwnedFd::from_raw_fd(fds[1]) };
                        let drop_id = state.next_drop_id;
                        state.next_drop_id = state.next_drop_id.wrapping_add(1).max(1);
                        offer.receive(mime.clone(), write_fd.as_fd());
                        drop(write_fd);
                        // Keep offer alive until the reader thread finishes; then call finish()+destroy().
                        state.pending_drop_offers.insert(drop_id, offer);
                        let tx = state.drop_tx.clone();
                        let _ = std::thread::Builder::new()
                            .name("copybox-wl-drop-recv".to_string())
                            .spawn(move || {
                                let max_bytes = if mime == "image/png" {
                                    32 * 1024 * 1024
                                } else {
                                    8 * 1024 * 1024
                                };
                                let buf = read_fd_with_timeout(read_fd, max_bytes, 3000);
                                let payload = if buf.is_empty() {
                                    None
                                } else if mime == "text/uri-list" {
                                    let paths = parse_uri_list(&String::from_utf8_lossy(&buf));
                                    (!paths.is_empty()).then_some(ExternalDragPayload {
                                        uri_paths: paths,
                                        ..Default::default()
                                    })
                                } else if mime == "image/png" {
                                    Some(ExternalDragPayload {
                                        image_png: Some(buf),
                                        ..Default::default()
                                    })
                                } else {
                                    let txt = String::from_utf8_lossy(&buf)
                                        .trim_end_matches('\0')
                                        .to_string();
                                    (!txt.is_empty()).then_some(ExternalDragPayload {
                                        text: Some(txt),
                                        ..Default::default()
                                    })
                                };
                                let _ = tx.send((drop_id, payload));
                            });
                    } else {
                        offer.destroy();
                    }
                }
            }
            _ => {}
        }
    }
}

impl Dispatch<wl_data_source::WlDataSource, u64> for WaylandState {
    fn event(
        state: &mut Self,
        source: &wl_data_source::WlDataSource,
        event: wl_data_source::Event,
        id: &u64,
        _: &Connection,
        _: &QueueHandle<Self>,
    ) {
        match event {
            wl_data_source::Event::Send { mime_type, fd } => {
                let bytes = state.active_drag_sources.get(id).and_then(|p| {
                    if mime_type == "text/uri-list" && !p.uri_paths.is_empty() {
                        Some(format_uri_list(&p.uri_paths).into_bytes())
                    } else if mime_type == "image/png" {
                        p.image_png.clone()
                    } else if mime_type == "text/plain;charset=utf-8"
                        || mime_type == "UTF8_STRING"
                    {
                        p.text.as_ref().map(|t| t.as_bytes().to_vec())
                    } else {
                        None
                    }
                });
                let mut file = std::fs::File::from(fd);
                if let Some(buf) = bytes {
                    let _ = std::thread::Builder::new()
                        .name("copybox-wl-dnd-send".to_string())
                        .spawn(move || {
                            let _ = file.write_all(&buf);
                        });
                }
            }
            wl_data_source::Event::DndFinished | wl_data_source::Event::Cancelled => {
                state.active_drag_sources.remove(id);
                source.destroy();
            }
            _ => {}
        }
    }
}

impl Dispatch<wl_registry::WlRegistry, ()> for WaylandState {
    fn event(
        state: &mut Self,
        registry: &wl_registry::WlRegistry,
        event: wl_registry::Event,
        _: &(),
        _: &Connection,
        qh: &QueueHandle<Self>,
    ) {
        match event {
            wl_registry::Event::Global {
                name,
                interface,
                version,
            } => match interface.as_str() {
                "wl_compositor" => {
                    state.compositor = Some(
                        registry.bind::<wl_compositor::WlCompositor, _, _>(
                            name,
                            version.min(6),
                            qh,
                            (),
                        ),
                    );
                }
                "wl_output" => {
                    let _ = registry.bind::<wl_output::WlOutput, _, _>(
                        name,
                        version.min(4),
                        qh,
                        name,
                    );
                }
                "wl_shm" => {
                    state.shm =
                        Some(registry.bind::<wl_shm::WlShm, _, _>(name, version.min(1), qh, ()));
                }
                "xdg_wm_base" => {
                    state.wm_base = Some(
                        registry.bind::<xdg_wm_base::XdgWmBase, _, _>(
                            name,
                            version.min(3),
                            qh,
                            (),
                        ),
                    );
                }
                "zwlr_layer_shell_v1" => {
                    state.layer_shell = Some(
                        registry.bind::<zwlr_layer_shell_v1::ZwlrLayerShellV1, _, _>(
                            name,
                            version.min(4),
                            qh,
                            (),
                        ),
                    );
                }
                "zwp_text_input_manager_v3" => {
                    state.text_input_mgr = Some(
                        registry.bind::<zwp_text_input_manager_v3::ZwpTextInputManagerV3, _, _>(
                            name,
                            version.min(1),
                            qh,
                            (),
                        ),
                    );
                }
                "wl_data_device_manager" => {
                    state.data_device_mgr = Some(
                        registry.bind::<wl_data_device_manager::WlDataDeviceManager, _, _>(
                            name,
                            version.min(3),
                            qh,
                            (),
                        ),
                    );
                }
                "wl_seat" => {
                    if state.seat.is_none() {
                        state.seat = Some(registry.bind::<wl_seat::WlSeat, _, _>(
                            name,
                            version.min(5),
                            qh,
                            (),
                        ));
                    }
                }
                _ => {}
            },
            wl_registry::Event::GlobalRemove { name } => {
                if state.output_scales.remove(&name).is_some() {
                    state.recompute_scale();
                }
            }
            _ => {}
        }
    }
}

impl Dispatch<xdg_wm_base::XdgWmBase, ()> for WaylandState {
    fn event(
        _: &mut Self,
        wm_base: &xdg_wm_base::XdgWmBase,
        event: xdg_wm_base::Event,
        _: &(),
        _: &Connection,
        _: &QueueHandle<Self>,
    ) {
        if let xdg_wm_base::Event::Ping { serial } = event {
            wm_base.pong(serial);
        }
    }
}

impl Dispatch<xdg_surface::XdgSurface, ()> for WaylandState {
    fn event(
        state: &mut Self,
        xdg_surface: &xdg_surface::XdgSurface,
        event: xdg_surface::Event,
        _: &(),
        _: &Connection,
        _: &QueueHandle<Self>,
    ) {
        if let xdg_surface::Event::Configure { serial } = event {
            xdg_surface.ack_configure(serial);
            state.configured = true;
            state.driver.dirty = true;
        }
    }
}

impl Dispatch<xdg_toplevel::XdgToplevel, ()> for WaylandState {
    fn event(
        state: &mut Self,
        _: &xdg_toplevel::XdgToplevel,
        event: xdg_toplevel::Event,
        _: &(),
        _: &Connection,
        _: &QueueHandle<Self>,
    ) {
        match event {
            xdg_toplevel::Event::Configure { width, height, .. } => {
                if width > 0 && height > 0 {
                    state.width = width as u32;
                    state.height = height as u32;
                    let s = state.buffer_scale.max(1) as u32;
                    state.driver.on_window_resized_px(state.width * s, state.height * s);
                    state.driver.dirty = true;
                }
            }
            xdg_toplevel::Event::Close => {
                state.closed = true;
            }
            _ => {}
        }
    }
}

impl Dispatch<zwlr_layer_surface_v1::ZwlrLayerSurfaceV1, bool> for WaylandState {
    fn event(
        state: &mut Self,
        layer_surface: &zwlr_layer_surface_v1::ZwlrLayerSurfaceV1,
        event: zwlr_layer_surface_v1::Event,
        is_hud: &bool,
        _: &Connection,
        _: &QueueHandle<Self>,
    ) {
        match event {
            zwlr_layer_surface_v1::Event::Configure {
                serial,
                width,
                height,
            } => {
                layer_surface.ack_configure(serial);
                if *is_hud {
                    if let Some(ref mut hud) = state.hud_overlay {
                        hud.configured = true;
                        hud.drawn = false;
                    }
                    return;
                }
                if width > 0 {
                    state.width = width;
                }
                if height > 0 {
                    state.height = height;
                }
                state.configured = true;
                state.driver.dirty = true;
            }
            zwlr_layer_surface_v1::Event::Closed => {
                if *is_hud {
                    if let Some(hud) = state.hud_overlay.take() {
                        hud.destroy();
                    }
                } else {
                    state.closed = true;
                }
            }
            _ => {}
        }
    }
}

impl Dispatch<zwp_text_input_v3::ZwpTextInputV3, ()> for WaylandState {
    fn event(
        state: &mut Self,
        _: &zwp_text_input_v3::ZwpTextInputV3,
        event: zwp_text_input_v3::Event,
        _: &(),
        _: &Connection,
        _: &QueueHandle<Self>,
    ) {
        match event {
            zwp_text_input_v3::Event::CommitString { text } => {
                state.ime_pending_commit = text;
            }
            zwp_text_input_v3::Event::Done { .. } => {
                if let Some(txt) = state.ime_pending_commit.take() {
                    if !txt.is_empty() {
                        let d = state.driver.on_commit_text(&txt);
                        state.pending_dir.merge(d);
                    }
                }
            }
            zwp_text_input_v3::Event::Leave { .. } => {
                state.ime_pending_commit = None;
            }
            _ => {}
        }
    }
}

impl Dispatch<wl_seat::WlSeat, ()> for WaylandState {
    fn event(
        state: &mut Self,
        seat: &wl_seat::WlSeat,
        event: wl_seat::Event,
        _: &(),
        _: &Connection,
        qh: &QueueHandle<Self>,
    ) {
        if let wl_seat::Event::Capabilities {
            capabilities: WEnum::Value(caps),
        } = event
        {
            if caps.contains(wl_seat::Capability::Pointer) {
                if state.pointer.is_none() {
                    state.pointer = Some(seat.get_pointer(qh, ()));
                }
            } else if let Some(ptr) = state.pointer.take() {
                ptr.release();
            }
            if caps.contains(wl_seat::Capability::Keyboard) {
                if state.keyboard.is_none() {
                    state.keyboard = Some(seat.get_keyboard(qh, ()));
                }
            } else if let Some(kb) = state.keyboard.take() {
                kb.release();
            }
        }
    }
}

impl Dispatch<wl_pointer::WlPointer, ()> for WaylandState {
    fn event(
        state: &mut Self,
        _: &wl_pointer::WlPointer,
        event: wl_pointer::Event,
        _: &(),
        _: &Connection,
        _: &QueueHandle<Self>,
    ) {
        match event {
            wl_pointer::Event::Enter {
                surface_x,
                surface_y,
                ..
            } => {
                state.pointer_x = surface_x as f32;
                state.pointer_y = surface_y as f32;
                let dx = state.surface_to_dip(surface_x);
                let dy = state.surface_to_dip(surface_y);
                let d = state.driver.on_mouse_move(dx, dy);
                state.pending_dir.merge(d);
            }
            wl_pointer::Event::Motion {
                surface_x,
                surface_y,
                ..
            } => {
                state.pointer_x = surface_x as f32;
                state.pointer_y = surface_y as f32;
                let dx = state.surface_to_dip(surface_x);
                let dy = state.surface_to_dip(surface_y);
                let d = state.driver.on_mouse_move(dx, dy);
                state.pending_dir.merge(d);
            }
            wl_pointer::Event::Button {
                serial,
                button,
                state: WEnum::Value(btn_state),
                ..
            } => {
                let dx = state.surface_to_dip(state.pointer_x as f64);
                let dy = state.surface_to_dip(state.pointer_y as f64);
                if btn_state == wl_pointer::ButtonState::Pressed {
                    state.last_pointer_press_serial = serial;
                    match button {
                        0x110 => {
                            let d = state.driver.on_mouse_down(dx, dy, 1);
                            state.pending_dir.merge(d);
                        }
                        0x111 => {
                            let d = state.driver.on_mouse_down(dx, dy, 3);
                            state.pending_dir.merge(d);
                        }
                        0x112 => {
                            let d = state.driver.on_middle_click(dx, dy);
                            state.pending_dir.merge(d);
                        }
                        _ => {}
                    }
                } else if btn_state == wl_pointer::ButtonState::Released {
                    let b = match button {
                        0x110 => 1,
                        0x111 => 3,
                        _ => 0,
                    };
                    if b != 0 {
                        let d = state.driver.on_mouse_up(dx, dy, b);
                        state.pending_dir.merge(d);
                    }
                }
            }
            wl_pointer::Event::Leave { .. } => {
                let d = state.driver.on_pointer_leave();
                state.pending_dir.merge(d);
            }
            wl_pointer::Event::Axis {
                axis: WEnum::Value(wl_pointer::Axis::VerticalScroll),
                value,
                ..
            } => {
                let lines = -(value as f32) / 15.0;
                if lines.abs() > 0.01 {
                    state.driver.on_mouse_wheel(lines);
                }
            }
            _ => {}
        }
    }
}

impl Dispatch<wl_keyboard::WlKeyboard, ()> for WaylandState {
    fn event(
        state: &mut Self,
        _: &wl_keyboard::WlKeyboard,
        event: wl_keyboard::Event,
        _: &(),
        _: &Connection,
        _: &QueueHandle<Self>,
    ) {
        match event {
            wl_keyboard::Event::Modifiers {
                mods_depressed,
                mods_locked,
                ..
            } => {
                state.mod_shift = (mods_depressed & 0x01) != 0;
                state.mod_ctrl = (mods_depressed & 0x04) != 0;
                state.mod_alt = (mods_depressed & 0x08) != 0;
                state.mod_super = (mods_depressed & 0x40) != 0;
                state.mod_caps = (mods_locked & 0x02) != 0;
            }
            wl_keyboard::Event::Leave { .. } => {
                state.mod_shift = false;
                state.mod_ctrl = false;
                state.mod_alt = false;
                state.mod_super = false;
                state.mod_caps = false;
                if state.driver.visible
                    && state.driver.state.settings_mgr.settings.hide_on_deactivate
                    && !state.driver.state.is_pinned
                {
                    state.pending_dir.hide = true;
                }
            }
            wl_keyboard::Event::Key {
                key,
                state: WEnum::Value(wl_keyboard::KeyState::Pressed),
                ..
            } => {
                let (vk_opt, ch) = evdev_code_to_vk_and_char(
                    key.min(u16::MAX as u32) as u16,
                    state.mod_shift,
                    state.mod_caps,
                );
                let d = state.driver.on_key_down(
                    vk_opt.unwrap_or(0),
                    state.mod_ctrl,
                    state.mod_alt,
                    state.mod_shift,
                    state.mod_super,
                    ch,
                );
                state.pending_dir.merge(d);
            }
            _ => {}
        }
    }
}

pub fn run_wayland_host_with_updated_from(
    settings_mgr: SettingsManager,
    db: Arc<DatabaseService>,
    start_silent: bool,
    ipc_rx: Option<std::sync::mpsc::Receiver<IpcCommand>>,
    updated_from: Option<String>,
) -> Result<(), String> {
    let conn =
        Connection::connect_to_env().map_err(|e| format!("Wayland connect_to_env failed: {e}"))?;
    let mut event_queue = conn.new_event_queue();
    let qh = event_queue.handle();

    let dpi_scale = std::env::var("COPYBOX_SCALE")
        .ok()
        .and_then(|v| v.parse::<f32>().ok())
        .filter(|v| v.is_finite() && (0.5..=4.0).contains(v))
        .map(|v| v.clamp(1.0, 3.0))
        .unwrap_or(1.0);

    let mut driver = LinuxAppDriver::new(
        settings_mgr,
        db,
        ipc_rx,
        dpi_scale,
        LinuxClipboardMode::Wayland,
    )?;
    if let Some(prev) = updated_from.as_deref() {
        driver.notify_updated_from(prev);
    }
    let init_w = driver.state.settings_mgr.settings.centered_width_dip.clamp(560, 1280) as u32;
    let init_h = driver.state.settings_mgr.settings.centered_height_dip.clamp(400, 900) as u32;
    if !start_silent {
        driver.on_shown();
    }

    let (drop_tx, drop_rx) = mpsc::channel();
    let mut wl_state = WaylandState {
        compositor: None,
        shm: None,
        wm_base: None,
        layer_shell: None,
        text_input_mgr: None,
        text_input: None,
        data_device_mgr: None,
        data_device: None,
        last_pointer_press_serial: 0,
        active_drag_sources: HashMap::new(),
        next_drag_id: 1,
        offer_mimes: HashMap::new(),
        active_drop_offer: None,
        pending_drop_offers: HashMap::new(),
        next_drop_id: 1,
        drop_tx,
        drop_rx,
        buf_released: HashMap::new(),
        next_buf_id: 1,
        hud_overlay: None,
        output_scales: HashMap::new(),
        preferred_scale: None,
        buffer_scale: 1,
        ime_pending_commit: None,
        ime_enabled: false,
        seat: None,
        pointer: None,
        keyboard: None,
        configured: false,
        closed: false,
        width: init_w,
        height: init_h,
        pointer_x: 0.0,
        pointer_y: 0.0,
        mod_ctrl: false,
        mod_alt: false,
        mod_shift: false,
        mod_super: false,
        mod_caps: false,
        pending_dir: HostDirective::default(),
        driver,
    };

    let display = conn.display();
    let _registry = display.get_registry(&qh, ());
    event_queue
        .roundtrip(&mut wl_state)
        .map_err(|e| format!("Wayland roundtrip failed: {e}"))?;

    let compositor = wl_state
        .compositor
        .clone()
        .ok_or_else(|| "Wayland compositor missing wl_compositor global".to_string())?;
    let shm = wl_state
        .shm
        .clone()
        .ok_or_else(|| "Wayland compositor missing wl_shm global".to_string())?;

    let want_layer = wl_state.layer_shell.is_some()
        && !wl_state.driver.state.settings_mgr.settings.is_centered_mode();

    let surface = compositor.create_surface(&qh, ());
    let shell = if want_layer {
        let ls_mgr = wl_state.layer_shell.clone().unwrap();
        let ls = ls_mgr.get_layer_surface(
            &surface,
            None,
            zwlr_layer_shell_v1::Layer::Overlay,
            "copybox".to_string(),
            &qh,
            false,
        );
        let (lw, lh) = configure_layer_geometry(&ls, &wl_state.driver);
        wl_state.width = lw;
        wl_state.height = lh;
        ls.set_exclusive_zone(0);
        ls.set_keyboard_interactivity(zwlr_layer_surface_v1::KeyboardInteractivity::OnDemand);
        let probed = copybox_linux::sys_ctrl::detect_platform_capabilities();
        let mut caps =
            copybox_platform::capabilities::PlatformCapabilities::wayland_layer_shell_default();
        caps.supports_mouse_wake_hook = probed.supports_mouse_wake_hook;
        caps.supports_text_expander_hook = probed.supports_text_expander_hook;
        caps.supports_system_backdrop = probed.supports_system_backdrop;
        wl_state.driver.state.capabilities = caps;
        WaylandShell::Layer(ls)
    } else {
        let wm_base = wl_state
            .wm_base
            .clone()
            .ok_or_else(|| "Wayland compositor missing xdg_wm_base global".to_string())?;
        // Basic Wayland session without layer-shell defaults to Centered mode
        if wl_state.layer_shell.is_none() {
            wl_state.driver.state.settings_mgr.settings.window_mode = "Centered".to_string();
        }
        let xdg_surface = wm_base.get_xdg_surface(&surface, &qh, ());
        let toplevel = xdg_surface.get_toplevel(&qh, ());
        toplevel.set_title("CopyBox".to_string());
        toplevel.set_app_id("copybox".to_string());
        WaylandShell::Xdg(xdg_surface, toplevel)
    };
    surface.commit();

    event_queue
        .roundtrip(&mut wl_state)
        .map_err(|e| format!("Wayland initial configure roundtrip failed: {e}"))?;

    if let (Some(ref mgr), Some(ref seat)) = (&wl_state.text_input_mgr, &wl_state.seat) {
        wl_state.text_input = Some(mgr.get_text_input(seat, &qh, ()));
    }
    if let (Some(ref mgr), Some(ref seat)) = (&wl_state.data_device_mgr, &wl_state.seat) {
        wl_state.data_device = Some(mgr.get_data_device(seat, &qh, ()));
    }

    let mut skia_surface = SkiaSurface::new(wl_state.width, wl_state.height)?;
    let mut shm_slots: [Option<ShmBuffer>; 2] = [None, None];
    let mut hud_skia_surface: Option<SkiaSurface> = None;
    let mut hud_thumbs = ThumbCache::new();
    let mut last_present = Instant::now() - Duration::from_secs(1);
    let wl_fd = conn.as_fd().as_raw_fd();

    while !wl_state.closed && !wl_state.driver.should_quit {
        let bg = wl_state.driver.poll_background_events();
        wl_state.pending_dir.merge(bg);

        event_queue
            .dispatch_pending(&mut wl_state)
            .map_err(|e| format!("Wayland dispatch_pending failed: {e}"))?;

        if wl_state.pending_dir.quit || wl_state.driver.should_quit {
            break;
        }
        while let Ok((drop_id, dropped_opt)) = wl_state.drop_rx.try_recv() {
            if let Some(offer) = wl_state.pending_drop_offers.remove(&drop_id) {
                if let Some(payload) = dropped_opt {
                    offer.finish();
                    offer.destroy();
                    wl_state.driver.ingest_external_drop(payload);
                } else {
                    offer.destroy();
                }
            } else if let Some(payload) = dropped_opt {
                wl_state.driver.ingest_external_drop(payload);
            }
        }
        if wl_state.pending_dir.start_move_drag {
            if let (WaylandShell::Xdg(_, ref tl), Some(ref seat)) = (&shell, &wl_state.seat) {
                tl._move(seat, wl_state.last_pointer_press_serial);
            }
        }
        if let Some(edge) = wl_state.pending_dir.start_resize_drag {
            if let (WaylandShell::Xdg(_, ref tl), Some(ref seat)) = (&shell, &wl_state.seat) {
                tl.resize(
                    seat,
                    wl_state.last_pointer_press_serial,
                    map_resize_edge_to_xdg(edge),
                );
            }
        }
        if wl_state.pending_dir.reconfigure_geometry {
            if let WaylandShell::Layer(ref ls) = shell {
                let (lw, lh) = configure_layer_geometry(ls, &wl_state.driver);
                wl_state.width = lw;
                wl_state.height = lh;
                surface.commit();
            }
            wl_state.driver.dirty = true;
        }
        if wl_state.pending_dir.show {
            wl_state.driver.on_shown();
            wl_state.driver.dirty = true;
        } else if wl_state.pending_dir.hide {
            if let WaylandShell::Xdg(_, ref tl) = shell {
                tl.set_minimized();
            } else {
                surface.attach(None, 0, 0);
                surface.commit();
            }
            wl_state.driver.on_hidden();
        }
        if let Some(payload) = wl_state.pending_dir.start_external_drag.take() {
            if let (Some(ref mgr), Some(ref dd)) =
                (&wl_state.data_device_mgr, &wl_state.data_device)
            {
                let drag_id = wl_state.next_drag_id;
                wl_state.next_drag_id = wl_state.next_drag_id.wrapping_add(1).max(1);
                let src = mgr.create_data_source(&qh, drag_id);
                for mime in payload.offered_mimes() {
                    src.offer(mime.to_string());
                }
                src.set_actions(wl_data_device_manager::DndAction::Copy);
                wl_state.active_drag_sources.insert(drag_id, payload);
                dd.start_drag(
                    Some(&src),
                    &surface,
                    None,
                    wl_state.last_pointer_press_serial,
                );
            }
        }
        let sub_cmds = wl_state.driver.take_subwindow_commands();
        for cmd in sub_cmds {
            match cmd {
                SubWindowCommand::ShowHud {
                    tone,
                    title,
                    subtitle,
                    theme_mode: _,
                    persistent,
                } => {
                    if let Some(ref ls_mgr) = wl_state.layer_shell {
                        let expires_at = (!persistent)
                            .then(|| Instant::now() + Duration::from_millis(2600));
                        let next_spec = QueueHudSpec {
                            tone,
                            title,
                            subtitle,
                        };
                        if let Some(ref mut existing) = wl_state.hud_overlay {
                            existing.spec = next_spec;
                            existing.expires_at = expires_at;
                            existing.drawn = false;
                        } else {
                            let hs = compositor.create_surface(&qh, ());
                            let hls = ls_mgr.get_layer_surface(
                                &hs,
                                None,
                                zwlr_layer_shell_v1::Layer::Overlay,
                                "copybox-hud".to_string(),
                                &qh,
                                true,
                            );
                            hls.set_anchor(zwlr_layer_surface_v1::Anchor::Bottom);
                            hls.set_size(370, 60);
                            hls.set_margin(0, 0, 28, 0);
                            hls.set_exclusive_zone(-1);
                            hls.set_keyboard_interactivity(
                                zwlr_layer_surface_v1::KeyboardInteractivity::None,
                            );
                            hs.commit();
                            wl_state.hud_overlay = Some(WaylandHudOverlay {
                                surface: hs,
                                layer_surface: hls,
                                shm_slots: [None, None],
                                spec: next_spec,
                                expires_at,
                                configured: false,
                                drawn: false,
                            });
                        }
                    } else {
                        wl_state.driver.state.set_toast(format!("{title} · {subtitle}"));
                        wl_state.driver.dirty = true;
                    }
                }
                SubWindowCommand::HideHud => {
                    if let Some(hud) = wl_state.hud_overlay.take() {
                        for slot in hud.shm_slots.iter().flatten() {
                            wl_state.buf_released.remove(&slot.id);
                        }
                        hud.destroy();
                    }
                }
                SubWindowCommand::PinCard(spec) => {
                    // Preserve pinned card content in clipboard on Wayland before showing fallback notice.
                    if let Some(ref clip) = wl_state.driver.clipboard {
                        match &spec.content {
                            subwindows::PinContent::Image { path, .. } => {
                                let _ = clip.set_image_file(path);
                            }
                            subwindows::PinContent::Color { raw_text, .. } => {
                                let _ = clip.set_text(raw_text);
                            }
                            subwindows::PinContent::Code { text }
                            | subwindows::PinContent::Text { text, .. } => {
                                let _ = clip.set_text(text);
                            }
                        }
                    }
                    wl_state.driver.state.set_toast(if wl_state.driver.state.lang().starts_with("en") {
                        "Independent Pin window is supported on X11; content copied on Wayland"
                    } else {
                        "独立置顶贴图窗当前仅支持 X11，Wayland 下已保留在剪贴板"
                    });
                    wl_state.driver.dirty = true;
                }
                _ => {}
            }
        }
        let mut hud_expired = false;
        if let Some(ref mut hud) = wl_state.hud_overlay {
            if hud.expires_at.is_some_and(|exp| Instant::now() >= exp) {
                hud_expired = true;
            } else if hud.configured && !hud.drawn {
                let scale = wl_state.buffer_scale.clamp(1, 3) as u32;
                let pw = 370 * scale;
                let ph = 60 * scale;
                let mut pick_idx: Option<usize> = None;
                for i in 0..2 {
                    let is_free = hud.shm_slots[i]
                        .as_ref()
                        .is_none_or(|b| *wl_state.buf_released.get(&b.id).unwrap_or(&true));
                    if is_free {
                        pick_idx = Some(i);
                        break;
                    }
                }
                if let Some(slot_idx) = pick_idx {
                    if hud_skia_surface.is_none() {
                        hud_skia_surface = SkiaSurface::new(pw, ph).ok();
                    }
                    if let Some(ref mut hs) = hud_skia_surface {
                        let theme_spec = copybox_core::theme::get_spec_with_system(
                            &wl_state.driver.state.settings_mgr.settings.theme_mode,
                            wl_state.driver.state.system_is_light_theme,
                        );
                        subwindows::render_queue_hud(
                            hs,
                            &wl_state.driver.gfx,
                            &mut hud_thumbs,
                            &hud.spec,
                            theme_spec,
                            pw,
                            ph,
                            scale as f32,
                        );
                        let need_new = hud.shm_slots[slot_idx]
                            .as_ref()
                            .is_none_or(|b| b.width != pw || b.height != ph);
                        if need_new {
                            if let Some(old) = hud.shm_slots[slot_idx].take() {
                                wl_state.buf_released.remove(&old.id);
                            }
                            let bid = wl_state.next_buf_id;
                            wl_state.next_buf_id = wl_state.next_buf_id.wrapping_add(1).max(1);
                            if let Ok(nb) = ShmBuffer::new(bid, &shm, &qh, pw, ph) {
                                wl_state.buf_released.insert(bid, true);
                                hud.shm_slots[slot_idx] = Some(nb);
                            }
                        }
                        if let Some(ref mut hshm) = hud.shm_slots[slot_idx] {
                            hs.write_premultiplied_bgra_to_slice(hshm.as_mut_slice());
                            wl_state.buf_released.insert(hshm.id, false);
                            hud.surface.set_buffer_scale(scale as i32);
                            hud.surface.attach(Some(&hshm.buffer), 0, 0);
                            hud.surface.damage_buffer(0, 0, pw as i32, ph as i32);
                            hud.surface.commit();
                            hud.drawn = true;
                        }
                    }
                }
            }
        }
        if hud_expired {
            if let Some(hud) = wl_state.hud_overlay.take() {
                for slot in hud.shm_slots.iter().flatten() {
                    wl_state.buf_released.remove(&slot.id);
                }
                hud.destroy();
            }
        }
        wl_state.pending_dir = HostDirective::default();

        if let Some(ref ti) = wl_state.text_input {
            let want_ime = wl_state.driver.visible && wl_state.driver.is_text_input_focused();
            if want_ime != wl_state.ime_enabled {
                wl_state.ime_enabled = want_ime;
                if want_ime {
                    ti.enable();
                    ti.set_cursor_rectangle(40, 72, 2, 24);
                } else {
                    ti.disable();
                }
                ti.commit();
            }
        }

        if wl_state.configured
            && wl_state.driver.visible
            && wl_state.driver.dirty
            && last_present.elapsed() >= Duration::from_millis(12)
        {
            let scale = wl_state.buffer_scale.clamp(1, 3) as u32;
            let w = wl_state.width.max(240);
            let h = wl_state.height.max(240);
            let pw = w * scale;
            let ph = h * scale;
            let mut pick_idx: Option<usize> = None;
            for i in 0..2 {
                let is_free = shm_slots[i]
                    .as_ref()
                    .is_none_or(|b| *wl_state.buf_released.get(&b.id).unwrap_or(&true));
                if is_free {
                    pick_idx = Some(i);
                    break;
                }
            }
            if let Some(slot_idx) = pick_idx {
                wl_state.driver.render_surface(&mut skia_surface, pw, ph);
                let recreate = shm_slots[slot_idx]
                    .as_ref()
                    .is_none_or(|b| b.width != pw || b.height != ph);
                if recreate {
                    if let Some(old) = shm_slots[slot_idx].take() {
                        wl_state.buf_released.remove(&old.id);
                    }
                    let bid = wl_state.next_buf_id;
                    wl_state.next_buf_id = wl_state.next_buf_id.wrapping_add(1).max(1);
                    let nb = ShmBuffer::new(bid, &shm, &qh, pw, ph)?;
                    wl_state.buf_released.insert(bid, true);
                    shm_slots[slot_idx] = Some(nb);
                }
                if let Some(ref mut sb) = shm_slots[slot_idx] {
                    skia_surface.write_premultiplied_bgra_to_slice(sb.as_mut_slice());
                    wl_state.buf_released.insert(sb.id, false);
                    surface.set_buffer_scale(scale as i32);
                    surface.attach(Some(&sb.buffer), 0, 0);
                    surface.damage_buffer(0, 0, pw as i32, ph as i32);
                    surface.commit();
                }
                last_present = Instant::now();
            }
        }

        if let Err(e) = conn.flush() {
            if !matches!(e, wayland_client::backend::WaylandError::Io(ref io_e) if io_e.kind() == std::io::ErrorKind::WouldBlock) {
                return Err(format!("Wayland flush failed: {e}"));
            }
        }

        let wait_ms = if wl_state.driver.visible
            && (wl_state.driver.dirty || wl_state.driver.has_active_middle_scroll())
        {
            10
        } else if wl_state.driver.visible {
            24
        } else {
            45
        };
        if let Some(guard) = conn.prepare_read() {
            let mut pfd = libc::pollfd {
                fd: wl_fd,
                events: libc::POLLIN,
                revents: 0,
            };
            let rc = unsafe { libc::poll(&mut pfd, 1, wait_ms) };
            if rc > 0 {
                if (pfd.revents & (libc::POLLERR | libc::POLLHUP | libc::POLLNVAL)) != 0 {
                    drop(guard);
                    break;
                }
                if let Err(e) = guard.read() {
                    if !matches!(e, wayland_client::backend::WaylandError::Io(ref io_e) if io_e.kind() == std::io::ErrorKind::WouldBlock) {
                        return Err(format!("Wayland read failed: {e}"));
                    }
                }
            } else {
                drop(guard);
            }
        }
    }

    if let Some(hud) = wl_state.hud_overlay.take() {
        hud.destroy();
    }
    if let Some(ptr) = wl_state.pointer.take() {
        ptr.release();
    }
    if let Some(kb) = wl_state.keyboard.take() {
        kb.release();
    }
    shm_slots = [None, None];
    let _ = shm_slots;
    shell.destroy();
    surface.destroy();
    let _ = conn.flush();
    Ok(())
}
