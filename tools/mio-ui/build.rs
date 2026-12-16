use std::{env, fs, path::Path};

// Bundle only mio-embedded, cpui-icons, and legal notices so scaffolded UI projects
// compile standalone anywhere without referencing adjacent repositories or absolute paths.
fn collect(root: &Path, path: &Path, dest_prefix: &str, entries: &mut Vec<String>) {
    if path.is_dir() {
        let mut children: Vec<_> = fs::read_dir(path)
            .unwrap()
            .map(|c| c.unwrap().path())
            .collect();
        children.sort();
        for child in children {
            collect(root, &child, dest_prefix, entries);
        }
    } else {
        let rel = path
            .strip_prefix(root)
            .unwrap()
            .to_str()
            .unwrap()
            .replace('\\', "/");
        let dest = if dest_prefix.is_empty() {
            format!("runtime/{rel}")
        } else {
            format!("runtime/{dest_prefix}/{rel}")
        };
        let canonical = path.canonicalize().unwrap();
        entries.push(format!("({dest:?}, include_str!({canonical:?})),"));
    }
}

fn main() {
    let repo_root = Path::new("../..");
    let mut entries = Vec::new();

    for top_file in ["LICENSE", "NOTICE", "TRADEMARKS.md"] {
        let p = repo_root.join(top_file);
        println!("cargo:rerun-if-changed={}", p.display());
        collect(repo_root, &p, "", &mut entries);
    }

    for sub in [
        "crates/mio-embedded/src",
        "crates/mio-embedded/font-licenses",
        "crates/mio-embedded/Cargo.toml",
        "crates/cpui-icons/src",
        "crates/cpui-icons/README.md",
        "crates/cpui-icons/Cargo.toml",
    ] {
        let p = repo_root.join(sub);
        println!("cargo:rerun-if-changed={}", p.display());
        collect(repo_root, &p, "", &mut entries);
    }

    entries.sort();
    let out = env::var_os("OUT_DIR").unwrap();
    fs::write(
        Path::new(&out).join("runtime.rs"),
        format!("&[\n{}\n]", entries.join("\n")),
    )
    .unwrap();
}
