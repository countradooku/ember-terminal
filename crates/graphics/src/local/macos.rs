use super::*;

// /tmp and $TMPDIR pass through links that belong to the system itself.
fn real(root: &Path) -> PathBuf {
    let rest = root.strip_prefix("/").unwrap_or(root);
    if rest.starts_with("tmp") || rest.starts_with("var") {
        Path::new("/private").join(rest)
    } else {
        root.to_owned()
    }
}

/// Without O_PATH, check the type first and compare again once it is open.
/// O_NONBLOCK keeps a pipe swapped in between from blocking the parser.
pub(super) fn open(root: &Path, name: &Path, temporary: bool) -> Result<(OwnedFd, OwnedFd)> {
    let root = real(root);
    let flags = OFlags::RDONLY | OFlags::CLOEXEC | OFlags::NOFOLLOW_ANY;
    let dir = fs::openat(CWD, &root, flags | OFlags::DIRECTORY, Mode::empty())?;
    let resolved;
    let target = if temporary {
        name
    } else {
        // Links inside an image folder may point to other files below it.
        resolved = std::fs::canonicalize(root.join(name))?;
        resolved.strip_prefix(&root)?
    };
    let before = fs::statat(&dir, target, AtFlags::SYMLINK_NOFOLLOW)?;
    ensure!(
        fs::FileType::from_raw_mode(before.st_mode) == fs::FileType::RegularFile
            && before.st_dev == fs::fstat(&dir)?.st_dev,
        "regular file"
    );
    let file = fs::openat(
        &dir,
        target,
        flags | OFlags::NONBLOCK | OFlags::NOCTTY,
        Mode::empty(),
    )?;
    let after = fs::fstat(&file)?;
    ensure!(
        before.st_dev == after.st_dev && before.st_ino == after.st_ino,
        "changed"
    );
    Ok((dir, file))
}
pub(super) fn readable(file: &OwnedFd) -> Result<File> {
    Ok(file.try_clone()?.into())
}
