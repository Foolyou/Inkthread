//! Local archives use fixed entry names. Never extract user-controlled paths.
use super::*;
use std::{fs, io::Read, path::Path};
use tar::{Archive, Builder, Header};

fn append<W: std::io::Write>(out: &mut Builder<W>, name: &str, bytes: &[u8]) -> Result<()> {
    let mut h = Header::new_gnu();
    h.set_size(bytes.len() as u64);
    h.set_mode(0o600);
    h.set_cksum();
    out.append_data(&mut h, name, bytes).map_err(io)
}
pub fn pack(dir: &Path, target: &Path) -> Result<()> {
    let tmp = target.with_extension("partial");
    let mut out = Builder::new(fs::File::create(&tmp).map_err(io)?);
    append(&mut out, "version", b"inkthread/1")?;
    for name in ["meta.json", "snapshot"] {
        out.append_path_with_name(dir.join(name), name)
            .map_err(io)?
    }
    out.into_inner().map_err(io)?.sync_all().map_err(io)?;
    fs::rename(tmp, target).map_err(io)
}
pub fn read(path: &Path, file: &Path) -> Result<Vec<u8>> {
    let mut a = Archive::new(fs::File::open(path).map_err(io)?);
    let mut entries = a.entries().map_err(io)?;
    let mut meta = vec![];
    for key in ["version", "meta.json", "snapshot"] {
        let mut entry = entries
            .next()
            .ok_or_else(|| error("MISSING_ENTRY"))?
            .map_err(io)?;
        if !entry.header().entry_type().is_file() || entry.path_bytes().as_ref() != key.as_bytes() {
            return Err(error("INVALID_BACKUP"));
        }
        if key == "snapshot" {
            let mut dest = fs::File::create_new(file).map_err(io)?;
            std::io::copy(&mut entry, &mut dest).map_err(io)?;
            dest.sync_all().map_err(io)?;
        } else {
            let mut buf = Vec::new();
            if entry.size() > 65536 {
                return Err(error("INVALID_BACKUP"));
            }
            entry.read_to_end(&mut buf).map_err(io)?;
            if key == "version" && buf != b"inkthread/1" {
                return Err(error("INVALID_BACKUP"));
            }
            meta = buf;
        }
    }
    Ok(meta)
}
pub fn readable(e: &Engine<Store>) -> Result<Vec<u8>> {
    let mut out = Builder::new(vec![]);
    append(
        &mut out,
        "workspace.json",
        &serde_json::to_vec_pretty(&e.view).map_err(io)?,
    )?;
    let mut assets = std::collections::BTreeSet::new();
    for c in e.view.cards.values() {
        for (name, body) in [("front", &c.front), ("back", &c.back)] {
            let mut raw = body.clone();
            for key in inkthread_core::document::assets(body) {
                raw = raw.replace(&format!("asset:{key}"), &format!("../assets/{key}"));
                assets.insert(key);
            }
            append(
                &mut out,
                &format!("cards/{}-{name}.md", c.id),
                raw.as_bytes(),
            )?;
        }
    }
    for key in assets {
        append(&mut out, &format!("assets/{key}"), &e.repo.asset(&key)?)?
    }
    out.into_inner().map_err(io)
}
