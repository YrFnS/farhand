use farhand_platform::{InputSink, Result};
use farhand_proto::InputEvent;
use jni::refs::Global;

use crate::convert::{screen_id, string};
use crate::enums;
use crate::java::JInputSink;
use crate::jvm;

/// The Kotlin `InputSink`.
pub struct Hands {
    java: Global<JInputSink<'static>>,
}

impl Hands {
    pub fn new(java: Global<JInputSink<'static>>) -> Self {
        Self { java }
    }
}

impl InputSink for Hands {
    fn send(&mut self, event: &InputEvent) -> Result<()> {
        let java = &self.java;
        jvm::call(|env| {
            match event {
                InputEvent::PointerTo { screen, x, y } => {
                    java.pointer_to(env, screen_id(*screen), *x, *y)
                }
                InputEvent::PointerBy { dx, dy } => java.pointer_by(env, *dx, *dy),
                InputEvent::Button { button, down } => {
                    java.button(env, enums::to_java(*button), *down)
                }
                InputEvent::Scroll { dx, dy } => java.scroll(env, *dx, *dy),
                InputEvent::Touch {
                    id,
                    phase,
                    screen,
                    x,
                    y,
                } => java.touch(
                    env,
                    i32::from(*id),
                    enums::to_java(*phase),
                    screen_id(*screen),
                    *x,
                    *y,
                ),
                InputEvent::Key { key, down } => java.key(env, i32::from(key.0), *down),
                InputEvent::Text(text) => {
                    let text = string(env, text)?;
                    java.text(env, &text)
                }
                InputEvent::System(key) => java.system(env, enums::to_java(*key)),
                InputEvent::ReleaseAll => java.release_all(env),
            }?;
            Ok(())
        })
    }
}

impl Drop for Hands {
    fn drop(&mut self) {
        // Two calls, so that a failure to let go still closes it.
        let _ = jvm::call(|env| Ok(self.java.release_all(env)?));
        let _ = jvm::call(|env| Ok(self.java.close(env)?));
    }
}
