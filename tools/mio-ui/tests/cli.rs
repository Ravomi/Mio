use std::{
    collections::BTreeMap,
    fs,
    path::{Path, PathBuf},
    process::{Command, Stdio},
};

fn mio_ui(dir: &Path) -> Command {
    let mut c = Command::new(env!("CARGO_BIN_EXE_mio-ui"));
    c.current_dir(dir);
    c
}

fn collect_tree(root: &Path) -> BTreeMap<PathBuf, Vec<u8>> {
    fn walk(base: &Path, cur: &Path, out: &mut BTreeMap<PathBuf, Vec<u8>>) {
        let mut entries: Vec<_> = fs::read_dir(cur)
            .unwrap()
            .map(|e| e.unwrap().path())
            .collect();
        entries.sort();
        for p in entries {
            if p.is_dir() {
                walk(base, &p, out);
            } else {
                out.insert(
                    p.strip_prefix(base).unwrap().to_path_buf(),
                    fs::read(&p).unwrap(),
                );
            }
        }
    }
    let mut out = BTreeMap::new();
    walk(root, root, &mut out);
    out
}

#[test]
fn help_and_non_interactive_guards_work() {
    let d = tempfile::tempdir().unwrap();
    let help = mio_ui(d.path()).arg("--help").output().unwrap();
    assert!(help.status.success());
    let text = String::from_utf8_lossy(&help.stdout);
    for kw in ["mio-ui new", "mio-ui check", "mio-ui replay", "mio-ui preview", "退出码"] {
        assert!(text.contains(kw), "missing `{kw}` in help:\n{text}");
    }

    let missing = mio_ui(d.path())
        .arg("new")
        .stdin(Stdio::null())
        .output()
        .unwrap();
    assert!(!missing.status.success());
    assert!(String::from_utf8_lossy(&missing.stderr).contains("mio-ui new"));
    assert!(fs::read_dir(d.path()).unwrap().next().is_none());
}

#[test]
fn standalone_projects_check_budgets_and_headless_replay_succeeds() {
    let d = tempfile::tempdir().unwrap();

    for (name, disp, expected_single) in [
        ("oled_ui", "oled", 128),
        ("tft_ui", "rgb565", 2272),
        ("desk_ui", "desktop", 15360),
    ] {
        assert!(
            mio_ui(d.path())
                .args(["new", name, "--template", "dashboard", "--display", disp])
                .status()
                .unwrap()
                .success()
        );
        let proj = d.path().join(name);
        for required in [
            "mio-ui.toml",
            "Cargo.toml",
            "runtime/LICENSE",
            "runtime/NOTICE",
            "runtime/TRADEMARKS.md",
            "tests/baseline.toml",
        ] {
            assert!(proj.join(required).is_file(), "missing {required}");
        }
        let manifest_text = fs::read_to_string(proj.join("Cargo.toml")).unwrap();
        assert!(
            !manifest_text.contains("/home/"),
            "generated Cargo.toml must not contain host absolute paths"
        );

        let chk = mio_ui(&proj).args(["check", "--json"]).output().unwrap();
        assert!(chk.status.success(), "{}", String::from_utf8_lossy(&chk.stderr));
        let val: serde_json::Value = serde_json::from_slice(&chk.stdout).unwrap();
        assert_eq!(val["schema_version"], 1);
        assert_eq!(val["status"], "ok");
        assert_eq!(val["buffer_budget"]["estimate_kind"], "static_buffer_budget");
        assert_eq!(val["buffer_budget"]["single_buffer_bytes"], expected_single);
        assert_eq!(val["missing_glyphs"].as_array().unwrap().len(), 0);
    }

    // Run full end-to-end headless compilation + 6-frame replay on `tft_ui` and verify baseline mismatch handling!
    let tft = d.path().join("tft_ui");
    let rep = mio_ui(&tft)
        .args(["replay", "dashboard", "--json"])
        .output()
        .unwrap();
    assert!(
        rep.status.success(),
        "replay failed:\nstdout={}\nstderr={}",
        String::from_utf8_lossy(&rep.stdout),
        String::from_utf8_lossy(&rep.stderr)
    );
    let rjson: serde_json::Value = serde_json::from_slice(&rep.stdout).unwrap();
    assert_eq!(rjson["status"], "ok");
    assert_eq!(rjson["frames_checked"], 6);

    // Mutate `src/view.rs` and verify `mio-ui replay` reports frame 0 pixel_hash mismatch WITHOUT altering `tests/baseline.toml`!
    let baseline_path = tft.join("tests/baseline.toml");
    let baseline_before = fs::read(&baseline_path).unwrap();
    let view_path = tft.join("src/view.rs");
    let orig_view = fs::read_to_string(&view_path).unwrap();
    fs::write(
        &view_path,
        orig_view.replace("Mio 控制面板", "Mio 面板"),
    )
    .unwrap();

    let bad_rep = mio_ui(&tft)
        .args(["replay", "dashboard", "--json"])
        .output()
        .unwrap();
    assert!(!bad_rep.status.success());
    let bjson: serde_json::Value = serde_json::from_slice(&bad_rep.stdout).unwrap();
    assert_eq!(bjson["status"], "error");
    assert_eq!(bjson["first_mismatch"]["frame"], 0);
    assert_eq!(bjson["first_mismatch"]["field"], "pixel_hash");
    assert_eq!(
        baseline_before,
        fs::read(&baseline_path).unwrap(),
        "replay must NEVER overwrite tests/baseline.toml"
    );
}

#[test]
fn check_pinpoints_missing_glyph_line_and_ignores_comments_and_headless_preview_hints() {
    let d = tempfile::tempdir().unwrap();
    assert!(
        mio_ui(d.path())
            .args(["new", "panel", "--template", "blank", "--display", "oled"])
            .status()
            .unwrap()
            .success()
    );
    let proj = d.path().join("panel");

    // Comments with rare characters must NOT trigger false positives.
    let view_path = proj.join("src/view.rs");
    let mut src = fs::read_to_string(&view_path).unwrap();
    src.push_str("\n// 注释里的罕见字：饕餮不应报警\n");
    fs::write(&view_path, &src).unwrap();
    assert!(mio_ui(&proj).arg("check").status().unwrap().success());

    // Now inject an actual string literal containing an unbundled character `障` (U+969C).
    src.push_str("pub const EXTRA_TITLE: &str = \"故障\";\n");
    fs::write(&view_path, &src).unwrap();

    let chk = mio_ui(&proj).args(["check", "--json"]).output().unwrap();
    assert!(!chk.status.success());
    let val: serde_json::Value = serde_json::from_slice(&chk.stdout).unwrap();
    assert_eq!(val["status"], "error");
    let missing = val["missing_glyphs"].as_array().unwrap();
    assert!(!missing.is_empty());
    assert_eq!(missing[0]["file"], "src/view.rs");
    assert!(missing.iter().any(|m| m["codepoint"] == "U+969C"));

    // Headless `mio-ui preview` on Linux without DISPLAY/WAYLAND_DISPLAY suggests check/replay.
    #[cfg(target_os = "linux")]
    {
        let prev = mio_ui(&proj)
            .env_remove("DISPLAY")
            .env_remove("WAYLAND_DISPLAY")
            .arg("preview")
            .output()
            .unwrap();
        assert!(!prev.status.success());
        let err = String::from_utf8_lossy(&prev.stderr);
        assert!(err.contains("mio-ui check") && err.contains("mio-ui replay"), "stderr: {err}");
    }
}

#[cfg(unix)]
mod pty_tests {
    use super::*;
    use std::{
        io::{Read, Write},
        os::fd::FromRawFd,
        os::unix::process::CommandExt,
        thread,
        time::Duration,
    };

    struct PtySession {
        master: fs::File,
        master_fd: i32,
        child: std::process::Child,
    }

    fn spawn_in_pty(
        cwd: &Path,
        args: &[&str],
        cols: u16,
        rows: u16,
        envs: &[(&str, &str)],
    ) -> PtySession {
        let mut master_fd: i32 = -1;
        let mut slave_fd: i32 = -1;
        let ws = libc::winsize {
            ws_row: rows,
            ws_col: cols,
            ws_xpixel: 0,
            ws_ypixel: 0,
        };
        let rc = unsafe {
            libc::openpty(
                &mut master_fd,
                &mut slave_fd,
                std::ptr::null_mut(),
                std::ptr::null_mut(),
                &ws,
            )
        };
        assert_eq!(rc, 0, "openpty failed");

        let stdin_fd = unsafe { libc::dup(slave_fd) };
        let stdout_fd = unsafe { libc::dup(slave_fd) };
        let stderr_fd = slave_fd;

        let mut cmd = Command::new(env!("CARGO_BIN_EXE_mio-ui"));
        cmd.current_dir(cwd)
            .args(args)
            .env_remove("CI")
            .env_remove("NO_COLOR")
            .env("TERM", "xterm-256color");
        for &(k, v) in envs {
            cmd.env(k, v);
        }
        unsafe {
            cmd.stdin(Stdio::from_raw_fd(stdin_fd))
                .stdout(Stdio::from_raw_fd(stdout_fd))
                .stderr(Stdio::from_raw_fd(stderr_fd))
                .pre_exec(move || {
                    if libc::setsid() < 0 {
                        return Err(std::io::Error::last_os_error());
                    }
                    let _ = libc::ioctl(0, libc::TIOCSCTTY as _, 0);
                    Ok(())
                });
        }
        let child = cmd.spawn().expect("spawn mio-ui in pty");
        let master = unsafe { fs::File::from_raw_fd(master_fd) };
        PtySession {
            master,
            master_fd,
            child,
        }
    }

    impl PtySession {
        fn resize(&self, cols: u16, rows: u16) {
            let ws = libc::winsize {
                ws_row: rows,
                ws_col: cols,
                ws_xpixel: 0,
                ws_ypixel: 0,
            };
            unsafe {
                let _ = libc::ioctl(self.master_fd, libc::TIOCSWINSZ as _, &ws);
            }
        }

        fn send(&mut self, bytes: &[u8], pause_ms: u64) {
            self.master.write_all(bytes).unwrap();
            self.master.flush().unwrap();
            thread::sleep(Duration::from_millis(pause_ms));
        }

        fn finish(mut self) -> (std::process::ExitStatus, String) {
            let mut buf = Vec::new();
            let mut chunk = [0u8; 4096];
            loop {
                match self.master.read(&mut chunk) {
                    Ok(0) => break,
                    Ok(n) => buf.extend_from_slice(&chunk[..n]),
                    Err(e) if e.raw_os_error() == Some(libc::EIO) => break,
                    Err(e) if e.kind() == std::io::ErrorKind::Interrupted => continue,
                    Err(e) => panic!("pty read error: {e}"),
                }
            }
            let status = self.child.wait().unwrap();
            (status, String::from_utf8_lossy(&buf).into_owned())
        }
    }

    #[test]
    fn pty_wizard_esc_back_and_exact_equivalence_with_cli_flags() {
        let wiz_dir = tempfile::tempdir().unwrap();
        let flag_dir = tempfile::tempdir().unwrap();
        fs::create_dir(wiz_dir.path().join("exists")).unwrap();

        let mut sess = spawn_in_pty(wiz_dir.path(), &["new"], 80, 24, &[]);
        thread::sleep(Duration::from_millis(120));

        // 1) Existing dir rejected in place
        sess.send(b"exists\r", 90);
        // 2) Type draft_dir -> template step
        sess.send(b"\x15draft_dir\r", 90);
        // 3) Esc back to directory step
        sess.send(b"\x1b", 120);
        // 4) Replace with oled_panel -> template step
        sess.send(b"\x15oled_panel\r", 90);
        // 5) Confirm default template 0 (dashboard) -> display step
        sess.send(b"\r", 90);
        // 6) Press Up arrow (`\x1b[A`) from default RGB565 (1) -> OLED (0), then Enter!
        sess.send(b"\x1b[A\r", 90);
        // 7) Confirm creation
        sess.send(b"\r", 90);

        let (st, out) = sess.finish();
        assert!(st.success(), "mio-ui wizard failed:\n{out}");
        assert!(out.contains("已存在"), "expected validation error:\n{out}");
        assert!(!wiz_dir.path().join("draft_dir").exists());

        assert!(
            mio_ui(flag_dir.path())
                .args(["new", "oled_panel", "--template", "dashboard", "--display", "oled"])
                .status()
                .unwrap()
                .success()
        );
        assert_eq!(
            collect_tree(&wiz_dir.path().join("oled_panel")),
            collect_tree(&flag_dir.path().join("oled_panel")),
            "wizard and CLI flags must generate identical project trees"
        );
    }

    #[test]
    fn pty_cancel_40col_no_color_partial_args_and_dumb_terminal_work() {
        // 1) Ctrl+C cancels cleanly without creating files.
        let cdir = tempfile::tempdir().unwrap();
        let mut sc = spawn_in_pty(cdir.path(), &["new"], 80, 24, &[]);
        thread::sleep(Duration::from_millis(120));
        sc.send(b"cancelled_ui\r", 90);
        sc.send(b"\x03", 90);
        let (stc, outc) = sc.finish();
        assert!(!stc.success());
        assert!(outc.contains("\x1b[?25h"));
        assert!(!cdir.path().join("cancelled_ui").exists());

        // 2) 40-col narrow PTY + NO_COLOR + pre-supplied --template & --display skips straight to confirm.
        let ndir = tempfile::tempdir().unwrap();
        let mut sn = spawn_in_pty(
            ndir.path(),
            &["new", "--template", "blank", "--display", "rgb565"],
            40,
            20,
            &[("NO_COLOR", "1")],
        );
        thread::sleep(Duration::from_millis(120));
        sn.resize(120, 30);
        sn.resize(40, 20);
        thread::sleep(Duration::from_millis(60));
        sn.send(b"narrow_panel_long_directory_name\r", 90);
        sn.send(b"\r", 90);
        let (stn, outn) = sn.finish();
        assert!(stn.success(), "narrow mio-ui failed:\n{outn}");
        assert!(!outn.contains("\x1b[1;36m") && !outn.contains("\x1b[32m"));
        assert!(outn.contains("narrow_panel_long_directory_name"));
        assert!(ndir.path().join("narrow_panel_long_directory_name/mio-ui.toml").is_file());

        // 3) TERM=dumb uses pure ASCII with zero ANSI escape codes.
        let ddir = tempfile::tempdir().unwrap();
        let mut sd = spawn_in_pty(ddir.path(), &["new"], 80, 24, &[("TERM", "dumb")]);
        thread::sleep(Duration::from_millis(120));
        sd.send(b"dumb_panel\n", 80);
        sd.send(b"1\n", 80); // dashboard
        sd.send(b"2\n", 80); // rgb565
        sd.send(b"1\n", 80); // confirm
        let (std_status, outd) = sd.finish();
        assert!(std_status.success(), "dumb mio-ui failed:\n{outd}");
        assert!(!outd.contains('\x1b'), "unexpected ANSI escape in TERM=dumb:\n{outd}");
        assert!(ddir.path().join("dumb_panel/mio-ui.toml").is_file());
    }
}
