use std::{
    ffi::{c_char, c_void, CStr, CString, OsStr},
    fs::{self, DirBuilder, File, OpenOptions},
    io::{self, BufWriter, Read, Seek, SeekFrom, Write},
    os::unix::{
        ffi::OsStrExt,
        fs::{DirBuilderExt, OpenOptionsExt},
        io::AsRawFd,
    },
    path::{Component, Path},
    sync::atomic::{AtomicBool, Ordering},
};
type Handle = *mut c_void;
#[link(name = "libarchive.so.13", kind = "dylib", modifiers = "+verbatim")]
extern "C" {
    fn archive_read_new() -> Handle;
    fn archive_read_support_format_all(a: Handle) -> i32;
    fn archive_read_support_filter_all(a: Handle) -> i32;
    fn archive_read_open_fd(a: Handle, fd: i32, n: usize) -> i32;
    fn archive_read_next_header(a: Handle, e: *mut Handle) -> i32;
    fn archive_read_data_block(
        a: Handle,
        b: *mut *const u8,
        n: *mut usize,
        offset: *mut i64,
    ) -> i32;
    fn archive_entry_size_is_set(e: Handle) -> i32;
    fn archive_read_free(a: Handle) -> i32;
    fn archive_error_string(a: Handle) -> *const c_char;
    fn archive_entry_pathname(e: Handle) -> *const c_char;
    fn archive_entry_hardlink(e: Handle) -> *const c_char;
    fn archive_entry_filetype(e: Handle) -> u32;
    fn archive_entry_size(e: Handle) -> i64;
    fn archive_write_new() -> Handle;
    fn archive_write_set_format_zip(a: Handle) -> i32;
    fn archive_write_set_format_pax_restricted(a: Handle) -> i32;
    fn archive_write_add_filter_gzip(a: Handle) -> i32;
    fn archive_write_open_fd(a: Handle, fd: i32) -> i32;
    fn archive_entry_new() -> Handle;
    fn archive_entry_free(e: Handle);
    fn archive_entry_set_pathname(e: Handle, p: *const c_char);
    fn archive_entry_set_filetype(e: Handle, t: u32);
    fn archive_entry_set_perm(e: Handle, m: u32);
    fn archive_entry_set_size(e: Handle, n: i64);
    fn archive_entry_set_mtime(e: Handle, s: i64, ns: i64);
    fn archive_write_header(a: Handle, e: Handle) -> i32;
    fn archive_write_data(a: Handle, b: *const u8, n: usize) -> isize;
    fn archive_write_close(a: Handle) -> i32;
    fn archive_write_free(a: Handle) -> i32;
}
pub static CANCEL: AtomicBool = AtomicBool::new(false);
fn running() -> io::Result<()> {
    if CANCEL.load(Ordering::Relaxed) {
        Err(io::Error::other("Operação cancelada"))
    } else {
        Ok(())
    }
}
struct Stream(Handle, bool);
impl Drop for Stream {
    fn drop(&mut self) {
        unsafe {
            if self.1 {
                archive_write_free(self.0);
            } else {
                archive_read_free(self.0);
            }
        }
    }
}
fn error(a: Handle) -> io::Error {
    unsafe {
        let p = archive_error_string(a);
        if p.is_null() {
            io::Error::other("Erro da libarchive")
        } else {
            io::Error::other(CStr::from_ptr(p).to_string_lossy().into_owned())
        }
    }
}
fn check(a: Handle, n: i32) -> io::Result<()> {
    if n == 0 {
        Ok(())
    } else {
        Err(error(a))
    }
}
pub enum Action<'a> {
    List,
    Print,
    Test,
    Extract(&'a Path),
}
#[derive(Default)]
pub struct Index {
    // UTF-8 names share one allocation. Record the byte end and size.
    // Separate arrays avoid four alignment bytes per preview entry.
    pub rows: Vec<u32>,
    pub sizes: Vec<i64>,
    pub names: String,
    pub count: usize,
    pub bytes: u64,
}
const DIR: u32 = 0o040000;
const REG: u32 = 0o100000;
pub fn scan(path: &Path, action: Action) -> io::Result<Index> {
    running()?;
    let input = File::open(path)?;
    if !input.metadata()?.is_file() {
        return Err(io::Error::other("Escolha um arquivo regular"));
    }
    let mut result = Index::default();
    let mut listing = matches!(action, Action::Print)
        .then(|| BufWriter::with_capacity(16384, io::stdout().lock()));
    let mut budget = 1024 * 1024usize;
    // input outlives the C reader. Entry pointers expire at the next header.
    unsafe {
        let a = archive_read_new();
        if a.is_null() {
            return Err(io::Error::other("Sem memória"));
        }
        let _reader = Stream(a, false);
        archive_read_support_format_all(a);
        archive_read_support_filter_all(a);
        check(a, archive_read_open_fd(a, input.as_raw_fd(), 16384))?;
        if let Action::Extract(root) = action {
            DirBuilder::new().mode(0o700).create(root)?;
        }
        loop {
            running()?;
            let mut e = std::ptr::null_mut();
            let rc = archive_read_next_header(a, &mut e);
            if rc == 1 {
                break;
            }
            check(a, rc)?;
            let p = archive_entry_pathname(e);
            if p.is_null() {
                return Err(error(a));
            }
            let name = Path::new(OsStr::from_bytes(CStr::from_ptr(p).to_bytes()));
            let size = archive_entry_size(e).max(0);
            let kind = archive_entry_filetype(e);
            result.count += 1;
            result.bytes = result.bytes.saturating_add(size as u64);
            let mut output = match action {
                Action::List => {
                    if result.rows.len() < 10000 && budget > 0 {
                        let label = name.to_string_lossy();
                        if label.len() <= budget {
                            budget -= label.len();
                            result.names.push_str(&label);
                            result.rows.push(result.names.len() as u32);
                            result.sizes.push(if kind == DIR { -1 } else { size });
                        } else {
                            budget = 0
                        }
                    }
                    continue;
                }
                Action::Print => {
                    writeln!(listing.as_mut().unwrap(), "{}\t{}", size, name.display())?;
                    continue;
                }
                Action::Test => None,
                Action::Extract(root) => {
                    if name
                        .components()
                        .any(|c| !matches!(c, Component::Normal(_) | Component::CurDir))
                        || !archive_entry_hardlink(e).is_null()
                        || !matches!(kind, DIR | REG)
                    {
                        return Err(io::Error::other(format!(
                            "Entrada recusada: {}",
                            name.display()
                        )));
                    }
                    let target = root.join(name);
                    if kind == DIR {
                        fs::create_dir_all(target)?;
                        continue;
                    }
                    // The parent usually exists. Avoid mkdir/stat for each sibling.
                    let open = || {
                        OpenOptions::new()
                            .write(true)
                            .create_new(true)
                            .mode(0o600)
                            .open(&target)
                    };
                    Some(match open() {
                        Err(e) if e.kind() == io::ErrorKind::NotFound => {
                            if let Some(dir) = target.parent() {
                                fs::create_dir_all(dir)?;
                            }
                            open()?
                        }
                        other => other?,
                    })
                }
            };
            let known = archive_entry_size_is_set(e) != 0;
            let mut pos = 0u64;
            loop {
                running()?;
                let (mut data, mut len, mut off) = (std::ptr::null(), 0usize, 0i64);
                let status = archive_read_data_block(a, &mut data, &mut len, &mut off);
                if status == 1 {
                    break;
                }
                check(a, status)?;
                if len == 0 {
                    continue;
                }
                if off < 0 || data.is_null() || len > isize::MAX as usize {
                    return Err(io::Error::other("Bloco inválido"));
                }
                if let Some(f) = output.as_mut() {
                    if off as u64 != pos {
                        f.seek(SeekFrom::Start(off as u64))?;
                    }
                    // libarchive owns this span until the next call. Do not retain it.
                    f.write_all(std::slice::from_raw_parts(data, len))?;
                    pos = off as u64 + len as u64;
                }
            }
            // Preserve a trailing sparse hole without allocating a zero buffer.
            if let Some(f) = output {
                if known && pos < size as u64 {
                    f.set_len(size as u64)?;
                }
            }
        }
    }
    if let Some(mut out) = listing {
        out.flush()?;
    }
    if result.rows.len() >= 1024 {
        result.names.shrink_to_fit();
        result.rows.shrink_to_fit();
        result.sizes.shrink_to_fit();
    }
    Ok(result)
}
fn add(a: Handle, path: &Path, name: &Path, buf: &mut [u8], depth: usize) -> io::Result<()> {
    running()?;
    if depth > 128 {
        return Err(io::Error::other("Mais de 128 níveis de pastas"));
    }
    let m = fs::symlink_metadata(path)?;
    if !m.is_dir() && !m.is_file() {
        return Err(io::Error::other(format!(
            "Link ou arquivo especial: {}",
            path.display()
        )));
    }
    let n = CString::new(name.as_os_str().as_bytes())?;
    unsafe {
        let e = archive_entry_new();
        if e.is_null() {
            return Err(io::Error::other("Sem memória"));
        }
        archive_entry_set_pathname(e, n.as_ptr());
        archive_entry_set_filetype(e, if m.is_dir() { DIR } else { REG });
        archive_entry_set_perm(e, if m.is_dir() { 0o755 } else { 0o644 });
        archive_entry_set_mtime(e, std::os::unix::fs::MetadataExt::mtime(&m), 0);
        archive_entry_set_size(e, if m.is_dir() { 0 } else { m.len() as i64 });
        let rc = archive_write_header(a, e);
        archive_entry_free(e);
        check(a, rc)?;
    }
    if m.is_dir() {
        for child in fs::read_dir(path)? {
            let child = child?;
            add(
                a,
                &child.path(),
                &name.join(child.file_name()),
                buf,
                depth + 1,
            )?
        }
    } else {
        let mut file = File::open(path)?;
        let mut remaining = m.len();
        while remaining > 0 {
            running()?;
            let cap = remaining.min(buf.len() as u64) as usize;
            let len = file.read(&mut buf[..cap])?;
            if len == 0 {
                return Err(io::Error::other("Arquivo mudou durante a leitura"));
            }
            if unsafe { archive_write_data(a, buf.as_ptr(), len) } != len as isize {
                return Err(error(a));
            }
            remaining -= len as u64;
        }
    }
    Ok(())
}
pub fn create(dest: &Path, paths: &[std::path::PathBuf]) -> io::Result<()> {
    running()?;
    let label = dest.to_string_lossy().to_ascii_lowercase();
    let zip = label.ends_with(".zip");
    let gz = label.ends_with(".tar.gz") || label.ends_with(".tgz");
    if !zip && !gz && !label.ends_with(".tar") {
        return Err(io::Error::other("Use .zip, .tar ou .tar.gz"));
    }
    let parent = dest
        .parent()
        .filter(|x| !x.as_os_str().is_empty())
        .unwrap_or(Path::new("."))
        .canonicalize()?;
    let mut names = std::collections::HashSet::new();
    for p in paths {
        if parent.starts_with(p.canonicalize()?) {
            return Err(io::Error::other("Salve fora da pasta de origem"));
        }
        if !names.insert(
            p.file_name()
                .ok_or_else(|| io::Error::other("Indique a pasta pelo nome"))?,
        ) {
            return Err(io::Error::other("Nomes repetidos na raiz"));
        }
    }
    let file = OpenOptions::new()
        .write(true)
        .create_new(true)
        .mode(0o600)
        .open(dest)?;
    let result = (|| unsafe {
        let a = archive_write_new();
        if a.is_null() {
            return Err(io::Error::other("Sem memória"));
        }
        let _writer = Stream(a, true);
        check(
            a,
            if zip {
                archive_write_set_format_zip(a)
            } else {
                archive_write_set_format_pax_restricted(a)
            },
        )?;
        if gz {
            check(a, archive_write_add_filter_gzip(a))?
        }
        check(a, archive_write_open_fd(a, file.as_raw_fd()))?;
        let mut buf = [0; 65536];
        for p in paths {
            add(a, p, Path::new(p.file_name().unwrap()), &mut buf, 0)?
        }
        check(a, archive_write_close(a))?;
        file.sync_all()
    })();
    if result.is_err() {
        let _ = fs::remove_file(dest);
    }
    result
}
