//! Native Unix Wayland regression client for the Apple product UI proof.
//! This small wire client intentionally depends only on locked xtask crates.
#[cfg(unix)]
mod unix {
    use anyhow::{bail, ensure, Context, Result};
    use clap::{Parser, ValueEnum};
    use serde::Serialize;
    use serde_json::{json, Value};
    use std::{
        collections::{HashMap, HashSet},
        fs::{self, OpenOptions},
        io::{Read, Write},
        os::fd::{AsRawFd, FromRawFd, OwnedFd},
        os::unix::{
            ffi::OsStrExt,
            fs::{FileTypeExt, MetadataExt, OpenOptionsExt},
            net::UnixStream,
        },
        path::{Path, PathBuf},
        time::{Duration, Instant, SystemTime, UNIX_EPOCH},
    };

    #[derive(Clone, Copy, ValueEnum, Serialize, PartialEq)]
    #[serde(rename_all = "lowercase")]
    enum Mode {
        Full,
        Restart,
    }
    #[derive(Parser)]
    struct Args {
        #[arg(long)]
        socket: PathBuf,
        #[arg(long)]
        sync_dir: PathBuf,
        #[arg(long, value_enum, default_value = "full")]
        mode: Mode,
        #[arg(long, default_value_t = 320)]
        width: u32,
        #[arg(long, default_value_t = 240)]
        height: u32,
        #[arg(long)]
        out: PathBuf,
    }
    #[derive(Serialize)]
    struct Receipt {
        mode: Mode,
        socket: PathBuf,
        globals_count: usize,
        globals: Vec<Value>,
        frames_sent: Vec<Value>,
        buffers_released: Vec<Value>,
        configures: Vec<Value>,
        touch_events: Vec<Value>,
        saw_touch_down: bool,
        saw_touch_motion: bool,
        saw_touch_up: bool,
        saw_host_resize_configure: bool,
        errors: Vec<String>,
        started_at: f64,
        finished_at: f64,
    }
    impl Receipt {
        fn new(args: &Args) -> Self {
            Self {
                mode: args.mode,
                socket: args.socket.clone(),
                globals_count: 0,
                globals: vec![],
                frames_sent: vec![],
                buffers_released: vec![],
                configures: vec![],
                touch_events: vec![],
                saw_touch_down: false,
                saw_touch_motion: false,
                saw_touch_up: false,
                saw_host_resize_configure: false,
                errors: vec![],
                started_at: now(),
                finished_at: 0.0,
            }
        }
    }
    fn now() -> f64 {
        SystemTime::now().duration_since(UNIX_EPOCH).unwrap_or_default().as_secs_f64()
    }
    fn words(values: &[u32]) -> Vec<u8> {
        values.iter().flat_map(|v| v.to_ne_bytes()).collect()
    }
    fn u32_at(data: &[u8], off: usize) -> Result<u32> {
        Ok(u32::from_ne_bytes(data.get(off..off + 4).context("truncated Wayland word")?.try_into()?))
    }
    fn string(data: &[u8], off: usize) -> Result<(String, usize)> {
        let n = u32_at(data, off)? as usize;
        ensure!(n > 0 && n <= 4096, "invalid Wayland string size");
        let raw = data.get(off + 4..off + 4 + n).context("truncated Wayland string")?;
        ensure!(raw[n - 1] == 0 && !raw[..n - 1].contains(&0), "invalid Wayland string terminator");
        let end = off + 4 + (n + 3) / 4 * 4;
        ensure!(end <= data.len(), "truncated Wayland string padding");
        Ok((std::str::from_utf8(&raw[..n - 1])?.to_owned(), end))
    }
    fn pack_string(s: &str) -> Vec<u8> {
        let mut v = words(&[(s.len() + 1) as u32]);
        v.extend_from_slice(s.as_bytes());
        v.push(0);
        while v.len() % 4 != 0 {
            v.push(0);
        }
        v
    }

    struct Wire {
        sock: UnixStream,
        buf: Vec<u8>,
        next: u32,
    }
    impl Wire {
        fn connect(path: &Path) -> Result<Self> {
            // Unix connect can otherwise wait indefinitely behind a full accept
            // queue. Use a nonblocking descriptor, a fixed poll deadline and
            // SO_ERROR, then return it to ordinary blocking IO with timeouts.
            let raw = unsafe { libc::socket(libc::AF_UNIX, libc::SOCK_STREAM, 0) };
            ensure!(raw >= 0, "socket: {}", std::io::Error::last_os_error());
            // Safety: newly-created descriptor has exactly one owner.
            let fd = unsafe { OwnedFd::from_raw_fd(raw) };
            let raw = fd.as_raw_fd();
            let flags = unsafe { libc::fcntl(raw, libc::F_GETFL) };
            ensure!(
                flags >= 0
                    && unsafe { libc::fcntl(raw, libc::F_SETFD, libc::FD_CLOEXEC) } == 0
                    && unsafe { libc::fcntl(raw, libc::F_SETFL, flags | libc::O_NONBLOCK) } == 0,
                "socket flags: {}",
                std::io::Error::last_os_error()
            );
            let bytes = path.as_os_str().as_bytes();
            let mut addr: libc::sockaddr_un = unsafe { std::mem::zeroed() };
            ensure!(
                !bytes.is_empty() && bytes.len() < addr.sun_path.len() && !bytes.contains(&0),
                "invalid Unix socket path length"
            );
            addr.sun_family = libc::AF_UNIX as _;
            for (dst, src) in addr.sun_path.iter_mut().zip(bytes) {
                *dst = *src as _;
            }
            let addr_len = (std::mem::offset_of!(libc::sockaddr_un, sun_path) + bytes.len() + 1) as libc::socklen_t;
            #[cfg(any(
                target_os = "macos",
                target_os = "ios",
                target_os = "freebsd",
                target_os = "openbsd",
                target_os = "netbsd",
                target_os = "dragonfly"
            ))]
            {
                addr.sun_len = addr_len as _;
            }
            let rc = unsafe { libc::connect(raw, (&addr as *const libc::sockaddr_un).cast(), addr_len) };
            if rc != 0 {
                let error = std::io::Error::last_os_error();
                // AF_UNIX EAGAIN on Linux denotes a full backlog, not an
                // initiated async connection. Fail instead of guessing success.
                ensure!(error.raw_os_error() == Some(libc::EINPROGRESS), "connect: {error}");
                let deadline = Instant::now() + Duration::from_secs(5);
                loop {
                    let remaining = deadline.saturating_duration_since(Instant::now());
                    ensure!(!remaining.is_zero(), "Unix connect timeout");
                    let mut p = libc::pollfd { fd: raw, events: libc::POLLOUT, revents: 0 };
                    let n = unsafe { libc::poll(&mut p, 1, remaining.as_millis().max(1) as i32) };
                    if n < 0 && std::io::Error::last_os_error().kind() == std::io::ErrorKind::Interrupted {
                        continue;
                    }
                    ensure!(n > 0, "Unix connect timeout or poll error");
                    let mut result: libc::c_int = 0;
                    let mut len = std::mem::size_of_val(&result) as libc::socklen_t;
                    let rc = unsafe {
                        libc::getsockopt(
                            raw,
                            libc::SOL_SOCKET,
                            libc::SO_ERROR,
                            (&mut result as *mut libc::c_int).cast(),
                            &mut len,
                        )
                    };
                    ensure!(rc == 0 && result == 0, "Unix connect completion failed: {result}");
                    break;
                }
            }
            ensure!(unsafe { libc::fcntl(raw, libc::F_SETFL, flags) } == 0, "restore blocking socket flags");
            let sock = UnixStream::from(fd);
            sock.set_read_timeout(Some(Duration::from_millis(100)))?;
            sock.set_write_timeout(Some(Duration::from_secs(2)))?;
            // On Darwin a disconnected peer must return EPIPE rather than SIGPIPE.
            #[cfg(any(target_os = "macos", target_os = "ios"))]
            {
                let value: libc::c_int = 1;
                let rc = unsafe {
                    libc::setsockopt(
                        sock.as_raw_fd(),
                        libc::SOL_SOCKET,
                        libc::SO_NOSIGPIPE,
                        (&value as *const libc::c_int).cast(),
                        std::mem::size_of_val(&value) as libc::socklen_t,
                    )
                };
                ensure!(rc == 0, "SO_NOSIGPIPE failed: {}", std::io::Error::last_os_error());
            }
            Ok(Self { sock, buf: Vec::with_capacity(65536), next: 2 })
        }
        fn alloc(&mut self) -> Result<u32> {
            let id = self.next;
            ensure!(id < 1024, "object ID budget exceeded");
            self.next += 1;
            Ok(id)
        }
        fn send(&mut self, id: u32, opcode: u16, payload: &[u8], fd: Option<i32>) -> Result<()> {
            ensure!(payload.len() % 4 == 0 && payload.len() <= 65524, "invalid outgoing Wayland payload");
            let mut frame = words(&[id, ((payload.len() as u32 + 8) << 16) | u32::from(opcode)]);
            frame.extend_from_slice(payload);
            if let Some(fd) = fd {
                // Aligned storage large enough for one SCM_RIGHTS cmsg.
                let mut control = [0usize; 8];
                let space = unsafe { libc::CMSG_SPACE(std::mem::size_of::<i32>() as _) as usize };
                ensure!(space <= std::mem::size_of_val(&control), "ancillary storage too small");
                let mut iov = libc::iovec { iov_base: frame.as_mut_ptr().cast(), iov_len: frame.len() };
                let mut h: libc::msghdr = unsafe { std::mem::zeroed() };
                h.msg_iov = &mut iov;
                h.msg_iovlen = 1;
                h.msg_control = control.as_mut_ptr().cast();
                h.msg_controllen = space as _;
                // Safety: header, iovec, control and fd all live through sendmsg.
                let n = unsafe {
                    let c = libc::CMSG_FIRSTHDR(&h);
                    ensure!(!c.is_null(), "SCM_RIGHTS header unavailable");
                    (*c).cmsg_level = libc::SOL_SOCKET;
                    (*c).cmsg_type = libc::SCM_RIGHTS;
                    (*c).cmsg_len = libc::CMSG_LEN(std::mem::size_of::<i32>() as _) as _;
                    std::ptr::write_unaligned(libc::CMSG_DATA(c).cast::<i32>(), fd);
                    #[cfg(target_os = "linux")]
                    let flags = libc::MSG_NOSIGNAL;
                    #[cfg(not(target_os = "linux"))]
                    let flags = 0;
                    libc::sendmsg(self.sock.as_raw_fd(), &h, flags)
                };
                ensure!(n > 0 && n as usize <= frame.len(), "sendmsg failed: {}", std::io::Error::last_os_error());
                self.sock.write_all(&frame[n as usize..])?;
            } else {
                self.sock.write_all(&frame)?;
            }
            Ok(())
        }
        fn request(&mut self, id: u32, op: u16, p: &[u32]) -> Result<()> {
            self.send(id, op, &words(p), None)
        }
        fn events(&mut self) -> Result<Vec<(u32, u16, Vec<u8>)>> {
            let mut chunk = [0u8; 65536];
            match self.sock.read(&mut chunk) {
                Ok(0) => bail!("EOF during Wayland handshake"),
                Ok(n) => self.buf.extend_from_slice(&chunk[..n]),
                Err(e)
                    if matches!(
                        e.kind(),
                        std::io::ErrorKind::WouldBlock | std::io::ErrorKind::TimedOut | std::io::ErrorKind::Interrupted
                    ) => {}
                Err(e) => return Err(e.into()),
            };
            ensure!(self.buf.len() <= 131072, "Wayland receive budget exceeded");
            let mut out = vec![];
            let mut cursor = 0;
            while self.buf.len() - cursor >= 8 {
                let id = u32_at(&self.buf, cursor)?;
                let header = u32_at(&self.buf, cursor + 4)?;
                let size = (header >> 16) as usize;
                ensure!(size >= 8 && size % 4 == 0 && id != 0, "invalid Wayland frame length/id");
                if self.buf.len() - cursor < size {
                    break;
                }
                out.push((id, header as u16, self.buf[cursor + 8..cursor + size].to_vec()));
                cursor += size;
            }
            self.buf.drain(..cursor);
            Ok(out)
        }
    }
    fn owned_private_dir(path: &Path) -> Result<()> {
        let m = fs::symlink_metadata(path)?;
        ensure!(
            m.is_dir() && m.uid() == unsafe { libc::getuid() } && m.mode() & 0o077 == 0,
            "expected owned private directory: {}",
            path.display()
        );
        Ok(())
    }
    fn marker(dir: &Path, name: &str, text: &str) -> Result<()> {
        let mut file = OpenOptions::new().write(true).create_new(true).mode(0o600).open(dir.join(name))?;
        file.write_all(text.as_bytes())?;
        Ok(())
    }
    fn captured(dir: &Path, name: &str) -> Result<bool> {
        let path = dir.join(name);
        let m = match fs::symlink_metadata(&path) {
            Ok(m) => m,
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok(false),
            Err(e) => return Err(e.into()),
        };
        ensure!(m.is_file() && m.uid() == unsafe { libc::getuid() } && m.len() == 2, "invalid handshake marker {name}");
        let mut f = OpenOptions::new().read(true).custom_flags(libc::O_NOFOLLOW).open(path)?;
        let mut token = [0; 2];
        f.read_exact(&mut token)?;
        ensure!(&token == b"ok", "invalid handshake token {name}");
        Ok(true)
    }
    struct Client {
        wire: Wire,
        registry: u32,
        sync_cb: u32,
        globals: HashMap<String, (u32, u32)>,
        synced: bool,
        wm: u32,
        xdg: u32,
        top: u32,
        surf: u32,
        shm: u32,
        touch: u32,
        configured: bool,
        dims: (u32, u32),
        baseline: Option<(u32, u32)>,
        pending_dims: Option<(u32, u32)>,
        accept_touch: bool,
        active: HashSet<u32>,
        moved: HashSet<u32>,
        completed: HashSet<u32>,
        buffers: HashSet<u32>,
        released: HashSet<u32>,
        receipt: Receipt,
    }
    impl Client {
        fn bind(&mut self, name: &str, max: u32) -> Result<u32> {
            let &(n, v) = self.globals.get(name).with_context(|| format!("missing required Wayland global: {name}"))?;
            let id = self.wire.alloc()?;
            let mut p = words(&[n]);
            p.extend(pack_string(name));
            p.extend(words(&[v.min(max), id]));
            self.wire.send(self.registry, 0, &p, None)?;
            Ok(id)
        }
        fn pump(&mut self) -> Result<()> {
            for (id, op, p) in self.wire.events()? {
                if id == 1 && op == 0 {
                    bail!("wl_display.error obj={} code={}: {}", u32_at(&p, 0)?, u32_at(&p, 4)?, string(&p, 8)?.0)
                }
                if id == self.registry && op == 0 {
                    let n = u32_at(&p, 0)?;
                    let (name, end) = string(&p, 4)?;
                    let version = u32_at(&p, end)?;
                    ensure!(version > 0 && self.receipt.globals.len() < 1024, "invalid/global event budget");
                    self.globals.entry(name.clone()).or_insert((n, version));
                    self.receipt.globals.push(json!({"name":n,"interface":name,"version":version}));
                } else if id == self.sync_cb && op == 0 {
                    self.synced = true;
                } else if id == self.wm && op == 0 {
                    self.wire.request(id, 3, &[u32_at(&p, 0)?])?;
                } else if id == self.xdg && op == 0 {
                    self.wire.request(id, 4, &[u32_at(&p, 0)?])?;
                    self.configured = true;
                    if let Some(dims) = self.pending_dims.take() {
                        self.dims = dims;
                        if self.baseline.is_some_and(|b| b != dims) {
                            self.receipt.saw_host_resize_configure = true;
                        }
                    }
                } else if id == self.top && op == 0 {
                    let w = u32_at(&p, 0)? as i32;
                    let h = u32_at(&p, 4)? as i32;
                    ensure!(self.receipt.configures.len() < 4096, "configure event budget");
                    self.receipt.configures.push(json!({"w":w,"h":h,"ts":now()}));
                    if w > 0 && h > 0 {
                        self.pending_dims = Some((w as u32, h as u32));
                    }
                } else if id == self.touch && self.accept_touch {
                    ensure!(self.receipt.touch_events.len() < 4096, "touch event budget");
                    match op {
                        0 => {
                            let s = u32_at(&p, 8)?;
                            ensure!(s == self.surf, "touch routed to wrong surface");
                            let tid = u32_at(&p, 12)?;
                            ensure!(self.active.insert(tid), "duplicate touch down");
                            self.receipt.saw_touch_down = true;
                            self.receipt.touch_events.push(json!({"type":"down","ts":u32_at(&p,4)?,"id":tid,"x":(u32_at(&p,16)? as i32) as f64/256.,"y":(u32_at(&p,20)? as i32) as f64/256.}));
                        }
                        1 => {
                            let tid = u32_at(&p, 8)?;
                            if self.active.remove(&tid) && self.moved.remove(&tid) {
                                self.completed.insert(tid);
                            }
                            self.receipt.saw_touch_up = true;
                            self.receipt.touch_events.push(json!({"type":"up","ts":u32_at(&p,4)?,"id":tid}));
                        }
                        2 => {
                            let tid = u32_at(&p, 4)?;
                            if self.active.contains(&tid) {
                                self.moved.insert(tid);
                            }
                            self.receipt.saw_touch_motion = true;
                            self.receipt.touch_events.push(json!({"type":"motion","ts":u32_at(&p,0)?,"id":tid,"x":(u32_at(&p,8)? as i32) as f64/256.,"y":(u32_at(&p,12)? as i32) as f64/256.}));
                        }
                        4 => {
                            self.active.clear();
                            self.moved.clear();
                        }
                        _ => {}
                    }
                } else if self.buffers.contains(&id) && op == 0 {
                    ensure!(self.released.insert(id), "duplicate buffer release");
                    self.receipt.buffers_released.push(json!({"buffer_id":id,"ts":now()}));
                }
            }
            Ok(())
        }
        fn wait(&mut self, seconds: u64, stage: &str, cond: impl Fn(&Self) -> Result<bool>) -> Result<()> {
            let deadline = Instant::now() + Duration::from_secs(seconds);
            while Instant::now() < deadline {
                if cond(self)? {
                    return Ok(());
                }
                self.pump().with_context(|| format!("during {stage}"))?;
            }
            ensure!(cond(self)?, "timeout during {stage}");
            Ok(())
        }
        fn submit(&mut self, dir: &Path, label: &str, rgb: [u8; 3], dims: (u32, u32), phase: &str) -> Result<()> {
            ensure!(
                fs::symlink_metadata(dir.join(format!("{phase}_captured")))
                    .is_err_and(|e| e.kind() == std::io::ErrorKind::NotFound),
                "stale capture marker {phase}"
            );
            let (w, h) = dims;
            ensure!(w > 0 && w <= 1024 && h > 0 && h <= 1024, "invalid frame dimensions");
            let stride = w * 4;
            let size = stride * h;
            let pool = self.wire.alloc()?;
            let buffer = self.wire.alloc()?;
            let name = dir.join(format!("shm-{pool}"));
            let mut f = OpenOptions::new().read(true).write(true).create_new(true).mode(0o600).open(&name)?;
            fs::remove_file(&name)?;
            f.set_len(u64::from(size))?;
            let pixel = u32::from_be_bytes([255, rgb[0], rgb[1], rgb[2]]).to_ne_bytes();
            let row = pixel.repeat(w as usize);
            for _ in 0..h {
                f.write_all(&row)?;
            }
            self.wire.send(self.shm, 0, &words(&[pool, size]), Some(f.as_raw_fd()))?;
            self.buffers.insert(buffer);
            self.wire.request(pool, 0, &[buffer, 0, w, h, stride, 1])?;
            self.wire.request(self.surf, 1, &[buffer, 0, 0])?;
            self.wire.request(self.surf, 2, &[0, 0, w, h])?;
            self.wire.request(self.surf, 6, &[])?;
            self.wire.request(pool, 1, &[])?;
            self.receipt.frames_sent.push(json!({"label":label,"buffer_id":buffer,"w":w,"h":h,"rgb":rgb,"ts":now()}));
            let token = if phase == "blue" { format!("{w}x{h}") } else { "ok".into() };
            marker(dir, &format!("{phase}_ready"), &token)?;
            self.wait(15, &format!("{phase} capture"), |_| captured(dir, &format!("{phase}_captured")))
        }
    }
    pub fn run() -> Result<()> {
        let args = Args::parse();
        ensure!((1..=1024).contains(&args.width) && (1..=1024).contains(&args.height), "invalid initial dimensions");
        owned_private_dir(&args.sync_dir)?;
        owned_private_dir(args.out.parent().context("receipt parent required")?)?;
        owned_private_dir(args.socket.parent().context("socket parent required")?)?;
        let m = fs::symlink_metadata(&args.socket)?;
        ensure!(m.file_type().is_socket() && m.uid() == unsafe { libc::getuid() }, "expected owned socket");
        ensure!(
            fs::symlink_metadata(&args.out).is_err_and(|e| e.kind() == std::io::ErrorKind::NotFound),
            "receipt path must be new"
        );
        let mut wire = Wire::connect(&args.socket)?;
        let registry = wire.alloc()?;
        let sync_cb = wire.alloc()?;
        wire.request(1, 1, &[registry])?;
        wire.request(1, 0, &[sync_cb])?;
        let initial = (args.width, args.height);
        let mut c = Client {
            wire,
            registry,
            sync_cb,
            globals: HashMap::new(),
            synced: false,
            wm: 0,
            xdg: 0,
            top: 0,
            surf: 0,
            shm: 0,
            touch: 0,
            configured: false,
            dims: initial,
            baseline: None,
            pending_dims: None,
            accept_touch: false,
            active: HashSet::new(),
            moved: HashSet::new(),
            completed: HashSet::new(),
            buffers: HashSet::new(),
            released: HashSet::new(),
            receipt: Receipt::new(&args),
        };
        c.wait(5, "registry sync", |c| Ok(c.synced))?;
        c.receipt.globals_count = c.receipt.globals.len();
        let comp = c.bind("wl_compositor", 4)?;
        c.shm = c.bind("wl_shm", 1)?;
        c.wm = c.bind("xdg_wm_base", 2)?;
        let seat = c.bind("wl_seat", 5)?;
        c.touch = c.wire.alloc()?;
        c.wire.request(seat, 2, &[c.touch])?;
        c.surf = c.wire.alloc()?;
        c.wire.request(comp, 0, &[c.surf])?;
        c.xdg = c.wire.alloc()?;
        c.wire.request(c.wm, 2, &[c.xdg, c.surf])?;
        c.top = c.wire.alloc()?;
        c.wire.request(c.xdg, 1, &[c.top])?;
        c.wire.send(c.top, 2, &pack_string("Wawona 037 Handshake"), None)?;
        c.wire.request(c.surf, 6, &[])?;
        c.wait(5, "initial xdg configure", |c| Ok(c.configured))?;
        let dir = &args.sync_dir;
        if args.mode == Mode::Restart {
            c.submit(dir, "purple_restart", [165, 75, 225], initial, "purple")?;
        } else {
            c.submit(dir, "red_initial", [235, 52, 52], initial, "red")?;
            c.accept_touch = true;
            marker(dir, "touch_ready", "ok")?;
            c.wait(15, "causal touch down/motion/up", |c| Ok(!c.completed.is_empty()))?;
            c.submit(dir, "green_after_touch", [40, 200, 90], initial, "green")?;
            c.wait(15, "rotation request", |_| captured(dir, "rotate_request"))?;
            c.baseline = Some(c.dims);
            c.receipt.saw_host_resize_configure = false;
            marker(dir, "rotate_ready", "ok")?;
            c.wait(15, "host rotation configure", |c| {
                Ok(captured(dir, "rotated")? && c.receipt.saw_host_resize_configure)
            })?;
            c.submit(dir, "blue_after_rotate", [45, 110, 245], (c.dims.0.min(1024), c.dims.1.min(1024)), "blue")?;
        }
        c.wait(5, "all buffer releases", |c| Ok(c.released == c.buffers))?;
        c.receipt.finished_at = now();
        let mut out = OpenOptions::new().write(true).create_new(true).mode(0o600).open(&args.out)?;
        serde_json::to_writer_pretty(&mut out, &c.receipt)?;
        out.write_all(b"\n")?;
        out.sync_all()?;
        println!(
            "Wayland handshake: {} frames, {} releases",
            c.receipt.frames_sent.len(),
            c.receipt.buffers_released.len()
        );
        Ok(())
    }
    #[cfg(test)]
    mod tests {
        use super::*;
        use std::os::unix::fs::FileExt;
        fn pair() -> (Wire, UnixStream) {
            let (a, b) = UnixStream::pair().unwrap();
            a.set_read_timeout(Some(Duration::from_millis(20))).unwrap();
            b.set_read_timeout(Some(Duration::from_secs(1))).unwrap();
            (Wire { sock: a, buf: vec![], next: 2 }, b)
        }
        #[test]
        fn fragmented_and_malformed_frames() {
            let (mut wire, mut peer) = pair();
            let frame = words(&[7, (12 << 16) | 3, 42]);
            peer.write_all(&frame[..6]).unwrap();
            assert!(wire.events().unwrap().is_empty());
            peer.write_all(&frame[6..]).unwrap();
            assert_eq!(wire.events().unwrap(), vec![(7, 3, words(&[42]))]);
            peer.write_all(&words(&[7, 4 << 16])).unwrap();
            assert!(wire.events().unwrap_err().to_string().contains("invalid Wayland frame"));
        }
        #[test]
        fn bounded_strings() {
            let text = pack_string("wl_compositor");
            assert_eq!(string(&text, 0).unwrap(), ("wl_compositor".into(), text.len()));
            assert!(string(&text[..text.len() - 1], 0).is_err());
            assert!(string(&words(&[u32::MAX]), 0).is_err());
            assert!(string(&[4, 0, 0, 0, 1, 0, 2, 0], 0).is_err());
        }
        #[test]
        fn real_scm_rights_transfers_exact_bytes() {
            let (mut wire, peer) = pair();
            let name = std::env::temp_dir().join(format!("wwn-test-fd-{}", std::process::id()));
            let mut f = OpenOptions::new().read(true).write(true).create_new(true).mode(0o600).open(&name).unwrap();
            fs::remove_file(name).unwrap();
            let pixels = [52, 52, 235, 255, 90, 200, 40, 255];
            f.write_all(&pixels).unwrap();
            wire.send(7, 0, &words(&[8, 8]), Some(f.as_raw_fd())).unwrap();
            drop(f);
            let mut bytes = [0u8; 16];
            let mut iov = libc::iovec { iov_base: bytes.as_mut_ptr().cast(), iov_len: bytes.len() };
            let mut control = [0usize; 8];
            let mut h: libc::msghdr = unsafe { std::mem::zeroed() };
            h.msg_iov = &mut iov;
            h.msg_iovlen = 1;
            h.msg_control = control.as_mut_ptr().cast();
            h.msg_controllen = std::mem::size_of_val(&control) as _;
            let n = unsafe { libc::recvmsg(peer.as_raw_fd(), &mut h, 0) };
            assert!(n > 0);
            assert_eq!(h.msg_flags & libc::MSG_CTRUNC, 0);
            let received = unsafe {
                let c = libc::CMSG_FIRSTHDR(&h);
                assert!(!c.is_null());
                assert_eq!((*c).cmsg_level, libc::SOL_SOCKET);
                assert_eq!((*c).cmsg_type, libc::SCM_RIGHTS);
                let fd = std::ptr::read_unaligned(libc::CMSG_DATA(c).cast::<i32>());
                assert!(fd >= 0);
                std::fs::File::from_raw_fd(fd)
            };
            let mut actual = [0u8; 8];
            received.read_exact_at(&mut actual, 0).unwrap();
            assert_eq!(actual, pixels);
        }
    }
}
#[cfg(unix)]
fn main() -> anyhow::Result<()> {
    unix::run()
}
#[cfg(not(unix))]
fn main() -> anyhow::Result<()> {
    anyhow::bail!("Apple native Wayland proof requires a Unix host")
}
