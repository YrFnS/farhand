/// The text is for people: apps show it as it is.
#[derive(Debug, thiserror::Error)]
pub enum Error {
    #[error("this device isn't paired")]
    NotPaired,
    #[error("this device isn't allowed to do that")]
    NotAllowed,
    #[error(
        "another device controls this one, or did a moment ago. Stop that session first, then do \
         this here"
    )]
    Controlled,
    #[error(
        "another device can see this screen, and would see the pairing code. Stop that session first"
    )]
    Watched,
    #[error("the session has ended")]
    Ended,
    #[error("that isn't a farhand pairing link")]
    BadLink,
    #[error("{0}")]
    BadSetting(String),
    #[error("can't use {path}: {source}")]
    Storage {
        path: String,
        source: std::io::Error,
    },
    /// A file couldn't be sent or kept, and why.
    #[error("{0}")]
    File(String),
    /// The other device can't be reached or said no, and why.
    #[error("{0}")]
    Refused(String),
    #[error("the network failed: {0}")]
    Network(String),
    #[error(transparent)]
    Platform(#[from] farhand_platform::Error),
}

pub type Result<T, E = Error> = std::result::Result<T, E>;
