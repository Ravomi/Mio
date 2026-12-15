//! Reference images: what a frame drew, compared with a PNG file kept beside the tests.

use std::path::{Path, PathBuf};

use cpui::Snapshot;
use cpui_render::png;

/// The variable that records what was drawn as the reference.
const UPDATE: &str = "CPUI_UPDATE_SNAPSHOTS";

/// The reference image `name` of the package under test, among those of this system.
pub(crate) fn reference(name: &str) -> PathBuf {
    // Cargo sets it for the tests it runs, and runs them in that directory.
    let package = std::env::var_os("CARGO_MANIFEST_DIR").map_or_else(PathBuf::new, PathBuf::from);
    let system = std::env::consts::OS;
    package.join(format!("tests/snapshots/{system}/{name}.png"))
}

/// Whether what is drawn is to be recorded, not compared.
pub(crate) fn records() -> bool {
    std::env::var_os(UPDATE).is_some_and(|value| !value.is_empty() && value != "0")
}

/// The pixels of `image` as opaque RGBA, the form they are kept in.
pub(crate) fn rgba(image: &Snapshot) -> Vec<u8> {
    let pixel = |&p: &u32| [(p >> 16) as u8, (p >> 8) as u8, p as u8, 0xff];
    image.pixels.iter().flat_map(pixel).collect()
}

/// Compares the `width` × `height` pixels in `rgba` with the image at `reference`, or with
/// `record` writes them there. When they differ, or there is no reference, what was drawn is left
/// beside it as `.new.png`, with the differing pixels marked in `.diff.png`.
///
/// # Errors
///
/// Says what differs, or which file could not be read or written.
pub(crate) fn check(
    reference: &Path,
    width: u32,
    height: u32,
    rgba: &[u8],
    record: bool,
) -> Result<(), String> {
    let (new, diff) = (
        reference.with_extension("new.png"),
        reference.with_extension("diff.png"),
    );
    let shown = reference.display();
    if record {
        write(reference, &png::encode(width, height, rgba))?;
        clear(&[&new, &diff]);
        return Ok(());
    }
    let Ok(file) = std::fs::read(reference) else {
        write(&new, &png::encode(width, height, rgba))?;
        clear(&[&diff]);
        return Err(format!(
            "there is no reference image {shown}. What was drawn is in {}: if it is right, run \
             the test with {UPDATE}=1 to record it",
            new.display()
        ));
    };
    let (w, h, old) = png::decode(&file, usize::MAX)
        .map_err(|problem| format!("the reference image {shown} cannot be read: {problem}"))?;
    if (w, h) == (width, height) && old == rgba {
        clear(&[&new, &diff]);
        return Ok(());
    }
    write(&new, &png::encode(width, height, rgba))?;
    let what = if (w, h) == (width, height) {
        let (marked, count, first) = mark(&old, rgba);
        write(&diff, &png::encode(width, height, &marked))?;
        let at = (first % width as usize, first / width as usize);
        format!(
            "{count} of {} pixels differ, the first at {at:?}, and are marked in {}",
            width as usize * height as usize,
            diff.display()
        )
    } else {
        clear(&[&diff]);
        format!("it is {width} × {height} pixels and the reference {w} × {h}")
    };
    Err(format!(
        "what was drawn differs from the reference image {shown}: {what}. What was drawn is in \
         {}: if the change is meant, run the test with {UPDATE}=1 to record it",
        new.display()
    ))
}

/// The `new` pixels faded, with those that differ from `old` in red; how many differ, and the
/// index of the first.
fn mark(old: &[u8], new: &[u8]) -> (Vec<u8>, usize, usize) {
    let (mut marked, mut count, mut first) = (Vec::with_capacity(new.len()), 0, 0);
    let pixels = old.as_chunks::<4>().0.iter().zip(new.as_chunks::<4>().0);
    for (i, (old, new)) in pixels.enumerate() {
        if old == new {
            let fade = |c: u8| c + (255 - c) / 4 * 3;
            marked.extend([fade(new[0]), fade(new[1]), fade(new[2]), 255]);
        } else {
            marked.extend([255, 0, 0, 255]);
            if count == 0 {
                first = i;
            }
            count += 1;
        }
    }
    (marked, count, first)
}

fn write(path: &Path, png: &[u8]) -> Result<(), String> {
    let parent = path.parent().unwrap_or(Path::new(""));
    std::fs::create_dir_all(parent)
        .and_then(|()| std::fs::write(path, png))
        .map_err(|problem| format!("{} cannot be written: {problem}", path.display()))
}

/// Removes what an earlier failure left.
fn clear(paths: &[&Path]) {
    for path in paths {
        let _ = std::fs::remove_file(path);
    }
}

#[cfg(test)]
mod tests;
