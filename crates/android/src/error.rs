use jni::Env;
use jni::errors::ErrorPolicy;
use jni::objects::{JString, JThrowable};

use crate::java::JCoreException;

/// Why a call from Kotlin failed. The text is what CoreException carries, so
/// it is for people.
#[derive(Debug, thiserror::Error)]
pub enum Error {
    #[error(transparent)]
    Core(#[from] farhand_core::Error),
    /// Never with the text of the Java error, which nobody has checked for
    /// what it may give away.
    #[error("the app and its core didn't understand each other")]
    Java(#[from] jni::errors::Error),
    #[error("{0}")]
    Text(String),
}

pub type Result<T, E = Error> = std::result::Result<T, E>;

/// Turns errors and panics into CoreException.
pub struct ThrowCoreException;

impl<T: Default> ErrorPolicy<T, Error> for ThrowCoreException {
    type Captures<'local: 'native, 'native> = ();

    fn on_error<'local: 'native, 'native>(
        env: &mut Env<'local>,
        _captures: &mut (),
        error: Error,
    ) -> jni::errors::Result<T> {
        throw(env, &error.to_string())
    }

    fn on_panic<'local: 'native, 'native>(
        env: &mut Env<'local>,
        _captures: &mut (),
        _payload: Box<dyn std::any::Any + Send>,
    ) -> jni::errors::Result<T> {
        throw(env, "farhand's core ran into a mistake of its own")
    }
}

fn throw<T: Default>(env: &mut Env<'_>, message: &str) -> jni::errors::Result<T> {
    // A value from Kotlin may have thrown while it was read.
    env.exception_clear();
    let message = JString::from_str(env, message)?;
    let exception: JThrowable<'_> = JCoreException::new(env, &message)?.into();
    match env.throw(exception) {
        Err(jni::errors::Error::JavaException) => Ok(T::default()),
        Err(error) => Err(error),
        Ok(()) => Ok(T::default()),
    }
}
