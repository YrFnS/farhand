//! A stand-in with the real part's interface, to be replaced by it. It carries
//! single files whole, never over one that is there, and nothing else.

use std::path::{Path, PathBuf};

use farhand_proto::{FileAnswer, FileOffer, FileOutcome};
use tokio::io::{AsyncRead, AsyncReadExt, AsyncWrite, AsyncWriteExt};

use crate::wire::{read_message, write_message};
use crate::{Error, Result, disk};

#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct Outgoing {
    pub path: PathBuf,
    pub relative: String,
    pub size: u64,
}

const LARGEST: u64 = 64 * 1024 * 1024;

pub(crate) fn collect(paths: &[PathBuf]) -> Result<Vec<Outgoing>> {
    paths
        .iter()
        .map(|path| {
            let about = std::fs::metadata(path).map_err(disk::storage(path))?;
            let name = path.file_name().and_then(|name| name.to_str());
            match name {
                Some(name) if about.is_file() => Ok(Outgoing {
                    path: path.clone(),
                    relative: name.to_owned(),
                    size: about.len(),
                }),
                _ => Err(failed("only files can be sent")),
            }
        })
        .collect()
}

pub(crate) async fn send_file<W, R>(
    file: &Outgoing,
    to: &mut W,
    from: &mut R,
    progress: &mut (dyn FnMut(u64) + Send),
) -> Result<()>
where
    W: AsyncWrite + Unpin,
    R: AsyncRead + Unpin,
{
    let bytes = std::fs::read(&file.path).map_err(disk::storage(&file.path))?;
    let offer = FileOffer {
        transfer: crate::util::random()?,
        path: file.relative.clone(),
        size: bytes.len() as u64,
        hash: *blake3::hash(&bytes).as_bytes(),
    };
    write_message(to, &offer).await.map_err(failed)?;
    match read_message(from).await.map_err(failed)? {
        FileAnswer::From(0) => {}
        FileAnswer::Have => return Ok(()),
        FileAnswer::From(_) | FileAnswer::Refused | FileAnswer::NoSpace => {
            return Err(failed("the other device doesn't take the file"));
        }
    }
    let mut done = 0;
    for part in bytes.chunks(64 * 1024) {
        to.write_all(part).await.map_err(failed)?;
        done += part.len() as u64;
        progress(done);
    }
    match read_message(from).await.map_err(failed)? {
        FileOutcome::Saved => Ok(()),
        FileOutcome::Damaged => Err(failed("the file arrived damaged")),
        FileOutcome::Failed(reason) => Err(failed(reason)),
    }
}

pub(crate) async fn receive_file<W, R>(
    folder: &Path,
    to: &mut W,
    from: &mut R,
    on_offer: &mut (dyn FnMut(&FileOffer) + Send),
    progress: &mut (dyn FnMut(u64) + Send),
) -> Result<PathBuf>
where
    W: AsyncWrite + Unpin,
    R: AsyncRead + Unpin,
{
    let offer: FileOffer = read_message(from).await.map_err(failed)?;
    let plain = Path::new(&offer.path).file_name() == Some(offer.path.as_ref());
    let path = folder.join(&offer.path);
    if !plain || path.exists() || offer.size > LARGEST {
        write_message(to, &FileAnswer::Refused)
            .await
            .map_err(failed)?;
        return Err(failed("this file can't be saved here"));
    }
    on_offer(&offer);
    write_message(to, &FileAnswer::From(0))
        .await
        .map_err(failed)?;
    let mut bytes = Vec::new();
    let mut part = vec![0; 64 * 1024];
    while (bytes.len() as u64) < offer.size {
        let missing = usize::try_from(offer.size - bytes.len() as u64).unwrap_or(usize::MAX);
        let most = missing.min(part.len());
        let read = from.read(&mut part[..most]).await.map_err(failed)?;
        if read == 0 {
            return Err(failed("the file ended too early"));
        }
        bytes.extend_from_slice(&part[..read]);
        progress(bytes.len() as u64);
    }
    if *blake3::hash(&bytes).as_bytes() != offer.hash {
        write_message(to, &FileOutcome::Damaged)
            .await
            .map_err(failed)?;
        return Err(failed("the file arrived damaged"));
    }
    std::fs::write(&path, &bytes).map_err(disk::storage(&path))?;
    write_message(to, &FileOutcome::Saved)
        .await
        .map_err(failed)?;
    Ok(path)
}

fn failed(error: impl std::fmt::Display) -> Error {
    Error::Network(error.to_string())
}
