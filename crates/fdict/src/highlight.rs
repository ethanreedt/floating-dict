//! Follows the text highlighted in other windows. Wayland tells an ordinary
//! window only while it has the keyboard, so this uses the protocol meant for
//! clipboard managers, which reports every change as it happens.

use crate::wayland::{Own, State};
use smithay_client_toolkit::{
    dispatch2::Dispatch2,
    reexports::{
        calloop::{
            Interest, Mode, PostAction, RegistrationToken,
            generic::Generic,
            timer::{TimeoutAction, Timer},
        },
        client::{Connection, Proxy, QueueHandle, event_created_child, globals::GlobalList},
        protocols::ext::data_control::v1::client::{
            ext_data_control_device_v1::{self as device, ExtDataControlDeviceV1},
            ext_data_control_manager_v1::{self as manager, ExtDataControlManagerV1},
            ext_data_control_offer_v1::{self as offer, ExtDataControlOfferV1},
        },
    },
};
use std::{io::Read, os::fd::AsFd, sync::Mutex, time::Duration};

/// Some programs report a highlight while it is still being dragged out.
const SETTLE: Duration = Duration::from_millis(150);
/// How long the window waits for the first highlight before opening blank.
const PATIENCE: Duration = Duration::from_millis(300);
/// More than anyone would look up, in bytes.
const ENOUGH: usize = 400;

pub struct Highlight {
    device: ExtDataControlDeviceV1,
    offer: Option<ExtDataControlOfferV1>,
    settling: Option<RegistrationToken>,
    /// The highlight has been looked up.
    used: bool,
}

/// The best kind of text on offer: its place in [`TEXT`].
#[derive(Default)]
struct Kind(Mutex<Option<usize>>);
const TEXT: [&str; 3] = ["text/plain;charset=utf-8", "UTF8_STRING", "text/plain"];

impl Highlight {
    /// `None` if the compositor does not offer the protocol.
    pub fn follow(state: &mut State, globals: &GlobalList, queue: &QueueHandle<State>) -> Option<Highlight> {
        let manager = globals.bind::<ExtDataControlManagerV1, _, _>(queue, 1..=1, Own).ok()?;
        let device = manager.get_data_device(&state.seats.seats().next()?, queue, Own);
        // The current highlight arrives first. Without waiting for it, the
        // window would flash up blank.
        state.held = true;
        let _ = state.handle.insert_source(Timer::from_duration(PATIENCE), |_, _, state| {
            state.release();
            TimeoutAction::Drop
        });
        Some(Highlight { device, offer: None, settling: None, used: false })
    }

    /// Un-highlights what was looked up. Most programs do not say when a word
    /// stops being highlighted, so it would come up again next time.
    pub fn finish(&self, conn: &Connection) {
        if self.used {
            self.device.set_primary_selection(None);
            let _ = conn.roundtrip();
        }
    }
}

impl State {
    fn release(&mut self) {
        if std::mem::take(&mut self.held) {
            self.dirty = true;
        }
    }

    fn highlight_changed(&mut self, offer: Option<ExtDataControlOfferV1>) {
        let Some(h) = &mut self.highlight else { return };
        if let Some(old) = std::mem::replace(&mut h.offer, offer) {
            old.destroy();
        }
        h.used = false;
        if let Some(old) = h.settling.take() {
            self.handle.remove(old);
        }
        if h.offer.is_none() {
            return self.release();
        }
        let wait = if self.held { Duration::ZERO } else { SETTLE };
        let timer = self.handle.insert_source(Timer::from_duration(wait), |_, _, state| {
            state.read_highlight();
            TimeoutAction::Drop
        });
        h.settling = timer.ok();
    }

    fn read_highlight(&mut self) {
        let Some(h) = &mut self.highlight else { return };
        h.settling = None;
        let kind = h.offer.as_ref().and_then(|o| Some((o, (*o.data::<Kind>()?.0.lock().ok()?)?)));
        let (Some((offer, kind)), Ok((reader, writer))) = (kind, std::io::pipe()) else { return self.release() };
        offer.receive(TEXT[kind].into(), writer.as_fd());
        let mut text = Vec::new();
        let _ = self.handle.insert_source(Generic::new(reader, Interest::READ, Mode::Level), move |_, pipe, state| {
            let mut part = [0; ENOUGH];
            let n = (&**pipe).read(&mut part).unwrap_or(0);
            text.extend_from_slice(&part[..n]);
            if n > 0 && text.len() < ENOUGH {
                return Ok(PostAction::Continue);
            }
            state.look_up_highlight(&String::from_utf8_lossy(&text));
            Ok(PostAction::Remove)
        });
    }

    fn look_up_highlight(&mut self, text: &str) {
        let word = self.app.pick(text);
        if !word.is_empty() {
            if self.app.word() != Some(&word) {
                self.app.visit(&word);
                self.dirty = true;
            }
            if let Some(h) = &mut self.highlight {
                h.used = true;
            }
        }
        self.release();
    }
}

impl Dispatch2<ExtDataControlDeviceV1, State> for Own {
    event_created_child!(State, ExtDataControlDeviceV1, [
        device::EVT_DATA_OFFER_OPCODE => (ExtDataControlOfferV1, Kind::default())
    ]);

    fn event(&self, state: &mut State, _: &ExtDataControlDeviceV1, event: device::Event, _: &Connection, _: &QueueHandle<State>) {
        match event {
            device::Event::PrimarySelection { id } => state.highlight_changed(id),
            // The clipboard proper is none of our business.
            device::Event::Selection { id: Some(offer) } => offer.destroy(),
            _ => {}
        }
    }
}

impl Dispatch2<ExtDataControlOfferV1, State> for Kind {
    fn event(&self, _: &mut State, _: &ExtDataControlOfferV1, event: offer::Event, _: &Connection, _: &QueueHandle<State>) {
        if let offer::Event::Offer { mime_type } = event
            && let Some(new) = TEXT.iter().position(|t| *t == mime_type)
            && let Ok(mut best) = self.0.lock()
        {
            *best = Some(best.map_or(new, |old| old.min(new)));
        }
    }
}

impl Dispatch2<ExtDataControlManagerV1, State> for Own {
    fn event(&self, _: &mut State, _: &ExtDataControlManagerV1, _: manager::Event, _: &Connection, _: &QueueHandle<State>) {}
}
