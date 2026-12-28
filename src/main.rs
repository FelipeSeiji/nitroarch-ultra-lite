mod archive;
#[allow(dead_code)]
mod display;
use archive::{create, scan, Action, Index, CANCEL};
use display::*;
use std::{
    env,
    io::{self, Read, Write},
    os::unix::{ffi::OsStringExt, io::AsRawFd, net::UnixStream},
    path::{Path, PathBuf},
    process::Command,
    sync::atomic::Ordering,
};
use x11_dl::{keysym::*, xlib::*};
const HELP:&str="NitroArch Ultra Lite\nnitroarch [pacote]\nnitroarch -l pacote\nnitroarch -t pacote\nnitroarch -x pacote pasta-nova\nnitroarch -c novo.zip item...  (.zip, .tar, .tar.gz)\nnitroarch add|delete ZIP itens...\nnitroarch extract pasta pacotes...\nnitroarch --edit";
fn main() {
    unsafe {
        libc::setlocale(libc::LC_CTYPE, c"".as_ptr());
    }
    if let Err(e) = run() {
        eprintln!("NitroArch: {e}");
        std::process::exit(1)
    }
}
fn run() -> io::Result<()> {
    let args: Vec<PathBuf> = env::args_os().skip(1).map(PathBuf::from).collect();
    if args.is_empty()
        && env::args_os().next().is_some_and(|v| {
            Path::new(&v)
                .file_name()
                .is_some_and(|s| s == "nitroarch-plus")
        })
    {
        return edit::choose();
    }
    let opt = args.first().and_then(|s| s.to_str()).unwrap_or("");
    let index = match (opt, args.len()) {
        ("--help" | "-h", _) => {
            println!("{HELP}");
            return Ok(());
        }
        ("--version", _) => {
            println!("NitroArch Ultra Lite 0.1.4");
            return Ok(());
        }
        ("add" | "delete" | "extract", 3..) => return edit::run(opt, &args[1], &args[2..]),
        ("--edit", 1) => return edit::choose(),
        ("-l", 2) => {
            scan(&args[1], Action::Print)?;
            return Ok(());
        }
        ("-t", 2) => scan(&args[1], Action::Test)?,
        ("-x", 3) => scan(&args[1], Action::Extract(&args[2]))?,
        ("-c", 3..) => return create(&args[1], &args[2..]),
        (_, 0 | 1) if !opt.starts_with('-') => return unsafe { gui(args.into_iter().next()) },
        _ => return Err(io::Error::other(HELP)),
    };
    println!("OK · {} entradas · {} bytes", index.count, index.bytes);
    Ok(())
}

mod fonts;
struct Canvas {
    d: *mut Display,
    w: Window,
    g: GC,
    fonts: fonts::Fonts,
    width: i32,
    height: i32,
}
const BG: u32 = 0x101920;
const TEAL: u32 = 0x63e2bc;
const WHITE: u32 = 0xe8f0f4;
const MUTED: u32 = 0xa0b4c3;
impl Canvas {
    fn rect(&self, x: i32, y: i32, w: i32, h: i32, color: u32) {
        unsafe {
            XSetForeground(self.d, self.g, color as _);
            XFillRectangle(self.d, self.w, self.g, x, y, w.max(1) as _, h.max(1) as _);
        }
    }
    fn text(&self, x: i32, y: i32, msg: &str, col: u32, bold: bool) {
        unsafe { self.fonts.draw(x, y, msg, col, bold) }
    }
    fn visible(&self) -> usize {
        ((self.height - 180) / 26).max(1) as usize
    }
    fn paint(&self, state: &State, busy: bool, rows_only: bool) {
        let width = self.width;
        // Draw only the visible rows. Keep work independent of total member count.
        if !rows_only {
            self.rect(0, 0, width, self.height, BG);
            self.rect(0, 0, width, 48, 0x17252f);
            self.rect(18, 14, 5, 20, TEAL);
            self.text(33, 30, "NitroArch", WHITE, true);
            self.text(130, 30, "ULTRA LITE", TEAL, false);
            if !busy {
                self.text(258, 30, "Editar ZIP / Extrair em lote   F6", WHITE, false);
            }
            if busy {
                self.text(258, 30, "Esc   Cancelar", 0xffc577, true)
            }
            for (i, label) in [
                "Abrir   O",
                "Criar   N",
                "De pasta   P",
                "Extrair   X",
                "Testar   T",
            ]
            .iter()
            .enumerate()
            {
                let x = 16 + i as i32 * 136;
                let off = busy || i >= 3 && state.path.is_none();
                self.rect(
                    x,
                    60,
                    128,
                    35,
                    if off {
                        0x1b2831
                    } else if i == 0 {
                        TEAL
                    } else {
                        0x253b49
                    },
                );
                self.text(
                    x + 12,
                    83,
                    label,
                    if off {
                        0x8295a0
                    } else if i == 0 {
                        BG
                    } else {
                        WHITE
                    },
                    true,
                );
            }
            self.text(
                18,
                121,
                &state
                    .path
                    .as_deref()
                    .and_then(Path::file_name)
                    .unwrap_or_default()
                    .to_string_lossy(),
                TEAL,
                true,
            );
            self.rect(width - 151, 100, 151, 28, BG);
            self.text(width - 135, 121, "TAMANHO", MUTED, false);
            if state.path.is_none() && !busy && self.height > 320 {
                self.text(32, 183, "Abra um pacote ou crie um novo", WHITE, true);
                self.text(
                    32,
                    218,
                    "N   Selecione arquivos para compactar",
                    MUTED,
                    false,
                );
                self.text(32, 245, "P   Compacte uma pasta inteira", MUTED, false);
                self.text(32, 289, "ZIP    /    TAR    /    TAR.GZ", TEAL, true);
            }
        }
        let mut start = state
            .scroll
            .checked_sub(1)
            .and_then(|i| state.index.rows.get(i))
            .map_or(0, |r| *r as usize);
        for (i, (end, n)) in state
            .index
            .rows
            .iter()
            .zip(&state.index.sizes)
            .skip(state.scroll)
            .take(self.visible())
            .enumerate()
        {
            let name = &state.index.names[start..*end as usize];
            start = *end as usize;
            let y = 133 + 26 * i as i32;
            let bg = if i % 2 == 0 { 0x17252f } else { BG };
            self.rect(12, y, width - 24, 26, bg);
            self.text(20, y + 18, name, if *n < 0 { TEAL } else { WHITE }, false);
            self.rect(width - 151, y, 139, 26, bg);
            self.text(
                width - 135,
                y + 18,
                &if *n < 0 {
                    "Pasta".into()
                } else {
                    human(*n as u64)
                },
                MUTED,
                false,
            );
        }
        if !rows_only {
            self.rect(0, self.height - 40, width, 40, 0x1d303a);
            self.text(
                16,
                self.height - 15,
                &state.msg,
                if state.failed { 0xffad89 } else { TEAL },
                true,
            );
        }
        unsafe {
            XFlush(self.d);
        }
    }
}
fn human(n: u64) -> String {
    let mut value = n;
    let mut unit = 0;
    while value >= 1024 && unit < 4 {
        value /= 1024;
        unit += 1
    }
    format!("{} {}", value, ["B", "KiB", "MiB", "GiB", "TiB"][unit])
}
#[derive(Default)]
struct State {
    path: Option<PathBuf>,
    index: Index,
    scroll: usize,
    msg: String,
    failed: bool,
}
enum Task {
    Open(PathBuf),
    Create(bool),
    Choose,
    Extract(PathBuf),
    Test(PathBuf),
}
fn dialog(args: &[&str]) -> io::Result<Vec<PathBuf>> {
    let picker = env::current_exe()?.with_file_name("nitro-dialog");
    let local = matches!(
        args.first(),
        Some(&"--getopenfilename" | &"--getexistingdirectory" | &"--getsavefilename")
    ) && picker.is_file();
    let mut cmd = if local {
        Command::new(picker)
    } else {
        let mut cmd = Command::new("kdialog");
        cmd.args(["--title", "NitroArch Ultra Lite"]);
        cmd
    };
    let mut child = cmd
        .args(args)
        .stdout(std::process::Stdio::piped())
        .spawn()
        .map_err(|_| io::Error::other("Instale kdialog para usar o seletor"))?;
    let mut out = Vec::new();
    let read = child.stdout.take().unwrap().read_to_end(&mut out);
    let status = child.wait()?;
    read?;
    if CANCEL.load(Ordering::Relaxed) || !status.success() {
        return Err(io::Error::other("Operação cancelada"));
    }
    let paths: Vec<_> = out
        .split(|b| *b == 10)
        .filter(|p| !p.is_empty())
        .map(|p| PathBuf::from(std::ffi::OsString::from_vec(p.to_vec())))
        .collect();
    if paths.is_empty() {
        return Err(io::Error::other("Nenhum arquivo escolhido"));
    }
    Ok(paths)
}
type Answer = io::Result<(Option<(PathBuf, Index)>, String)>;
fn execute(task: Task) -> Answer {
    let path = match task {
        Task::Open(p) => p,
        Task::Choose => dialog(&["--getopenfilename"])?.remove(0),
        Task::Create(dir) => {
            let paths = if dir {
                dialog(&["--getexistingdirectory"])?
            } else {
                dialog(&["--getopenfilename", ".", "*", "--multiple", "--separate"])?
            };
            let mut out = dialog(&["--getsavefilename", "pacote.zip"])?.remove(0);
            if out.extension().is_none() {
                out.set_extension("zip");
            }
            create(&out, &paths)?;
            out
        }
        Task::Test(p) => {
            let a = scan(&p, Action::Test)?;
            return Ok((None, format!("Leitura concluída · {} entradas", a.count)));
        }
        Task::Extract(p) => {
            let parent = dialog(&["--getexistingdirectory"])?.remove(0);
            let mut leaf = p.file_name().unwrap_or_default().to_owned();
            leaf.push(".extraido");
            let mut out = parent.join(&leaf);
            for i in 2..=999 {
                if !out.try_exists()? {
                    break;
                }
                let mut alt = leaf.clone();
                alt.push(format!("-{i}"));
                out = parent.join(alt);
            }
            let a = scan(&p, Action::Extract(&out))?;
            return Ok((None, format!("{} entradas em {}", a.count, out.display())));
        }
    };
    let a = scan(&path, Action::List)?;
    let msg = format!(
        "{} entradas   ·   {}   ·   {}",
        a.count,
        human(a.bytes),
        if a.count > a.rows.len() {
            format!("Prévia limitada a {} itens", a.rows.len())
        } else {
            "Setas  Rolar     Q  Sair".into()
        }
    );
    Ok((Some((path, a)), msg))
}
#[allow(non_upper_case_globals)]
unsafe fn gui(start: Option<PathBuf>) -> io::Result<()> {
    let d = XOpenDisplay(std::ptr::null());
    if d.is_null() {
        return Err(io::Error::other("DISPLAY indisponível"));
    }
    let s = XDefaultScreen(d);
    let w = XCreateSimpleWindow(d, XRootWindow(d, s), 0, 0, 780, 508, 0, 0, BG as _);
    XStoreName(d, w, c"NitroArch Ultra Lite".as_ptr());
    let mut close = XInternAtom(d, c"WM_DELETE_WINDOW".as_ptr(), 0);
    XSetWMProtocols(d, w, &mut close, 1);
    XSelectInput(
        d,
        w,
        ExposureMask | KeyPressMask | StructureNotifyMask | ButtonPressMask,
    );
    let mut canvas = Canvas {
        d,
        w,
        g: XCreateGC(d, w, 0, std::ptr::null_mut()),
        fonts: fonts::Fonts::new(d, w, XDefaultVisual(d, s))?,
        width: 780,
        height: 508,
    };
    XMapWindow(d, w);
    let mut state = State {
        msg: "O  Abrir     N  Novo     Q  Sair".into(),
        ..State::default()
    };
    let (mut rx, tx) = UnixStream::pair()?;
    let mut job = None::<std::thread::JoinHandle<Answer>>;
    let mut next = start.map(Task::Open);
    let mut quit = false;
    let mut dirty = true;
    let mut scrolled = false;
    let mut pressure = 0;
    let mut queued = 0;
    let mut recently_painted = false;
    loop {
        if let Some(task) = next.take() {
            if matches!(task, Task::Open(_) | Task::Choose | Task::Create(_)) {
                state.index = Index::default();
                state.path = None;
                state.scroll = 0;
            }
            state.msg = "Aguarde…".into();
            state.failed = false;
            dirty = true;
            CANCEL.store(false, Ordering::Relaxed);
            let mut notify = tx.try_clone()?;
            job = Some(std::thread::spawn(move || {
                let r = execute(task);
                let _ = notify.write_all(&[1]);
                r
            }));
        }
        queued += 1;
        let empty = XPending(d) == 0;
        if empty || queued >= if pressure != 0 { 384 } else { 128 } {
            queued = 0;
            if dirty || scrolled {
                pressure = adaptive::pressure();
                // Scrolling changes all visible rows, but not the title or toolbar.
                canvas.paint(&state, job.is_some(), !dirty && canvas.height >= 200);
                scrolled = false;
                recently_painted = true;
                dirty = false;
            }
            if !empty {
                continue;
            }
            // Sleep until X11 input or a worker completion. No polling timer.
            let mut fds = [XConnectionNumber(d), rx.as_raw_fd()].map(|fd| libc::pollfd {
                fd,
                events: libc::POLLIN,
                revents: 0,
            });
            let timeout = if recently_painted && job.is_none() {
                if pressure & 1 != 0 {
                    250
                } else if pressure & 2 != 0 {
                    2400
                } else {
                    1200
                }
            } else {
                -1
            };
            let ready = libc::poll(fds.as_mut_ptr(), 2, timeout);
            if ready == 0 {
                recently_painted = false;
                release_idle();
                continue;
            }
            if ready < 0 {
                let e = io::Error::last_os_error();
                if e.kind() == io::ErrorKind::Interrupted {
                    continue;
                }
                return Err(e);
            }
            if fds[1].revents != 0 {
                rx.read_exact(&mut [0])?;
                let r = job.take().unwrap().join().unwrap();
                if quit {
                    break;
                }
                match r {
                    Ok((data, msg)) => {
                        if let Some((p, index)) = data {
                            state.index = index;
                            state.path = Some(p);
                            state.scroll = 0
                        }
                        state.msg = msg
                    }
                    Err(e) => {
                        state.failed = true;
                        state.msg = e.to_string()
                    }
                }
                dirty = true;
                continue;
            }
            if XPending(d) == 0 {
                continue;
            }
        }
        let mut ev: XEvent = std::mem::zeroed();
        XNextEvent(d, &mut ev);
        let k = match ev.get_type() {
            ConfigureNotify => {
                if (canvas.width, canvas.height) == (ev.configure.width, ev.configure.height) {
                    continue;
                }
                canvas.width = ev.configure.width;
                canvas.height = ev.configure.height;
                dirty = true;
                continue;
            }
            Expose => {
                dirty = true;
                continue;
            }
            ClientMessage if ev.client_message.data.get_long(0) == close as _ => XK_q,
            KeyPress => XLookupKeysym(&mut ev.key, 0) as u32,
            ButtonPress
                if ev.button.button == 1
                    && (250..535).contains(&ev.button.x)
                    && ev.button.y < 48 =>
            {
                XK_F6
            }
            ButtonPress => match ev.button.button {
                4 => XK_Up,
                5 => XK_Down,
                1 if (60..95).contains(&ev.button.y) && ev.button.x >= 16 => {
                    *([XK_o, XK_n, XK_p, XK_x, XK_t]
                        .get(((ev.button.x - 16) / 136) as usize)
                        .unwrap_or(&0))
                }
                _ => continue,
            },
            _ => continue,
        };
        if job.is_some() {
            if k == XK_q || k == XK_Escape {
                quit |= k == XK_q;
                CANCEL.store(true, Ordering::Relaxed);
                state.msg = "Cancelando… Feche o seletor se estiver aberto.".into();
                dirty = true
            }
            continue;
        }
        let max = state.index.rows.len().saturating_sub(canvas.visible());
        let prev = state.scroll;
        match k {
            XK_q | XK_Escape => break,
            XK_F6 => {
                CANCEL.store(false, Ordering::Relaxed);
                match edit::choose() {
                    Ok(()) => {
                        state.failed = false;
                        state.msg = "Operação concluída".into();
                        if let Some(p) = state.path.clone() {
                            next = Some(Task::Open(p));
                        }
                    }
                    Err(e) => {
                        state.failed = true;
                        state.msg = e.to_string();
                    }
                }
                dirty = true;
            }
            XK_o => next = Some(Task::Choose),
            XK_n | XK_p => next = Some(Task::Create(k == XK_p)),
            XK_t | XK_x => {
                if let Some(p) = state.path.clone() {
                    next = Some(if k == XK_t {
                        Task::Test(p)
                    } else {
                        Task::Extract(p)
                    })
                }
            }
            XK_Up => state.scroll = state.scroll.saturating_sub(3),
            XK_Down => state.scroll += 3,
            XK_Page_Up => state.scroll = state.scroll.saturating_sub(canvas.visible()),
            XK_Page_Down => state.scroll += canvas.visible(),
            XK_Home => state.scroll = 0,
            XK_End => state.scroll = max,
            _ => continue,
        }
        state.scroll = state.scroll.min(max);
        scrolled |= prev != state.scroll;
    }
    XFreeGC(d, canvas.g);
    XCloseDisplay(d);
    Ok(())
}

// Drop clean executable mappings once per pause, after background work ends.
unsafe fn release_idle() {
    if env::var_os("LD_PRELOAD").is_some() || env::var_os("LD_AUDIT").is_some() {
        return;
    }
    let Ok(status) = std::fs::read_to_string("/proc/self/status") else {
        return;
    };
    if !status.lines().any(|s| {
        s.strip_prefix("TracerPid:")
            .is_some_and(|v| v.trim() == "0")
    }) {
        return;
    }
    drop(status);
    #[cfg(target_env = "gnu")]
    libc::malloc_trim(0);
    unsafe extern "C" fn drop_code(
        ptr: *mut libc::dl_phdr_info,
        _: usize,
        _: *mut libc::c_void,
    ) -> i32 {
        let obj = &*ptr;
        if obj.dlpi_name.is_null() {
            return 0;
        }
        let path = std::ffi::CStr::from_ptr(obj.dlpi_name).to_bytes();
        if !(path.is_empty() || path.starts_with(b"/lib/") || path.starts_with(b"/usr/lib/")) {
            return 0;
        }
        let page = libc::sysconf(libc::_SC_PAGESIZE);
        if page <= 0 {
            return 0;
        }
        let page = page as usize;
        for n in 0..obj.dlpi_phnum as usize {
            let ph = &*obj.dlpi_phdr.add(n);
            if ph.p_type != libc::PT_LOAD
                || (ph.p_flags != libc::PF_R && ph.p_flags != (libc::PF_R | libc::PF_X))
                || ph.p_memsz != ph.p_filesz
            {
                continue;
            }
            let base = (obj.dlpi_addr + ph.p_vaddr) as usize;
            let lo = base.next_multiple_of(page) + if ph.p_offset == 0 { page } else { 0 };
            let hi = (base + ph.p_filesz as usize) / page * page;
            if hi > lo {
                libc::madvise(lo as *mut _, hi - lo, libc::MADV_DONTNEED);
            }
        }
        0
    }
    libc::dl_iterate_phdr(Some(drop_code), std::ptr::null_mut());
}

// Local ZIP operations. Modify a private copy, validate and only then replace.
mod edit {
    use super::*;
    use std::{
        ffi::{c_char, c_void, CString},
        fs,
        os::unix::{ffi::OsStrExt, fs::DirBuilderExt},
    };
    type Ptr = *mut c_void;
    struct Library(Ptr);
    impl Drop for Library {
        fn drop(&mut self) {
            unsafe {
                libc::dlclose(self.0);
            }
        }
    }
    impl Library {
        unsafe fn get(&self, name: &std::ffi::CStr) -> io::Result<Ptr> {
            let p = libc::dlsym(self.0, name.as_ptr());
            if p.is_null() {
                Err(io::Error::other("Símbolo libzip ausente"))
            } else {
                Ok(p)
            }
        }
    }
    struct Staging(PathBuf);
    impl Drop for Staging {
        fn drop(&mut self) {
            let _ = fs::remove_file(self.0.join("draft.zip"));
            let _ = fs::remove_dir(&self.0);
        }
    }
    struct Archive(Ptr, unsafe extern "C" fn(Ptr));
    impl Drop for Archive {
        fn drop(&mut self) {
            unsafe { (self.1)(self.0) }
        }
    }
    fn update(path: &Path, items: &[PathBuf], delete: bool) -> io::Result<()> {
        use std::os::unix::fs::MetadataExt;
        let before = path.symlink_metadata()?;
        if !before.is_file()
            || !path
                .extension()
                .is_some_and(|s| s.eq_ignore_ascii_case("zip"))
        {
            return Err(io::Error::other("Escolha um ZIP regular"));
        }
        let parent = path.parent().unwrap_or(Path::new("."));
        let dir = parent.join(format!(
            ".nitroarch-{}-{}",
            std::process::id(),
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .unwrap_or_default()
                .as_nanos()
        ));
        fs::DirBuilder::new().mode(0o700).create(&dir)?;
        let staging = Staging(dir);
        let draft = staging.0.join("draft.zip");
        fs::copy(path, &draft)?;
        let cname = CString::new(draft.as_os_str().as_bytes())?;
        unsafe {
            let raw = libc::dlopen(c"libzip.so.5".as_ptr(), libc::RTLD_NOW | libc::RTLD_LOCAL);
            if raw.is_null() {
                return Err(io::Error::other("Biblioteca libzip.so.5 indisponível"));
            }
            let lib = Library(raw);
            let zip_open: unsafe extern "C" fn(
                name: *const c_char,
                flags: i32,
                err: *mut i32,
            ) -> Ptr = std::mem::transmute(lib.get(c"zip_open")?);
            let zip_close: unsafe extern "C" fn(z: Ptr) -> i32 =
                std::mem::transmute(lib.get(c"zip_close")?);
            let zip_discard: unsafe extern "C" fn(z: Ptr) =
                std::mem::transmute(lib.get(c"zip_discard")?);
            let zip_name_locate: unsafe extern "C" fn(
                z: Ptr,
                name: *const c_char,
                flags: u32,
            ) -> i64 = std::mem::transmute(lib.get(c"zip_name_locate")?);
            let zip_delete: unsafe extern "C" fn(z: Ptr, index: u64) -> i32 =
                std::mem::transmute(lib.get(c"zip_delete")?);
            let zip_set_archive_flag: unsafe extern "C" fn(z: Ptr, flag: u32, value: i32) -> i32 =
                std::mem::transmute(lib.get(c"zip_set_archive_flag")?);
            let zip_source_file: unsafe extern "C" fn(
                z: Ptr,
                path: *const c_char,
                start: u64,
                len: i64,
            ) -> Ptr = std::mem::transmute(lib.get(c"zip_source_file")?);
            let zip_source_free: unsafe extern "C" fn(src: Ptr) =
                std::mem::transmute(lib.get(c"zip_source_free")?);
            let zip_file_add: unsafe extern "C" fn(
                z: Ptr,
                name: *const c_char,
                src: Ptr,
                flags: u32,
            ) -> i64 = std::mem::transmute(lib.get(c"zip_file_add")?);
            let z = zip_open(cname.as_ptr(), 0, std::ptr::null_mut());
            if z.is_null() {
                return Err(io::Error::other("ZIP inválido"));
            }
            let guard = Archive(z, zip_discard);
            if zip_set_archive_flag(z, 16, 1) < 0 {
                return Err(io::Error::other("libzip incompatível"));
            }
            for item in items {
                let full = CString::new(item.as_os_str().as_bytes())?;
                if delete {
                    let index = zip_name_locate(z, full.as_ptr(), 0);
                    if index < 0 || zip_delete(z, index as u64) < 0 {
                        return Err(io::Error::other("Entrada inexistente ou inválida"));
                    }
                } else {
                    if !item.is_file() {
                        return Err(io::Error::other("Selecione um arquivo"));
                    }
                    let name = CString::new(item.file_name().unwrap().as_bytes())?;
                    let src = zip_source_file(z, full.as_ptr(), 0, 0);
                    if src.is_null() {
                        return Err(io::Error::other("Erro de leitura"));
                    }
                    if zip_file_add(z, name.as_ptr(), src, 8192) < 0 {
                        zip_source_free(src);
                        return Err(io::Error::other("Falha ao incluir entrada"));
                    }
                }
            }
            if zip_close(z) != 0 {
                return Err(io::Error::other("Falha ao finalizar ZIP"));
            }
            std::mem::forget(guard);
        }
        scan(&draft, Action::Test)?;
        let after = path.symlink_metadata()?;
        if before.ino() != after.ino()
            || before.dev() != after.dev()
            || before.len() != after.len()
            || before.modified()? != after.modified()?
        {
            return Err(io::Error::other("O ZIP original mudou durante a edição"));
        }
        fs::set_permissions(&draft, before.permissions())?;
        fs::File::open(&draft)?.sync_all()?;
        fs::rename(&draft, path)
    }
    pub fn run(op: &str, target: &Path, items: &[PathBuf]) -> io::Result<()> {
        if items.is_empty() {
            return Err(io::Error::other("Seleção vazia"));
        }
        if op == "extract" {
            fs::create_dir_all(target)?;
            for p in items {
                let mut name = p
                    .file_name()
                    .ok_or_else(|| io::Error::other("Nome inválido"))?
                    .to_owned();
                name.push(".extraido");
                scan(p, Action::Extract(&target.join(name)))?;
            }
            Ok(())
        } else {
            update(target, items, op == "delete")
        }
    }
    pub fn choose() -> io::Result<()> {
        let choice = dialog(&[
            "--menu",
            "Operação",
            "extract",
            "Extrair vários pacotes",
            "add",
            "Adicionar ao ZIP",
            "delete",
            "Excluir do ZIP",
        ])?;
        let op = choice[0].to_string_lossy();
        if op == "extract" {
            let paths = dialog(&["--getopenfilename", ".", "*", "--multiple", "--separate"])?;
            let folder = dialog(&["--getexistingdirectory"])?;
            return run(&op, &folder[0], &paths);
        }
        let target = dialog(&["--getopenfilename", ".", "*.zip *.ZIP"])?.remove(0);
        let items = if op == "add" {
            dialog(&["--getopenfilename", ".", "*", "--multiple", "--separate"])?
        } else {
            dialog(&["--inputbox", "Caminho exato da entrada a excluir"])?
        };
        let names = items
            .iter()
            .map(|p| p.to_string_lossy())
            .collect::<Vec<_>>()
            .join("\n");
        let status = Command::new("kdialog")
            .arg("--yesno")
            .arg(format!(
                "Confirmar alteração em {}?\n{}",
                target.display(),
                names
            ))
            .status()?;
        if !status.success() {
            return Err(io::Error::other("Operação cancelada"));
        }
        run(&op, &target, &items)
    }
}

mod adaptive;
