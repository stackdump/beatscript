//! The listener's EQ in the browser: djrust's stage (`fx::listener_eq`), the one the phone app runs, for the AudioWorklet
//! `site/web/js/listener-eq-worklet.js`. It is not in the engine: it runs on what the page plays, after it.

use djrust::fx::listener_eq::{ListenerEq as Stage, ListenerEqSettings};
use wasm_bindgen::prelude::*;

#[wasm_bindgen]
pub struct ListenerEq {
    stage: Stage,
}

#[wasm_bindgen]
impl ListenerEq {
    /// Flat, out of the way.
    #[wasm_bindgen(constructor)]
    pub fn new(sample_rate: f64) -> ListenerEq {
        ListenerEq { stage: Stage::new(sample_rate) }
    }

    /// Turn the knobs, dB (each within ±9, in tenths): they glide there.
    pub fn set(&mut self, low_db: f64, mid_db: f64, high_db: f64) {
        self.stage.set(ListenerEqSettings::new(low_db, mid_db, high_db));
    }

    /// In place, both channels the same length.
    pub fn process(&mut self, left: &mut [f32], right: &mut [f32]) {
        self.stage.process(left, right);
    }

    /// Flat and faded out: `process` leaves its samples as they are.
    pub fn idle(&self) -> bool {
        self.stage.is_idle()
    }
}
