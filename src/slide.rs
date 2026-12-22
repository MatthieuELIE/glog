use std::time::Duration;

use crate::panel::Panel;

pub const DURATION: Duration = Duration::from_millis(120);

/// The panel sliding in from the right edge or back out to it.
#[derive(Clone, Debug, PartialEq)]
pub struct Slide {
    pub elapsed: Duration,
    /// The panel kept drawn while it slides out, once the session no longer holds it.
    pub leaving: Option<Box<Panel>>,
}

fn clamped(elapsed: Duration) -> Duration {
    elapsed.min(DURATION)
}

/// Starts a slide out when it holds the leaving panel, a slide in otherwise, from where the slide it reverses had reached.
pub fn start(previous: Option<Slide>, leaving: Option<Box<Panel>>) -> Slide {
    let elapsed = previous.map_or(Duration::ZERO, |previous| DURATION - clamped(previous.elapsed));

    Slide { elapsed, leaving }
}

/// Moves the slide on, and ends it once its duration has passed.
pub fn advance(slide: Slide, time: Duration) -> Option<Slide> {
    let elapsed = slide.elapsed + time;
    if elapsed >= DURATION {
        return None;
    }

    Some(Slide { elapsed, ..slide })
}

fn hidden_share(slide: &Slide) -> u128 {
    let elapsed = clamped(slide.elapsed).as_millis();
    if slide.leaving.is_none() {
        return DURATION.as_millis() - elapsed;
    }

    elapsed
}

/// How many columns of a panel `width` wide the right edge still hides.
pub fn hidden(slide: &Slide, width: u16) -> u16 {
    u16::try_from(u128::from(width) * hidden_share(slide) / DURATION.as_millis()).unwrap_or(width)
}
