// Poll every 20 ms. A press or release must be stable for three samples.
// Start disarmed so a button held through boot cannot trigger a refresh.
#[derive(Default)]
pub struct Button {
    armed: bool,
    stable: u8,
    previous: bool,
}
impl Button {
    pub fn sample(&mut self, pressed: bool) -> bool {
        if pressed != self.previous {
            self.stable = 0;
            self.previous = pressed;
        }
        self.stable = self.stable.saturating_add(1);
        if self.stable != 3 {
            return false;
        }
        let fire = pressed && self.armed;
        self.armed = !pressed;
        fire
    }
}
#[test]
fn one_event_per_press_after_stable_release() {
    let mut b = Button::default();
    for v in [
        true, true, true, false, true, false, false, false, true, false, true, true,
    ] {
        assert!(!b.sample(v));
    }
    assert!(b.sample(true));
    for _ in 0..400 {
        assert!(!b.sample(true));
    }
    for v in [false, false, false, true, true] {
        assert!(!b.sample(v));
    }
    assert!(b.sample(true));
}
