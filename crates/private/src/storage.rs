//! 本机目录、文件权限、账本占用和原子写入。 / Local directories, file permissions, ledger leases and atomic writes.

use crate::country_dir;
use std::fs::{self, OpenOptions};
use std::io::Write;
use std::path::Path;
use std::time::{SystemTime, UNIX_EPOCH};

/// 持有已验证的目录句柄，拒绝链接和Windows junction。 / Hold verified directory handles; reject symlinks and Windows junctions.
pub struct Directory {
    #[cfg(windows)]
    path: std::path::PathBuf,
    handles: Vec<std::fs::File>,
}
impl Directory {
    #[cfg_attr(unix, expect(unsafe_code, reason = "以父目录句柄逐级执行 mkdirat 和 openat，拒绝跟随符号链接"))]
    pub fn open(path: &Path, create: bool) -> Result<Self, String> {
        use std::path::Component;
        let path = std::path::absolute(path).map_err(|e| e.to_string())?;
        let mut handles = Vec::new();
        #[cfg(unix)]
        {
            use std::os::fd::{AsRawFd, FromRawFd};
            use std::os::unix::ffi::OsStrExt;
            handles.push(std::fs::File::open("/").map_err(|e| e.to_string())?);
            for part in path.components() {
                let name = match part {
                    Component::RootDir | Component::CurDir => continue,
                    Component::Normal(name) => {
                        std::ffi::CString::new(name.as_bytes()).map_err(|e| e.to_string())?
                    }
                    _ => return Err("parent directory components forbidden".into()),
                };
                let parent = handles.last().unwrap().as_raw_fd();
                if create && unsafe { libc::mkdirat(parent, name.as_ptr(), 0o700) } < 0 {
                    let error = std::io::Error::last_os_error();
                    if error.kind() != std::io::ErrorKind::AlreadyExists {
                        return Err(error.to_string());
                    }
                }
                let fd = unsafe {
                    libc::openat(
                        parent,
                        name.as_ptr(),
                        libc::O_RDONLY | libc::O_DIRECTORY | libc::O_NOFOLLOW | libc::O_CLOEXEC,
                    )
                };
                if fd < 0 {
                    return Err(format!(
                        "unsafe/unavailable directory: {}",
                        std::io::Error::last_os_error()
                    ));
                }
                handles.push(unsafe { std::fs::File::from_raw_fd(fd) });
            }
        }
        #[cfg(windows)]
        {
            use std::os::windows::fs::{MetadataExt, OpenOptionsExt};
            let mut current = std::path::PathBuf::new();
            for part in path.components() {
                if matches!(part, Component::ParentDir) {
                    return Err("parent directory components forbidden".into());
                }
                current.push(part.as_os_str());
                if matches!(part, Component::Prefix(_)) {
                    continue;
                }
                if create && matches!(part, Component::Normal(_)) {
                    if let Err(e) = fs::create_dir(&current) {
                        if e.kind() != std::io::ErrorKind::AlreadyExists {
                            return Err(e.to_string());
                        }
                    }
                }
                let handle = OpenOptions::new()
                    .read(true)
                    .share_mode(3)
                    .custom_flags(0x02000000 | 0x00200000)
                    .open(&current)
                    .map_err(|e| e.to_string())?;
                let meta = handle.metadata().map_err(|e| e.to_string())?;
                if !meta.is_dir() || meta.file_attributes() & 0x400 != 0 {
                    return Err("linked/reparse directory forbidden".into());
                }
                handles.push(handle);
            }
        }
        Ok(Self {
            #[cfg(windows)]
            path,
            handles,
        })
    }
    /// 只读打开真实文件，不创建缺失密钥。 / Open a real file read-only without creating missing keys.
    pub fn open_file(&self, name: &str) -> Result<Option<std::fs::File>, String> {
        self.open_existing_file(name, false)
    }

    /// Opens an existing regular file for locking without creating or changing it.
    #[cfg_attr(unix, expect(unsafe_code, reason = "openat targets the verified parent and rejects symlinks"))]
    pub fn open_existing_file(&self, name: &str, writable: bool) -> Result<Option<std::fs::File>, String> {
        country_dir(Path::new(""), name)?;
        #[cfg(unix)] let result = {
            use std::os::fd::{AsRawFd, FromRawFd};
            let name = std::ffi::CString::new(name).map_err(|e| e.to_string())?;
            let access = if writable { libc::O_RDWR } else { libc::O_RDONLY };
            let fd = unsafe { libc::openat(self.handles.last().unwrap().as_raw_fd(), name.as_ptr(),
                access | libc::O_NOFOLLOW | libc::O_NONBLOCK | libc::O_CLOEXEC) };
            if fd < 0 { Err(std::io::Error::last_os_error()) } else { Ok(unsafe { std::fs::File::from_raw_fd(fd) }) }
        };
        #[cfg(windows)] let result = {
            use std::os::windows::fs::OpenOptionsExt;
            OpenOptions::new().read(true).write(writable).share_mode(3).custom_flags(0x00200000).open(self.path.join(name))
        };
        let file = match result {
            Ok(file) => file,
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok(None),
            Err(e) => return Err(e.to_string()),
        };
        let metadata = file.metadata().map_err(|e| e.to_string())?;
        if !metadata.is_file() { return Err("non-regular private file forbidden".into()); }
        #[cfg(windows)] {
            use std::os::windows::fs::MetadataExt;
            if metadata.file_attributes() & 0x400 != 0 { return Err("linked private file forbidden".into()); }
        }
        Ok(Some(file))
    }
    /// SDK接管前检查平面密钥库的所有条目。 / Validate every flat-keystore entry before SDK access.
    pub fn validate_files(&self) -> Result<(), String> {
        #[cfg(unix)] let names = {
            use std::os::fd::AsRawFd;
            read_dir_names(self.handles.last().unwrap().as_raw_fd())?
        };
        #[cfg(windows)] let names = fs::read_dir(&self.path).map_err(|e| e.to_string())?
            .map(|entry| entry.map(|e|e.file_name())).collect::<Result<Vec<_>,_>>().map_err(|e|e.to_string())?;
        for name in names {
            self.open_file(name.to_str().ok_or("invalid keystore filename")?)?
                .ok_or("keystore entry disappeared")?;
        }
        Ok(())
    }
    /// 在句柄内独占新建密钥或打开稳定锁文件。 / Exclusively create keys or open a stable lock file relative to the directory.
    #[cfg_attr(unix, expect(unsafe_code, reason = "openat 原子设置独占标志、禁止链接和 0600 权限"))]
    pub fn create_file(&self, name: &str, exclusive: bool) -> Result<std::fs::File, String> {
        country_dir(Path::new(""), name)?;
        #[cfg(unix)]
        {
            use std::os::fd::{AsRawFd, FromRawFd};
            let name = std::ffi::CString::new(name).map_err(|e| e.to_string())?;
            let fd = unsafe {
                libc::openat(
                    self.handles.last().unwrap().as_raw_fd(),
                    name.as_ptr(),
                    libc::O_RDWR
                        | libc::O_CREAT
                        | libc::O_NOFOLLOW
                        | libc::O_CLOEXEC
                        | if exclusive { libc::O_EXCL } else { 0 },
                    0o600,
                )
            };
            if fd < 0 {
                return Err(std::io::Error::last_os_error().to_string());
            }
            Ok(unsafe { std::fs::File::from_raw_fd(fd) })
        }
        #[cfg(windows)]
        {
            use std::os::windows::fs::{MetadataExt, OpenOptionsExt};
            let file = OpenOptions::new()
                .read(true)
                .write(true)
                .create(!exclusive)
                .create_new(exclusive)
                .share_mode(3)
                .custom_flags(0x00200000)
                .open(self.path.join(name))
                .map_err(|e| e.to_string())?;
            if file
                .metadata()
                .map_err(|e| e.to_string())?
                .file_attributes()
                & 0x400
                != 0
            {
                return Err("linked file forbidden".into());
            }
            set_windows_acl_owner_only(&self.path.join(name))?;
            Ok(file)
        }
    }
    /// 清理国别目录内的账本，保留国别目录及其密钥和网络身份。 / Clear ledger directories without removing the country, keys or network identity.
    pub fn clear_ledger(&self) -> Result<(), String> {
        for name in ["full", "canon", "pruned"] {
        #[cfg(unix)]
        {
            use std::os::fd::AsRawFd;
            remove_child(
                self.handles.last().unwrap().as_raw_fd(),
                std::ffi::OsStr::new(name),
                true,
            )?;
        }
        #[cfg(windows)]
        {
            let full = self.path.join(name);
            match fs::symlink_metadata(&full) {
                Ok(_) => {
                    let guard = Self::open(&full, false)?;
                    drop(guard);
                    fs::remove_dir_all(full).map_err(|e| e.to_string())?;
                }
                Err(e) if e.kind() == std::io::ErrorKind::NotFound => {},
                Err(e) => return Err(e.to_string()),
            }
        }
        }
        Ok(())
    }
}

#[cfg(unix)]
#[expect(unsafe_code, reason = "fdopendir 接管复制的描述符，逐项复制名称后关闭目录流")]
pub fn read_dir_names(dir_fd: std::os::fd::RawFd) -> Result<Vec<std::ffi::OsString>, String> {
    use std::ffi::{CStr, OsString};
    use std::os::unix::ffi::OsStringExt;
    let dup_fd = unsafe { libc::fcntl(dir_fd, libc::F_DUPFD_CLOEXEC, 0) };
    if dup_fd < 0 {
        return Err(format!(
            "duplicate dir fd failed: {}",
            std::io::Error::last_os_error()
        ));
    }

    // 成功时仅 closedir 关闭副本，失败时仍由此处关闭副本。
    let dir_ptr = unsafe { libc::fdopendir(dup_fd) };
    if dir_ptr.is_null() {
        let err = std::io::Error::last_os_error();
        unsafe {
            libc::close(dup_fd);
        }
        return Err(format!("fdopendir failed: {err}"));
    }

    let mut entries = Vec::new();
    loop {
        let entry = unsafe { libc::readdir(dir_ptr) };
        if entry.is_null() {
            break;
        }
        // readdir 返回的名称只借用到下次读取前，立即复制到独立存储。
        let name = unsafe { CStr::from_ptr((*entry).d_name.as_ptr()) };
        let bytes = name.to_bytes();
        if bytes == b"." || bytes == b".." {
            continue;
        }
        entries.push(OsString::from_vec(bytes.to_vec()));
    }

    if unsafe { libc::closedir(dir_ptr) } < 0 {
        return Err(format!(
            "closedir failed: {}",
            std::io::Error::last_os_error()
        ));
    }

    Ok(entries)
}

#[cfg(unix)]
#[expect(unsafe_code, reason = "按父目录句柄执行不跟随链接的 fstatat、openat 和 unlinkat")]
fn remove_child(
    parent: std::os::fd::RawFd,
    name: &std::ffi::OsStr,
    ledger: bool,
) -> Result<(), String> {
    use std::os::fd::{AsRawFd, FromRawFd};
    use std::os::unix::ffi::OsStrExt;
    let name = std::ffi::CString::new(name.as_bytes()).map_err(|e| e.to_string())?;
    let mut stat = std::mem::MaybeUninit::<libc::stat>::uninit();
    if unsafe {
        libc::fstatat(
            parent,
            name.as_ptr(),
            stat.as_mut_ptr(),
            libc::AT_SYMLINK_NOFOLLOW,
        )
    } < 0
    {
        let e = std::io::Error::last_os_error();
        return if e.kind() == std::io::ErrorKind::NotFound {
            Ok(())
        } else {
            Err(e.to_string())
        };
    }
    // fstatat 成功后才读取已初始化的 stat。
    let directory = unsafe { stat.assume_init() }.st_mode & libc::S_IFMT == libc::S_IFDIR;
    if ledger && !directory {
        return Err("linked/non-directory ledger forbidden".into());
    }
    if directory {
        let fd = unsafe {
            libc::openat(
                parent,
                name.as_ptr(),
                libc::O_RDONLY | libc::O_DIRECTORY | libc::O_NOFOLLOW | libc::O_CLOEXEC,
            )
        };
        if fd < 0 {
            return Err(std::io::Error::last_os_error().to_string());
        }
        let handle = unsafe { std::fs::File::from_raw_fd(fd) };
        for entry in read_dir_names(handle.as_raw_fd())? {
            remove_child(handle.as_raw_fd(), &entry, false)?;
        }
    }
    if unsafe {
        libc::unlinkat(
            parent,
            name.as_ptr(),
            if directory { libc::AT_REMOVEDIR } else { 0 },
        )
    } < 0
    {
        return Err(std::io::Error::last_os_error().to_string());
    }
    Ok(())
}

/// 国家账本运行/维护互斥；文件位于full之外，不能删除重建锁文件。 / National ledger lease; keep its stable file outside full.
pub struct LedgerLease {
    pub directory: Directory,
    _lock: std::fs::File,
}
impl LedgerLease {
    pub fn acquire(country: &Path) -> Result<Self, String> {
        let directory = Directory::open(country, true)?;
        let lock = directory.create_file(".node.lock", false)?;
        lock.try_lock()
            .map_err(|e| format!("national data lock held: {e}"))?;
        Ok(Self {
            directory,
            _lock: lock,
        })
    }
}

/// 原子替换普通文件。 / Atomics replace ordinary files.
pub fn write_bytes_atomic(path: &Path, bytes: &[u8]) -> Result<(), String> {
    write_atomic(path, bytes, false)
}

/// 以仅当前用户可访问的权限写入临时文件，然后原子替换目标。 / Write the temporary file with permissions restricted to the current user, then atomically replace the destination.
pub fn write_secret_bytes_atomic(path: &Path, bytes: &[u8]) -> Result<(), String> {
    write_atomic(path, bytes, true)
}

// 所有本地状态/密钥文件统一走“临时文件 -> fsync -> rename”路径， / All local status/key files follow the "temporary file -> fsync -> rename" path,
// 避免掉电或异常退出时把半写入内容留给下次启动读取。 / Avoid leaving the semi-written content for the next start-up reading when the power is lost or exited abnormally.
fn write_atomic(path: &Path, bytes: &[u8], secret_mode: bool) -> Result<(), String> {
    let Some(parent) = path.parent() else {
        return Err(format!(
            "atomic write failed: no parent for {}",
            path.display()
        ));
    };
    fs::create_dir_all(parent)
        .map_err(|e| format!("create parent dir failed ({}): {e}", parent.display()))?;

    let stamp = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|v| v.as_nanos())
        .unwrap_or(0);
    let random_suffix = rand::random::<u64>();
    let file_name = path
        .file_name()
        .and_then(|v| v.to_str())
        .unwrap_or("atomic-data");
    let temp_path = parent.join(format!(
        ".{file_name}.tmp-{}-{stamp}-{random_suffix}",
        std::process::id()
    ));

    let mut options = OpenOptions::new();
    options.create_new(true).write(true);
    #[cfg(unix)]
    if secret_mode {
        use std::os::unix::fs::OpenOptionsExt;
        options.mode(0o600);
    }
    let mut file = options
        .open(&temp_path)
        .map_err(|e| format!("create temp file failed ({}): {e}", temp_path.display()))?;

    #[cfg(unix)]
    if secret_mode {
        use std::os::unix::fs::PermissionsExt;
        // 通过已打开的 File 对象设置权限（fchmod），消除路径级 set_permissions 的 TOCTOU 窗口。 / Set permissions through the opened File object (fchmod) to eliminate the TOCTOU window of path-level set_permissions.
        file.set_permissions(fs::Permissions::from_mode(0o600))
            .map_err(|e| {
                format!(
                    "set temp file permission failed ({}): {e}",
                    temp_path.display()
                )
            })?;
    }

    #[cfg(target_os = "windows")]
    if secret_mode {
        set_windows_acl_owner_only(&temp_path)
            .map_err(|e| format!("set temp file ACL failed ({}): {e}", temp_path.display()))?;
    }

    file.write_all(bytes)
        .map_err(|e| format!("write temp file failed ({}): {e}", temp_path.display()))?;
    file.sync_all()
        .map_err(|e| format!("sync temp file failed ({}): {e}", temp_path.display()))?;
    drop(file);

    #[cfg(target_os = "windows")]
    if let Err(e) = replace_file_windows(&temp_path, path) {
        let _ = fs::remove_file(&temp_path);
        return Err(e);
    }

    #[cfg(not(target_os = "windows"))]
    if let Err(e) = fs::rename(&temp_path, path) {
        let _ = fs::remove_file(&temp_path);
        return Err(format!(
            "rename temp file failed ({} -> {}): {e}",
            temp_path.display(),
            path.display()
        ));
    }
    Ok(())
}

#[cfg(target_os = "windows")]
fn replace_file_windows(from: &Path, to: &Path) -> Result<(), String> {
    use std::{ffi::OsStr, iter::once, os::windows::ffi::OsStrExt};

    const MOVEFILE_REPLACE_EXISTING: u32 = 0x1;
    const MOVEFILE_WRITE_THROUGH: u32 = 0x8;

    #[link(name = "Kernel32")]
    unsafe extern "system" {
        fn MoveFileExW(
            lp_existing_file_name: *const u16,
            lp_new_file_name: *const u16,
            dw_flags: u32,
        ) -> i32;
    }

    fn wide_null(input: &OsStr) -> Vec<u16> {
        input.encode_wide().chain(once(0)).collect()
    }

    let from_w = wide_null(from.as_os_str());
    let to_w = wide_null(to.as_os_str());
    let ok = unsafe {
        MoveFileExW(
            from_w.as_ptr(),
            to_w.as_ptr(),
            MOVEFILE_REPLACE_EXISTING | MOVEFILE_WRITE_THROUGH,
        )
    };
    if ok == 0 {
        return Err(format!(
            "replace target file failed ({} -> {}): {}",
            from.display(),
            to.display(),
            std::io::Error::last_os_error()
        ));
    }
    Ok(())
}

/// Windows: 通过 DACL 将文件访问限制为仅当前用户（等效 Unix 0600）。 / Windows: Restrict file access to the current user only through DACL (equivalent to Unix 0600).
/// 获取当前进程 token 中的用户 SID，构建仅含该 SID 的 DACL 并应用到文件。 / Get the user SID in the current process token, build a DACL containing only the SID, and apply it to the file.
#[cfg(target_os = "windows")]
fn set_windows_acl_owner_only(path: &Path) -> Result<(), String> {
    use std::{ffi::OsStr, iter::once, os::windows::ffi::OsStrExt, ptr};

    type Handle = *mut std::ffi::c_void;
    type Psid = *mut std::ffi::c_void;
    type Pacl = *mut std::ffi::c_void;
    const TOKEN_QUERY: u32 = 0x0008;
    const TOKEN_USER_INFO: u32 = 1; // TokenUser
    const ACL_REVISION: u32 = 2;
    const FILE_ALL_ACCESS: u32 = 0x001F01FF;
    const SE_FILE_OBJECT: u32 = 1;
    const DACL_SECURITY_INFORMATION: u32 = 0x04;
    const PROTECTED_DACL_SECURITY_INFORMATION: u32 = 0x8000_0000;

    #[repr(C)]
    struct TokenUser {
        user: SidAndAttributes,
    }
    #[repr(C)]
    struct SidAndAttributes {
        sid: Psid,
        attributes: u32,
    }

    #[link(name = "Advapi32")]
    unsafe extern "system" {
        fn OpenProcessToken(process: Handle, access: u32, token: *mut Handle) -> i32;
        fn GetTokenInformation(
            token: Handle,
            class: u32,
            info: *mut u8,
            len: u32,
            ret_len: *mut u32,
        ) -> i32;
        fn GetLengthSid(sid: Psid) -> u32;
        fn InitializeAcl(acl: *mut u8, len: u32, revision: u32) -> i32;
        fn AddAccessAllowedAce(acl: *mut u8, revision: u32, mask: u32, sid: Psid) -> i32;
        fn SetNamedSecurityInfoW(
            name: *const u16,
            object_type: u32,
            info: u32,
            owner: Psid,
            group: Psid,
            dacl: *const u8,
            sacl: *const u8,
        ) -> u32;
    }
    #[link(name = "Kernel32")]
    unsafe extern "system" {
        fn GetCurrentProcess() -> Handle;
        fn CloseHandle(h: Handle) -> i32;
    }

    fn wide_null(input: &OsStr) -> Vec<u16> {
        input.encode_wide().chain(once(0)).collect()
    }

    unsafe {
        // 1. 获取当前进程 token / 1. Get the current process token
        let mut token: Handle = ptr::null_mut();
        if OpenProcessToken(GetCurrentProcess(), TOKEN_QUERY, &mut token) == 0 {
            return Err(format!(
                "OpenProcessToken failed: {}",
                std::io::Error::last_os_error()
            ));
        }

        // 2. 获取 token 中的用户 SID / 2. Get the user SID in the token
        let mut needed: u32 = 0;
        GetTokenInformation(token, TOKEN_USER_INFO, ptr::null_mut(), 0, &mut needed);
        let mut buf = vec![0u8; needed as usize];
        if GetTokenInformation(
            token,
            TOKEN_USER_INFO,
            buf.as_mut_ptr(),
            needed,
            &mut needed,
        ) == 0
        {
            CloseHandle(token);
            return Err(format!(
                "GetTokenInformation failed: {}",
                std::io::Error::last_os_error()
            ));
        }
        let token_user = &*(buf.as_ptr() as *const TokenUser);
        let sid = token_user.user.sid;

        // 3. 构建仅含当前用户 FILE_ALL_ACCESS 的 ACL / 3. BUILD AN ACL CONTAINING ONLY THE CURRENT USER FILE_ALL_ACCESS
        let sid_len = GetLengthSid(sid);
        // ACL 头（8 字节）+ ACE 头（8 字节）+ SID。 / ACL header (8 bytes) + ACE header (8 bytes) + SID
        let acl_size = 8 + 8 + sid_len;
        let mut acl_buf = vec![0u8; acl_size as usize];
        if InitializeAcl(acl_buf.as_mut_ptr(), acl_size, ACL_REVISION) == 0 {
            CloseHandle(token);
            return Err(format!(
                "InitializeAcl failed: {}",
                std::io::Error::last_os_error()
            ));
        }
        if AddAccessAllowedAce(acl_buf.as_mut_ptr(), ACL_REVISION, FILE_ALL_ACCESS, sid) == 0 {
            CloseHandle(token);
            return Err(format!(
                "AddAccessAllowedAce failed: {}",
                std::io::Error::last_os_error()
            ));
        }

        // 4. 应用 DACL 到文件，PROTECTED 防止从父目录继承 / 4. APPLY DACL TO THE FILE, PROTECTED TO PREVENT INHERITANCE FROM THE PARENT DIRECTORY
        let path_w = wide_null(path.as_os_str());
        let rc = SetNamedSecurityInfoW(
            path_w.as_ptr(),
            SE_FILE_OBJECT,
            DACL_SECURITY_INFORMATION | PROTECTED_DACL_SECURITY_INFORMATION,
            ptr::null_mut(),
            ptr::null_mut(),
            acl_buf.as_ptr(),
            ptr::null(),
        );
        CloseHandle(token);
        if rc != 0 {
            return Err(format!("SetNamedSecurityInfoW failed: error code {rc}"));
        }
    }
    Ok(())
}

/// 复制已核验的旧站点附件，拒绝链接以及覆盖不同内容的目的文件。
pub fn copy_attachment_tree(source: &Path, target: &Path) -> Result<(), String> {
    use std::sync::atomic::{AtomicU64, Ordering};
    static COPY: AtomicU64 = AtomicU64::new(0);
    let source_dir = Directory::open(source, false)?;
    let target_dir = Directory::open(target, true)?;
    for item in fs::read_dir(source).map_err(|_| "无法读取来源附件")? {
        let item = item.map_err(|_| "无法读取来源附件")?;
        let name = item.file_name();
        let name = name.to_str().ok_or("旧附件名称无效")?;
        let kind = item.file_type().map_err(|_| "无法核验原附件")?;
        if kind.is_dir() {
            copy_attachment_tree(&item.path(), &target.join(name))?;
            continue;
        }
        if !kind.is_file() {
            return Err("旧站点附件包含链接或特殊文件".into());
        }
        let mut source_file = source_dir.open_file(name)?.ok_or("原附件已移除")?;
        if let Some(mut target_file) = target_dir.open_file(name)? {
            use std::io::BufRead;
            let mut first = std::io::BufReader::new(&mut source_file);
            let mut second = std::io::BufReader::new(&mut target_file);
            loop {
                let a = first.fill_buf().map_err(|_| "无法核对原附件")?;
                let b = second.fill_buf().map_err(|_| "无法核对已导入附件")?;
                let len = a.len().min(b.len());
                if a[..len] != b[..len] || (len == 0 && a.is_empty() != b.is_empty()) {
                    return Err("目标已存在不同内容的附件".into());
                }
                if len == 0 {
                    break;
                }
                first.consume(len);
                second.consume(len);
            }
            continue;
        }
        // 在同一目录完成暂存，并以不覆盖旧文件的方式交付。
        let temporary = target.join(format!(
            ".copy-{}-{}",
            std::process::id(),
            COPY.fetch_add(1, Ordering::Relaxed)
        ));
        let mut options = fs::OpenOptions::new();
        options.write(true).create_new(true);
        #[cfg(unix)]
        {
            use std::os::unix::fs::OpenOptionsExt;
            options.mode(0o600);
        }
        let mut pending = options.open(&temporary).map_err(|_| "附件暂存文件不可用")?;
        let copy = std::io::copy(&mut source_file, &mut pending).and_then(|_| pending.sync_all());
        drop(pending);
        if copy.is_err() {
            let _ = fs::remove_file(&temporary);
            return Err("附件复制失败".into());
        }
        let install = fs::hard_link(&temporary, target.join(name));
        let _ = fs::remove_file(&temporary);
        install.map_err(|_| "无法交付附件")?;
    }
    Ok(())
}
