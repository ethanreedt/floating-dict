//! The window. An ordinary one, so the window manager's own keys and rules work
//! on it. Draws only when something changes, never on a timer.

use crate::{
    app::{App, Key, Outcome},
    config::MIN_SIZE,
    highlight::Highlight,
};
use smithay_client_toolkit::{
    compositor::{CompositorHandler, CompositorState, FrameCallbackData},
    delegate_registry,
    dispatch2::Dispatch2,
    output::{OutputHandler, OutputState},
    reexports::{
        calloop::{
            EventLoop, Interest, LoopHandle, Mode, PostAction,
            generic::Generic,
            timer::{TimeoutAction, Timer},
            RegistrationToken,
        },
        calloop_wayland_source::WaylandSource,
        client::{
            Connection, Proxy, QueueHandle,
            globals::registry_queue_init,
            protocol::{wl_keyboard::WlKeyboard, wl_output, wl_pointer::WlPointer, wl_seat::WlSeat, wl_shm, wl_surface::WlSurface},
        },
        protocols::wp::{
            fractional_scale::v1::client::{
                wp_fractional_scale_manager_v1::WpFractionalScaleManagerV1,
                wp_fractional_scale_v1::{self, WpFractionalScaleV1},
            },
            viewporter::client::{wp_viewport::WpViewport, wp_viewporter::WpViewporter},
        },
    },
    registry::{ProvidesRegistryState, RegistryState},
    registry_handlers,
    seat::{
        Capability, SeatHandler, SeatState,
        keyboard::{KeyEvent, KeyboardHandler, Keysym, Modifiers, RawModifiers},
        pointer::{CursorIcon, PointerEvent, PointerEventKind, PointerHandler, ThemeSpec, ThemedPointer},
    },
    shell::{
        WaylandSurface,
        xdg::{
            XdgShell,
            window::{DecorationMode, Window, WindowConfigure, WindowDecorations, WindowHandler},
        },
    },
    shm::{Shm, ShmHandler, slot::SlotPool},
};
use std::{
    error::Error,
    os::unix::net::UnixDatagram,
    time::{Duration, Instant},
};

/// How long the pointer rests on a link before it is explained.
const REST: Duration = Duration::from_millis(500);

/// What it takes to open a window.
struct Shell {
    compositor: CompositorState,
    xdg: XdgShell,
    /// Present when the compositor can scale by fractions.
    scaler: Option<(WpFractionalScaleManagerV1, WpViewporter)>,
}

struct Shown {
    window: Window,
    scaling: Option<(WpFractionalScaleV1, WpViewport)>,
}

impl Shell {
    fn open(&self, queue: &QueueHandle<State>, size: (u32, u32)) -> Shown {
        let surface = self.compositor.create_surface(queue);
        let scaling = self
            .scaler
            .as_ref()
            .map(|(f, v)| (f.get_fractional_scale(&surface, queue, Own), v.get_viewport(&surface, queue, Own)));
        let window = self.xdg.create_window(surface, WindowDecorations::RequestServer, queue);
        window.set_title("Floating Dict");
        window.set_app_id("fdict");
        // Tiling compositors float windows that cannot be resized. The limits
        // are lifted as soon as it is on screen.
        window.set_min_size(Some(size));
        window.set_max_size(Some(size));
        window.commit();
        Shown { window, scaling }
    }
}

impl Drop for Shown {
    fn drop(&mut self) {
        if let Some((fractional, viewport)) = &self.scaling {
            fractional.destroy();
            viewport.destroy();
        }
    }
}

pub struct State {
    pub app: App,
    registry: RegistryState,
    pub seats: SeatState,
    outputs: OutputState,
    shm: Shm,
    pool: SlotPool,
    shell: Shell,
    shown: Shown,
    pub handle: LoopHandle<'static, State>,
    pub highlight: Option<Highlight>,
    queue: QueueHandle<State>,
    scale: f64,
    size: (u32, u32),
    /// The size to open at.
    home: (u32, u32),
    keyboard: Option<WlKeyboard>,
    pointer: Option<ThemedPointer>,
    modifiers: Modifiers,
    focused: bool,
    configured: bool,
    /// The compositor has not shown the last frame yet.
    waiting: bool,
    /// The first word to show is still on its way.
    pub held: bool,
    pub dirty: bool,
    /// The first frame has been on screen.
    placed: bool,
    quit: bool,
    /// The link last seen under the pointer, and the clock running on it.
    resting: (Option<(usize, usize)>, Option<RegistrationToken>),
    /// Set by `FDICT_TRACE`: report how long frames take.
    trace: Option<Instant>,
}

/// Opens the window and runs until it is closed. With `follow`, it looks up
/// whatever is highlighted elsewhere. `socket` delivers words from
/// later invocations; an empty message closes the window.
pub fn run(app: App, size: (u32, u32), follow: bool, socket: Option<UnixDatagram>, start: Instant) -> Result<(), Box<dyn Error>> {
    let conn = Connection::connect_to_env().map_err(|e| format!("cannot reach a Wayland compositor: {e}"))?;
    let (globals, events) = registry_queue_init::<State>(&conn)?;
    let queue = events.handle();
    let mut event_loop: EventLoop<State> = EventLoop::try_new()?;
    let handle = event_loop.handle();
    WaylandSource::new(conn.clone(), events).insert(handle.clone())?;

    let shm = Shm::bind(&globals, &queue)?;
    let fractional = globals.bind::<WpFractionalScaleManagerV1, _, _>(&queue, 1..=1, Own).ok();
    let viewporter = globals.bind::<WpViewporter, _, _>(&queue, 1..=1, Own).ok();
    let shell = Shell {
        compositor: CompositorState::bind(&globals, &queue)?,
        xdg: XdgShell::bind(&globals, &queue)?,
        scaler: fractional.zip(viewporter),
    };
    let shown = shell.open(&queue, size);

    if let Some(socket) = socket {
        socket.set_nonblocking(true)?;
        handle.insert_source(Generic::new(socket, Interest::READ, Mode::Level), |_, socket, state: &mut State| {
            let mut buffer = [0; 1024];
            while let Ok(n) = socket.recv(&mut buffer) {
                match std::str::from_utf8(&buffer[..n]) {
                    Ok("") => state.quit = true,
                    Ok(word) => {
                        state.app.visit(word);
                        state.dirty = true;
                        if !state.focused {
                            state.reopen();
                        }
                    }
                    Err(_) => {}
                }
            }
            Ok(PostAction::Continue)
        })?;
    }

    let pool = SlotPool::new((size.0 * size.1 * 4 * 2) as usize, &shm)?;
    let mut state = State {
        app,
        registry: RegistryState::new(&globals),
        seats: SeatState::new(&globals, &queue),
        outputs: OutputState::new(&globals, &queue),
        shm,
        pool,
        shell,
        shown,
        handle,
        highlight: None,
        queue: queue.clone(),
        scale: 1.0,
        size,
        home: size,
        keyboard: None,
        pointer: None,
        modifiers: Modifiers::default(),
        focused: false,
        configured: false,
        waiting: false,
        held: false,
        dirty: false,
        placed: false,
        quit: false,
        resting: (None, None),
        trace: std::env::var_os("FDICT_TRACE").map(|_| start),
    };
    if follow {
        state.highlight = Highlight::follow(&mut state, &globals, &queue);
        if state.highlight.is_none() {
            eprintln!("fdict: this desktop does not let programs see highlighted text");
        }
    }
    let signal = event_loop.get_signal();
    // Drawing waits for the end of each turn, so a burst of events costs one frame.
    event_loop.run(None, &mut state, |state| {
        state.watch_link();
        if state.dirty
            && state.configured
            && !state.waiting
            && !state.held
            && let Err(e) = state.draw()
        {
            eprintln!("fdict: cannot draw: {e}");
            state.quit = true;
        }
        if state.quit {
            signal.stop();
        }
    })?;
    if let Some(h) = &state.highlight {
        h.finish(&conn);
    }
    Ok(())
}

impl State {
    /// Brings the window here. Wayland has no request for that which every
    /// compositor grants, but a new window opens in front of the user.
    fn reopen(&mut self) {
        self.shown = self.shell.open(&self.queue, self.home);
        self.resize(self.home);
        (self.configured, self.placed) = (false, false);
    }

    fn draw(&mut self) -> Result<(), Box<dyn Error>> {
        let began = Instant::now();
        let px = |n: u32| (n as f64 * self.scale).round() as i32;
        let (w, h) = (px(self.size.0), px(self.size.1));
        let (buffer, canvas) = self.pool.create_buffer(w, h, w * 4, wl_shm::Format::Argb8888)?;
        {
            // SAFETY: `canvas` is w × h × 4 bytes and outlives the surface,
            // which is finished before this block ends.
            let target = unsafe {
                cairo::ImageSurface::create_for_data_unsafe(canvas.as_mut_ptr(), cairo::Format::ARgb32, w, h, w * 4)?
            };
            let cr = cairo::Context::new(&target)?;
            cr.scale(self.scale, self.scale);
            self.app.draw(&cr)?;
            drop(cr);
            target.finish();
        }
        let surface = self.shown.window.wl_surface();
        match &self.shown.scaling {
            Some((_, v)) => v.set_destination(self.size.0 as i32, self.size.1 as i32),
            None => surface.set_buffer_scale(self.scale as i32),
        }
        surface.damage_buffer(0, 0, w, h);
        surface.frame(&self.queue, FrameCallbackData(surface.clone()));
        buffer.attach_to(surface)?;
        surface.commit();
        (self.waiting, self.dirty) = (true, false);
        if let Some(start) = &self.trace {
            let ms = |since: &Instant| since.elapsed().as_secs_f64() * 1e3;
            eprintln!("frame at {:.1} ms, drawn in {:.2} ms: {}", ms(start), ms(&began), self.app.word().unwrap_or("blank"));
        }
        Ok(())
    }

    /// Loads the remaining fonts one per turn of the event loop, so input that
    /// arrives meanwhile is handled in between.
    fn warm_fonts(&self) {
        let mut step = 0;
        let _ = self.handle.insert_source(Timer::immediate(), move |_, _, state| {
            step += 1;
            if state.app.warm(step - 1) { TimeoutAction::ToDuration(Duration::ZERO) } else { TimeoutAction::Drop }
        });
    }

    /// Starts the clock when the pointer comes to a link, and stops it when the
    /// pointer leaves or Tab picks another.
    fn watch_link(&mut self) {
        let link = self.app.hovered();
        if link == self.resting.0 {
            return;
        }
        if let Some(old) = self.resting.1.take() {
            self.handle.remove(old);
        }
        self.resting.0 = link;
        if self.resting.0.is_some() {
            let clock = self.handle.insert_source(Timer::from_duration(REST), |_, _, state| {
                state.resting.1 = None;
                let outcome = state.app.explain();
                state.apply(outcome);
                TimeoutAction::Drop
            });
            self.resting.1 = clock.ok();
        }
    }

    fn apply(&mut self, outcome: Outcome) {
        match outcome {
            Outcome::Redraw => self.dirty = true,
            Outcome::Quit => self.quit = true,
            Outcome::Nothing | Outcome::Drag => {}
        }
    }

    fn resize(&mut self, size: (u32, u32)) {
        if size != self.size {
            self.size = size;
            self.app.resize(size.0, size.1);
        } else if self.configured {
            return;
        }
        // A new size must be answered with a frame even if one is on its way.
        (self.configured, self.waiting, self.dirty) = (true, false, true);
    }

    fn set_scale(&mut self, scale: f64) {
        if scale != self.scale {
            self.scale = scale;
            self.dirty = true;
        }
    }

    fn on_key(&mut self, event: KeyEvent) {
        let key = match event.keysym {
            Keysym::Escape => Key::Escape,
            Keysym::Return | Keysym::KP_Enter => Key::Enter,
            Keysym::Tab => Key::Tab,
            Keysym::ISO_Left_Tab => Key::BackTab,
            Keysym::Up => Key::Up,
            Keysym::Down => Key::Down,
            Keysym::Left => Key::Left,
            Keysym::Right => Key::Right,
            Keysym::Home => Key::Home,
            Keysym::End => Key::End,
            Keysym::Page_Up => Key::PageUp,
            Keysym::Page_Down => Key::PageDown,
            Keysym::BackSpace => Key::Backspace,
            Keysym::Delete => Key::Delete,
            // Ctrl turns letters into control characters, so name them instead.
            sym if self.modifiers.ctrl => match sym.key_char() {
                Some(c) => {
                    let c = c.to_lowercase().to_string();
                    let outcome = self.app.key(Key::Text(&c), true, self.modifiers.alt);
                    return self.apply(outcome);
                }
                None => return,
            },
            _ => match event.utf8.as_deref() {
                Some(t) if !t.is_empty() && !t.contains(char::is_control) => Key::Text(t),
                _ => return,
            },
        };
        let outcome = self.app.key(key, self.modifiers.ctrl, self.modifiers.alt);
        self.apply(outcome);
    }
}

impl KeyboardHandler for State {
    fn enter(&mut self, _: &Connection, _: &QueueHandle<Self>, _: &WlKeyboard, _: &WlSurface, _: u32, _: &[u32], _: &[Keysym]) {
        self.focused = true;
    }
    fn leave(&mut self, _: &Connection, _: &QueueHandle<Self>, _: &WlKeyboard, _: &WlSurface, _: u32) {
        self.focused = false;
    }
    fn press_key(&mut self, _: &Connection, _: &QueueHandle<Self>, _: &WlKeyboard, _: u32, event: KeyEvent) {
        self.on_key(event);
    }
    // Repeats come through the callback given to `get_keyboard_with_repeat`.
    fn repeat_key(&mut self, _: &Connection, _: &QueueHandle<Self>, _: &WlKeyboard, _: u32, _: KeyEvent) {}
    fn release_key(&mut self, _: &Connection, _: &QueueHandle<Self>, _: &WlKeyboard, _: u32, _: KeyEvent) {}
    fn update_modifiers(&mut self, _: &Connection, _: &QueueHandle<Self>, _: &WlKeyboard, _: u32, m: Modifiers, _: RawModifiers, _: u32) {
        self.modifiers = m;
    }
}

impl PointerHandler for State {
    fn pointer_frame(&mut self, conn: &Connection, _: &QueueHandle<Self>, pointer: &WlPointer, events: &[PointerEvent]) {
        let ours = self.shown.window.wl_surface().clone();
        for event in events.iter().filter(|e| e.surface == ours) {
            let (x, y) = event.position;
            match event.kind {
                PointerEventKind::Enter { .. } | PointerEventKind::Motion { .. } => {
                    let (outcome, clickable) = self.app.hover(x, y);
                    if let Some(p) = &self.pointer {
                        let _ = p.set_cursor(conn, if clickable { CursorIcon::Pointer } else { CursorIcon::Default });
                    }
                    self.apply(outcome);
                }
                PointerEventKind::Press { button, serial, .. } => {
                    let outcome = match button {
                        0x110 => self.app.click(x, y),
                        0x113 | 0x116 => self.app.back(),
                        0x114 | 0x115 => self.app.forward(),
                        _ => Outcome::Nothing,
                    };
                    if outcome == Outcome::Drag
                        && let Some(data) = pointer.data::<smithay_client_toolkit::seat::pointer::PointerData<()>>()
                    {
                        self.shown.window.move_(data.seat(), serial);
                    }
                    self.apply(outcome);
                }
                PointerEventKind::Axis { vertical, .. } => {
                    // A wheel notch is about three lines; touchpads report pixels.
                    let dy = match (vertical.value120, vertical.discrete) {
                        (0, 0) => vertical.absolute,
                        (0, steps) => steps as f64 * 60.0,
                        (v, _) => v as f64 / 120.0 * 60.0,
                    };
                    let outcome = self.app.scroll_by(dy);
                    self.apply(outcome);
                    // The page moved under a pointer that did not.
                    let (outcome, _) = self.app.hover(x, y);
                    self.apply(outcome);
                }
                PointerEventKind::Leave { .. } => {
                    let (outcome, _) = self.app.hover(-1.0, -1.0);
                    self.apply(outcome);
                }
                _ => {}
            }
        }
    }
}

impl SeatHandler for State {
    fn seat_state(&mut self) -> &mut SeatState {
        &mut self.seats
    }
    fn new_seat(&mut self, _: &Connection, _: &QueueHandle<Self>, _: WlSeat) {}
    fn new_capability(&mut self, _: &Connection, queue: &QueueHandle<Self>, seat: WlSeat, capability: Capability) {
        match capability {
            Capability::Keyboard if self.keyboard.is_none() => {
                let repeat = Box::new(|state: &mut State, _: &WlKeyboard, event| state.on_key(event));
                self.keyboard = self.seats.get_keyboard_with_repeat(queue, &seat, None, self.handle.clone(), repeat).ok();
            }
            Capability::Pointer if self.pointer.is_none() => {
                let surface = self.shell.compositor.create_surface(queue);
                self.pointer = self.seats.get_pointer_with_theme::<_, ()>(queue, &seat, self.shm.wl_shm(), surface, ThemeSpec::System).ok();
            }
            _ => {}
        }
    }
    fn remove_capability(&mut self, _: &Connection, _: &QueueHandle<Self>, _: WlSeat, capability: Capability) {
        match capability {
            Capability::Keyboard => drop(self.keyboard.take()),
            Capability::Pointer => drop(self.pointer.take()),
            _ => {}
        }
    }
    fn remove_seat(&mut self, _: &Connection, _: &QueueHandle<Self>, _: WlSeat) {}
}

impl WindowHandler for State {
    fn request_close(&mut self, _: &Connection, _: &QueueHandle<Self>, _: &Window) {
        self.quit = true;
    }
    fn configure(&mut self, _: &Connection, _: &QueueHandle<Self>, _: &Window, c: WindowConfigure, _: u32) {
        self.app.edge = c.decoration_mode == DecorationMode::Client;
        self.resize((c.new_size.0.map_or(self.size.0, |n| n.get()), c.new_size.1.map_or(self.size.1, |n| n.get())));
    }
}

impl CompositorHandler for State {
    fn scale_factor_changed(&mut self, _: &Connection, _: &QueueHandle<Self>, surface: &WlSurface, factor: i32) {
        if self.shown.scaling.is_none() && surface == self.shown.window.wl_surface() {
            self.set_scale(factor as f64);
        }
    }
    fn transform_changed(&mut self, _: &Connection, _: &QueueHandle<Self>, _: &WlSurface, _: wl_output::Transform) {}
    fn frame(&mut self, _: &Connection, _: &QueueHandle<Self>, surface: &WlSurface, _: u32) {
        let window = &self.shown.window;
        if surface != window.wl_surface() {
            return;
        }
        self.waiting = false;
        if !std::mem::replace(&mut self.placed, true) {
            window.set_min_size(Some(MIN_SIZE));
            window.set_max_size(None);
            window.commit();
            self.warm_fonts();
        }
    }
    fn surface_enter(&mut self, _: &Connection, _: &QueueHandle<Self>, _: &WlSurface, _: &wl_output::WlOutput) {}
    fn surface_leave(&mut self, _: &Connection, _: &QueueHandle<Self>, _: &WlSurface, _: &wl_output::WlOutput) {}
}

impl OutputHandler for State {
    fn output_state(&mut self) -> &mut OutputState {
        &mut self.outputs
    }
    fn new_output(&mut self, _: &Connection, _: &QueueHandle<Self>, _: wl_output::WlOutput) {}
    fn update_output(&mut self, _: &Connection, _: &QueueHandle<Self>, _: wl_output::WlOutput) {}
    fn output_destroyed(&mut self, _: &Connection, _: &QueueHandle<Self>, _: wl_output::WlOutput) {}
}

impl ShmHandler for State {
    fn shm_state(&mut self) -> &mut Shm {
        &mut self.shm
    }
}

impl ProvidesRegistryState for State {
    fn registry(&mut self) -> &mut RegistryState {
        &mut self.registry
    }
    registry_handlers![OutputState, SeatState];
}

/// Marks the objects we bind ourselves rather than through the toolkit.
pub struct Own;

impl Dispatch2<WpFractionalScaleV1, State> for Own {
    fn event(&self, state: &mut State, _: &WpFractionalScaleV1, event: wp_fractional_scale_v1::Event, _: &Connection, _: &QueueHandle<State>) {
        if let wp_fractional_scale_v1::Event::PreferredScale { scale } = event {
            state.set_scale(scale as f64 / 120.0);
        }
    }
}

macro_rules! no_events {
    ($($t:ty),*) => {$(
        impl Dispatch2<$t, State> for Own {
            fn event(&self, _: &mut State, _: &$t, _: <$t as Proxy>::Event, _: &Connection, _: &QueueHandle<State>) {}
        }
    )*};
}
no_events!(WpViewporter, WpViewport, WpFractionalScaleManagerV1);

delegate_registry!(State);
smithay_client_toolkit::delegate_dispatch2!(State);
