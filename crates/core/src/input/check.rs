use farhand_proto::InputEvent;

/// Longer text comes as several events. A person's keyboard never gets here.
pub(crate) const MAX_TEXT: usize = 4096;

/// Far beyond any hand, and small enough for every system's own numbers.
const MAX_STEP: f32 = 20_000.0;
const MAX_NOTCHES: f32 = 500.0;

/// Makes an event from another device safe to hand to the system: places
/// inside the screen, steps of a sane size. `None` for one that makes no
/// sense.
pub(crate) fn checked(mut event: InputEvent) -> Option<InputEvent> {
    match &mut event {
        InputEvent::PointerTo { x, y, .. } | InputEvent::Touch { x, y, .. } => {
            clamp(x, 0.0, 1.0)?;
            clamp(y, 0.0, 1.0)?;
        }
        InputEvent::PointerBy { dx, dy } => {
            clamp(dx, -MAX_STEP, MAX_STEP)?;
            clamp(dy, -MAX_STEP, MAX_STEP)?;
        }
        InputEvent::Scroll { dx, dy } => {
            clamp(dx, -MAX_NOTCHES, MAX_NOTCHES)?;
            clamp(dy, -MAX_NOTCHES, MAX_NOTCHES)?;
        }
        InputEvent::Text(text) => {
            if text.is_empty() || text.len() > MAX_TEXT {
                return None;
            }
        }
        InputEvent::Button { .. }
        | InputEvent::Key { .. }
        | InputEvent::System(_)
        | InputEvent::ReleaseAll => {}
    }
    Some(event)
}

fn clamp(value: &mut f32, low: f32, high: f32) -> Option<()> {
    if value.is_nan() {
        return None;
    }
    *value = value.clamp(low, high);
    Some(())
}

/// Cuts text that is too long for one event into several.
pub(crate) fn split_text(text: &str) -> impl Iterator<Item = &str> {
    let mut rest = text;
    std::iter::from_fn(move || {
        if rest.is_empty() {
            return None;
        }
        let (part, after) = rest.split_at(rest.floor_char_boundary(MAX_TEXT));
        rest = after;
        Some(part)
    })
}

#[cfg(test)]
#[path = "check_tests.rs"]
mod tests;
