//! OS-dependent permissions and durable registry replacement.
use super::*;
use serde::Serialize;
use std::{fs, path::Path};
pub(super) fn private_dir(d: &Path) -> Result<()> {
    if !d.exists() {
        let mut builder = fs::DirBuilder::new();
        builder.recursive(true);
        #[cfg(unix)]
        {
            use std::os::unix::fs::DirBuilderExt;
            builder.mode(0o700);
        }
        builder.create(d).map_err(io)?;
    }
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        if fs::metadata(d).map_err(io)?.permissions().mode() & 0o077 != 0 {
            return Err(error("PRIVATE_DIRECTORY_REQUIRED"));
        }
    }
    Ok(())
}
pub(super) fn write(path: &Path, v: &impl Serialize) -> Result<()> {
    let tmp = path.with_extension("new");
    let mut file = fs::File::create(&tmp).map_err(io)?;
    serde_json::to_writer(&mut file, v).map_err(io)?;
    file.sync_all().map_err(io)?;
    fs::rename(tmp, path).map_err(io)?;
    #[cfg(unix)]
    fs::File::open(path.parent().unwrap())
        .and_then(|d| d.sync_all())
        .map_err(io)?;
    Ok(())
}
