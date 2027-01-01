//! Process lifecycle and assertions shared by the GPUI Kit scenarios.
use serde_json::Value;
use std::{
    io::{BufRead, BufReader, Write},
    process::{Child, Command, Stdio},
    sync::mpsc,
    time::Duration,
};

pub(super) struct Driver {
    child: Child,
    replies: mpsc::Receiver<String>,
}

impl Drop for Driver {
    fn drop(&mut self) {
        let _ = self.child.kill();
        let _ = self.child.wait();
    }
}

impl Driver {
    pub(super) fn start(path: Option<&std::path::Path>) -> Self {
        Self::start_at_size(path, "1280x800")
    }

    pub(super) fn start_at_size(path: Option<&std::path::Path>, size: &str) -> Self {
        let mut command = Command::new(env!("CARGO_BIN_EXE_ParqForge"));
        #[cfg(windows)]
        {
            use std::os::windows::process::CommandExt;
            command.creation_flags(0x08000000);
        }
        let mut child = command
            .args(path)
            .env("GPUI_KIT_DRIVER", "stdin")
            .env("GPUI_KIT_DRIVER_SIZE", size)
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .spawn()
            .unwrap();
        let (tx, replies) = mpsc::channel();
        let output = child.stdout.take().unwrap();
        std::thread::spawn(move || {
            for line in BufReader::new(output).lines().map_while(Result::ok) {
                if tx.send(line).is_err() {
                    break;
                }
            }
        });
        Self { child, replies }
    }
    pub(super) fn send(&mut self, cmd: &str) -> Value {
        writeln!(self.child.stdin.as_mut().unwrap(), "{cmd}").unwrap();
        let line = self
            .replies
            .recv_timeout(Duration::from_secs(15))
            .unwrap_or_else(|e| panic!("{cmd}: {e}"));
        let reply: Value = serde_json::from_str(&line).unwrap();
        assert_eq!(reply["ok"], true, "{cmd}: {reply}");
        reply
    }
    pub(super) fn expect(
        &mut self,
        selector: &str,
        key: &str,
        want: impl serde::Serialize,
    ) -> Value {
        let want = serde_json::json!(want);
        for _ in 0..50 {
            let reply = self.send(&format!("find {selector}"));
            if reply["elements"][0][key] == want {
                return reply["elements"][0].clone();
            }
            self.send("wait 60");
        }
        panic!(
            "Expected {selector} {key}={want}, got {}",
            self.send(&format!("find {selector}"))
        );
    }
    pub(super) fn absent(&mut self, selector: &str) {
        self.send("wait 220");
        assert_eq!(
            self.send(&format!("find {selector}"))["count"],
            0,
            "{selector}"
        );
    }
    pub(super) fn menu(&mut self, target: &str, item: usize) {
        self.send(&format!("click {target} right"));
        let selector = format!("role:menuitem id:{item}");
        self.expect(&selector, "role", "menuitem");
        self.send(&format!("click {selector}"));
        self.send("wait 100");
    }

    #[cfg(not(target_os = "macos"))]
    pub(super) fn check_title_menus(&mut self) {
        // Use menu order so this also exercises the English UI.
        self.expect("role:menuitem id:menu", "role", "menuitem");
        self.send("click role:menuitem id:menu nth=0");
        self.expect("role:menuitem id:3", "role", "menuitem");
        self.expect("role:menuitem id:5", "role", "menuitem");
        self.expect("role:menuitem id:6", "role", "menuitem");
        self.send("move role:menuitem id:menu nth=2");
        self.absent("role:menuitem id:3");
        self.expect("role:menuitem id:0", "role", "menuitem");
        self.send("key escape");
        self.absent("role:menu");
        self.send("click role:menuitem id:menu nth=2");
        self.expect("role:menuitem id:0", "role", "menuitem");
        self.send("click role:menuitem id:0");
        self.expect("id:check-update", "role", "button");
        self.send("key escape");
        self.absent("role:dialog");
    }
}
