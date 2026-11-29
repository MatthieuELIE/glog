use std::time::Duration;

use crate::panel::Panel;

pub const DURATION: Duration = Duration::from_millis(120);

/// The panel sliding in from the right edge or back out to it.
#[derive(Clone, Debug, PartialEq)]
pub struct Slide {
    pub opening: bool,
    pub elapsed: Duration,
    /// The panel kept drawn while it slides out, once the session no longer holds it.
    pub leaving: Option<Box<Panel>>,
}

fn clamped(elapsed: Duration) -> Duration {
    elapsed.min(DURATION)
}

/// Starts a slide in the given direction, from where the slide it reverses had reached.
pub fn start(previous: Option<Slide>, opening: bool, leaving: Option<Box<Panel>>) -> Slide {
    let elapsed = previous.map_or(Duration::ZERO, |previous| DURATION - clamped(previous.elapsed));

    Slide { opening, elapsed, leaving }
}

/// Moves the slide on, and ends it once its duration has passed.
pub fn advance(slide: Slide, time: Duration) -> Option<Slide> {
    let elapsed = slide.elapsed + time;
    if elapsed >= DURATION {
        return None;
    }

    Some(Slide { elapsed, ..slide })
}

/// How many columns of a panel `width` wide the right edge still hides.
pub fn hidden(slide: &Slide, width: u16) -> u16 {
    let elapsed = clamped(slide.elapsed).as_millis();
    let remaining = DURATION.as_millis() - elapsed;
    let hidden_share = if slide.opening { remaining } else { elapsed };

    u16::try_from(u128::from(width) * hidden_share / DURATION.as_millis()).unwrap_or(width)
}
