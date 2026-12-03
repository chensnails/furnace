//! 开机自启（管理员权限）。
//!
//! Windows 不允许普通进程静默提权：manifest 的 `requireAdministrator` 每次启动都会弹 UAC。
//! 这里改为「由用户授权一次，创建以最高权限运行的登录触发计划任务」：
//! 开启时通过 ShellExecuteEx("runas") 拉起自身，用户在 UAC 里确认一次；提权后的子进程用
//! Task Scheduler COM 注册任务，之后每次登录都由系统以管理员权限启动客户端，不再弹窗。
//! 关闭时同样删掉该任务。任务名固定，路径指向当前 exe，不写注册表、不安装服务。

use serde::{Deserialize, Serialize};
#[cfg(windows)]
use windows::core::{BSTR, Interface};

const TASK_NAME: &str = "炉大师-开机自启";
const ELEVATED_FLAG: &str = "--apply-autostart";

/// 启动时的自启标准化：统一只由计划任务负责，且任务永远指向当前 exe。
///
/// 历史版本/手工安装留下的坑有两类：早期构建往 `HKCU\...\Run` 写过 `FurnaceTray`，
/// 指向当时的开发目录，程序换位置后就成了死项；计划任务本身也可能指向被删掉的旧 exe。
/// 这里在后台线程里清掉注册表遗留项，并在有管理员权限时把失效任务改指当前 exe
/// （计划任务以最高权限运行，登录拉起时本身就是管理员，不需要再弹 UAC）。
pub fn normalize_at_startup() {
    std::thread::spawn(|| {
        let _ = std::panic::catch_unwind(|| {
            cleanup_legacy_run_entries();
            repair_stale_task();
        });
    });
}

/// 自启相关的轻量日志，写到 `%TEMP%\furnace-autostart.log`；只记关键结论，超 128KB 自动清空。
fn log(message: &str) {
    use std::io::Write;
    let path = std::env::temp_dir().join("furnace-autostart.log");
    if let Ok(meta) = std::fs::metadata(&path)
        && meta.len() > 128 * 1024
    {
        let _ = std::fs::remove_file(&path);
    }
    if let Ok(mut file) = std::fs::OpenOptions::new()
        .create(true)
        .append(true)
        .open(&path)
    {
        let secs = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map(|d| d.as_secs())
            .unwrap_or(0);
        let _ = writeln!(file, "[{secs}] {message}");
    }
}

/// 删掉 `HKCU\Software\Microsoft\Windows\CurrentVersion\Run` 下指向本程序的遗留值。
/// 只处理明确是本程序（furnace-clinet / furnace-app）的值，不动其他软件的自启。
#[cfg(windows)]
fn cleanup_legacy_run_entries() {
    use windows::Win32::Foundation::ERROR_SUCCESS;
    use windows::Win32::System::Registry::{
        HKEY, HKEY_CURRENT_USER, KEY_READ, KEY_WRITE, RegCloseKey, RegDeleteValueW, RegEnumValueW,
        RegOpenKeyExW,
    };
    use windows::core::{HSTRING, PWSTR};

    let sub = HSTRING::from(r"Software\Microsoft\Windows\CurrentVersion\Run");
    let mut key = HKEY::default();
    if unsafe {
        RegOpenKeyExW(
            HKEY_CURRENT_USER,
            &sub,
            None,
            KEY_READ | KEY_WRITE,
            &mut key,
        )
    } != ERROR_SUCCESS
    {
        return;
    }
    let mut index = 0u32;
    loop {
        let mut name = [0u16; 512];
        let mut name_len = name.len() as u32;
        let mut data = [0u8; 2048];
        let mut data_len = data.len() as u32;
        let status = unsafe {
            RegEnumValueW(
                key,
                index,
                Some(PWSTR(name.as_mut_ptr())),
                &mut name_len,
                None,
                None,
                Some(data.as_mut_ptr()),
                Some(&mut data_len),
            )
        };
        // ERROR_NO_MORE_ITEMS 或任何失败都收工
        if status != ERROR_SUCCESS {
            break;
        }
        index += 1;
        let value_name = String::from_utf16_lossy(&name[..name_len as usize]);
        let value_data = String::from_utf16_lossy(unsafe {
            std::slice::from_raw_parts(data.as_ptr().cast::<u16>(), data_len as usize / 2)
        });
        let lower = value_data.to_ascii_lowercase();
        if !(lower.contains("furnace-clinet") || lower.contains("furnace-app")) {
            continue;
        }
        let value_name = HSTRING::from(&value_name);
        if unsafe { RegDeleteValueW(key, &value_name) } == ERROR_SUCCESS {
            log(&format!("已清理注册表遗留自启项：{value_data}"));
        }
    }
    let _ = unsafe { RegCloseKey(key) };
}

#[cfg(not(windows))]
fn cleanup_legacy_run_entries() {}

/// 计划任务存在但指向的 exe 已被删除（换目录、改名、清理下载目录）时，改指当前 exe。
/// 仅在有管理员权限、且原路径确实属于本程序时执行，避免误改别人的任务。
#[cfg(windows)]
fn repair_stale_task() {
    if !is_admin() {
        log("自启自愈跳过：当前进程不是管理员");
        return;
    }
    let Ok(current) = std::env::current_exe() else {
        log("自启自愈跳过：取不到当前程序路径");
        return;
    };
    let current = current.to_string_lossy().to_string();
    let Ok(_com) = ComGuard::new() else {
        log("自启自愈跳过：COM 初始化失败");
        return;
    };
    let Ok(service) = task_service() else {
        log("自启自愈跳过：连接任务计划服务失败");
        return;
    };
    let Ok(folder) = (unsafe { service.GetFolder(&BSTR::from("\\")) }) else {
        log("自启自愈跳过：打开任务根目录失败");
        return;
    };
    let Ok(task) = (unsafe { folder.GetTask(&BSTR::from(TASK_NAME)) }) else {
        return;
    };
    if !unsafe { task.Enabled() }.map(|v| v.0 != 0).unwrap_or(false) {
        return;
    }
    let Some(path) = task_command(&task) else {
        log("自启自愈跳过：读不到任务里的程序路径");
        return;
    };
    if path.eq_ignore_ascii_case(&current) {
        return;
    }
    let lower = path.to_ascii_lowercase();
    let ours = lower.contains("furnace-clinet") || lower.contains("furnace-app");
    if !ours || std::path::Path::new(&path).exists() {
        return;
    }
    match register_task(&service, &folder, &current) {
        Ok(()) => log(&format!("已把失效的自启任务从 {path} 改指 {current}")),
        Err(error) => log(&format!("自启任务改指失败：{error}")),
    }
}

/// 读取任务动作里的可执行文件路径。
///
/// 注意 `IActionCollection::Item` 是 **1 起始**索引，传 0 会返回 0x80070057；
/// 接口取不到时再退一步解析任务 XML 的 `<Command>`。
#[cfg(windows)]
fn task_command(task: &windows::Win32::System::TaskScheduler::IRegisteredTask) -> Option<String> {
    use windows::Win32::System::TaskScheduler::IExecAction;

    let definition = unsafe { task.Definition() }.ok()?;
    if let Ok(actions) = unsafe { definition.Actions() }
        && let Ok(action) = unsafe { actions.get_Item(1) }
        && let Ok(exec) = action.cast::<IExecAction>()
    {
        let mut value = BSTR::default();
        if unsafe { exec.Path(&mut value) }.is_ok() {
            let text = value.to_string();
            if !text.is_empty() {
                return Some(text);
            }
        }
    }
    let mut xml = BSTR::default();
    if unsafe { definition.XmlText(&mut xml) }.is_ok() {
        return extract_command(&xml.to_string());
    }
    None
}

#[cfg(not(windows))]
fn repair_stale_task() {}

/// 从任务定义的 XML 里取可执行文件路径（`<Command>` 元素），用作接口取值的兜底。
#[cfg(windows)]
fn extract_command(xml: &str) -> Option<String> {
    let start = xml.find("<Command>")? + "<Command>".len();
    let end = xml[start..].find("</Command>")? + start;
    let command = xml[start..end].trim();
    if command.is_empty() {
        None
    } else {
        Some(command.to_string())
    }
}

#[derive(Debug, Clone, Default, Serialize)]
pub struct AutostartStatus {
    /// 计划任务是否存在且已启用
    pub enabled: bool,
    /// 任务是否以最高权限运行
    pub admin: bool,
    /// 当前进程是否已经提权（不是任务状态）
    pub elevated: bool,
    /// 任务指向的程序路径
    pub path: Option<String>,
    /// 任务路径是否指向当前 exe；更新/换目录后可提示重建
    pub path_matches: bool,
    /// 查询失败时的说明（任务不存在不算错误）
    pub error: Option<String>,
}

#[derive(Debug, Serialize, Deserialize)]
struct Request {
    token: String,
    enabled: bool,
    path: String,
}

#[derive(Debug, Serialize, Deserialize)]
struct ElevatedResult {
    ok: bool,
    message: String,
}

/// main() 最开头调用：识别提权子进程的内部参数，处理完直接退出。
/// 返回 None 表示不是内部命令，继续走正常启动流程。
pub fn handle_elevated_arg() -> Option<i32> {
    let args: Vec<String> = std::env::args().skip(1).collect();
    if args.first().map(String::as_str) != Some(ELEVATED_FLAG) {
        return None;
    }
    let Some(hex) = args.get(1) else {
        return Some(write_and_exit(None, Err("缺少内部参数".into())));
    };
    let request = decode_hex(hex)
        .ok()
        .and_then(|bytes| String::from_utf8(bytes).ok())
        .and_then(|json| serde_json::from_str::<Request>(&json).ok());
    let Some(request) = request else {
        return Some(write_and_exit(None, Err("内部参数无效".into())));
    };
    let result = apply_elevated(&request);
    Some(write_and_exit(Some(&request.token), result))
}

/// 提权子进程把执行结果写回临时文件，父进程等待后读取，这样界面能拿到具体错误。
fn write_and_exit(token: Option<&str>, result: Result<(), String>) -> i32 {
    let value = match &result {
        Ok(()) => ElevatedResult {
            ok: true,
            message: "已生效".into(),
        },
        Err(message) => ElevatedResult {
            ok: false,
            message: message.clone(),
        },
    };
    if let Some(token) = token
        && let Ok(json) = serde_json::to_string(&value)
    {
        let _ = std::fs::write(result_path(token), json);
    }
    if result.is_ok() { 0 } else { 1 }
}

fn result_path(token: &str) -> std::path::PathBuf {
    std::env::temp_dir().join(format!("furnace-autostart-{token}.json"))
}

#[cfg(windows)]
fn apply_elevated(request: &Request) -> Result<(), String> {
    if !is_admin() {
        return Err("未获得管理员权限，计划任务未修改".into());
    }
    let _com = ComGuard::new()?;
    let service = task_service()?;
    let folder = unsafe { service.GetFolder(&BSTR::from("\\")) }
        .map_err(|e| format!("打开任务根目录失败：{e}"))?;
    if request.enabled {
        register_task(&service, &folder, &request.path)
    } else {
        match unsafe { folder.DeleteTask(&BSTR::from(TASK_NAME), 0) } {
            Ok(()) => Ok(()),
            // 0x80070002 = ERROR_FILE_NOT_FOUND，本来就没开
            Err(e) if e.code().0 == 0x8007_0002u32 as i32 => Ok(()),
            Err(e) => Err(format!("删除开机自启任务失败：{e}")),
        }
    }
}

#[cfg(windows)]
fn register_task(
    service: &windows::Win32::System::TaskScheduler::ITaskService,
    folder: &windows::Win32::System::TaskScheduler::ITaskFolder,
    exe: &str,
) -> Result<(), String> {
    use windows::Win32::Foundation::VARIANT_BOOL;
    use windows::Win32::System::TaskScheduler::{
        IExecAction, ILogonTrigger, TASK_ACTION_EXEC, TASK_CREATE_OR_UPDATE,
        TASK_INSTANCES_IGNORE_NEW, TASK_LOGON_INTERACTIVE_TOKEN, TASK_RUNLEVEL_HIGHEST,
        TASK_TRIGGER_LOGON,
    };
    use windows::Win32::System::Variant::VARIANT;

    macro_rules! com {
        ($call:expr) => {
            unsafe { $call }
        };
    }

    let definition = com!(service.NewTask(0)).map_err(|e| format!("创建任务定义失败：{e}"))?;
    let registration =
        com!(definition.RegistrationInfo()).map_err(|e| format!("读取任务描述失败：{e}"))?;
    com!(registration.SetDescription(&BSTR::from("炉大师开机自启：登录时以管理员权限运行客户端")))
        .map_err(|e| format!("写入任务描述失败：{e}"))?;

    let principal = com!(definition.Principal()).map_err(|e| format!("读取任务主体失败：{e}"))?;
    let user = format!(
        "{}\\{}",
        std::env::var("USERDOMAIN").unwrap_or_default(),
        std::env::var("USERNAME").unwrap_or_default()
    );
    if !user.trim().is_empty() && user.trim() != "\\" {
        com!(principal.SetUserId(&BSTR::from(&user)))
            .map_err(|e| format!("设置任务用户失败：{e}"))?;
    }
    com!(principal.SetLogonType(TASK_LOGON_INTERACTIVE_TOKEN))
        .map_err(|e| format!("设置登录方式失败：{e}"))?;
    com!(principal.SetRunLevel(TASK_RUNLEVEL_HIGHEST))
        .map_err(|e| format!("设置最高权限失败：{e}"))?;

    let settings = com!(definition.Settings()).map_err(|e| format!("读取任务设置失败：{e}"))?;
    com!(settings.SetMultipleInstances(TASK_INSTANCES_IGNORE_NEW))
        .map_err(|e| format!("设置多实例策略失败：{e}"))?;
    com!(settings.SetExecutionTimeLimit(&BSTR::from("PT0S")))
        .map_err(|e| format!("设置运行时限失败：{e}"))?;
    com!(settings.SetStartWhenAvailable(VARIANT_BOOL(-1)))
        .map_err(|e| format!("设置补跑策略失败：{e}"))?;
    com!(settings.SetEnabled(VARIANT_BOOL(-1))).map_err(|e| format!("启用任务设置失败：{e}"))?;

    let triggers = com!(definition.Triggers()).map_err(|e| format!("读取触发器失败：{e}"))?;
    let trigger = com!(triggers.Create(TASK_TRIGGER_LOGON))
        .map_err(|e| format!("创建登录触发器失败：{e}"))?;
    let logon: ILogonTrigger = trigger
        .cast()
        .map_err(|e| format!("转换登录触发器失败：{e}"))?;
    com!(logon.SetEnabled(VARIANT_BOOL(-1))).map_err(|e| format!("启用登录触发器失败：{e}"))?;

    let actions = com!(definition.Actions()).map_err(|e| format!("读取任务动作失败：{e}"))?;
    let action =
        com!(actions.Create(TASK_ACTION_EXEC)).map_err(|e| format!("创建任务动作失败：{e}"))?;
    let exec: IExecAction = action
        .cast()
        .map_err(|e| format!("转换任务动作失败：{e}"))?;
    com!(exec.SetPath(&BSTR::from(exe))).map_err(|e| format!("设置程序路径失败：{e}"))?;
    if let Some(parent) = std::path::Path::new(exe).parent() {
        com!(exec.SetWorkingDirectory(&BSTR::from(parent.to_string_lossy().as_ref())))
            .map_err(|e| format!("设置工作目录失败：{e}"))?;
    }

    let empty = VARIANT::default();
    com!(folder.RegisterTaskDefinition(
        &BSTR::from(TASK_NAME),
        &definition,
        TASK_CREATE_OR_UPDATE.0,
        &empty,
        &empty,
        TASK_LOGON_INTERACTIVE_TOKEN,
        &empty,
    ))
    .map_err(|e| format!("注册开机自启任务失败：{e}"))?;
    Ok(())
}

#[cfg(windows)]
fn is_admin() -> bool {
    unsafe { windows::Win32::UI::Shell::IsUserAnAdmin().as_bool() }
}

#[cfg(windows)]
struct ComGuard;

#[cfg(windows)]
impl ComGuard {
    fn new() -> Result<Self, String> {
        unsafe {
            windows::Win32::System::Com::CoInitializeEx(
                None,
                windows::Win32::System::Com::COINIT_MULTITHREADED,
            )
            .ok()
            .map_err(|e| format!("初始化 COM 失败：{e}"))?;
            // 以非管理员身份查询任务服务时也需要显式安全设置；已初始化过则忽略错误
            let _ = windows::Win32::System::Com::CoInitializeSecurity(
                None,
                -1,
                None,
                None,
                windows::Win32::System::Com::RPC_C_AUTHN_LEVEL_PKT_PRIVACY,
                windows::Win32::System::Com::RPC_C_IMP_LEVEL_IMPERSONATE,
                None,
                windows::Win32::System::Com::EOAC_NONE,
                None,
            );
        }
        Ok(Self)
    }
}

#[cfg(windows)]
impl Drop for ComGuard {
    fn drop(&mut self) {
        unsafe { windows::Win32::System::Com::CoUninitialize() };
    }
}

#[cfg(windows)]
fn task_service() -> Result<windows::Win32::System::TaskScheduler::ITaskService, String> {
    use windows::Win32::System::Com::{CLSCTX_ALL, CoCreateInstance};
    use windows::Win32::System::TaskScheduler::ITaskService;
    use windows::Win32::System::Variant::VARIANT;
    use windows::core::GUID;

    // CLSID_TaskScheduler：taskschd.dll 注册的是 InprocServer32，不是 LocalServer32。
    // 之前用 CLSCTX_LOCAL_SERVER 会报 REGDB_E_CLASSNOTREG（0x80040154）。
    let clsid = GUID::from_u128(0x0f87369f_a4e5_4cfc_bd3e_73e6154572dd);
    let service: ITaskService = unsafe { CoCreateInstance(&clsid, None, CLSCTX_ALL) }
        .map_err(|e| format!("连接任务计划服务失败：{e}"))?;
    let empty = VARIANT::default();
    unsafe { service.Connect(&empty, &empty, &empty, &empty) }
        .map_err(|e| format!("连接任务计划服务失败：{e}"))?;
    Ok(service)
}

#[cfg(windows)]
fn query_status() -> Result<AutostartStatus, String> {
    use windows::Win32::System::TaskScheduler::{IPrincipal, TASK_RUNLEVEL_HIGHEST};

    let current = std::env::current_exe()
        .ok()
        .map(|p| p.to_string_lossy().to_string());
    let mut status = AutostartStatus {
        elevated: is_admin(),
        path_matches: false,
        ..Default::default()
    };
    let _com = ComGuard::new()?;
    let service = task_service()?;
    let folder = unsafe { service.GetFolder(&BSTR::from("\\")) }
        .map_err(|e| format!("打开任务根目录失败：{e}"))?;
    let task = match unsafe { folder.GetTask(&BSTR::from(TASK_NAME)) } {
        Ok(task) => task,
        Err(e) if e.code().0 == 0x8007_0002u32 as i32 => return Ok(status),
        Err(e) => return Err(format!("查询开机自启任务失败：{e}")),
    };
    status.enabled = unsafe { task.Enabled() }.map(|v| v.0 != 0).unwrap_or(false);
    if let Ok(definition) = unsafe { task.Definition() }
        && let Ok(principal) = unsafe { definition.Principal() }
    {
        let principal: IPrincipal = principal;
        let mut level = windows::Win32::System::TaskScheduler::TASK_RUNLEVEL_TYPE(0);
        if unsafe { principal.RunLevel(&mut level) }.is_ok() {
            status.admin = level == TASK_RUNLEVEL_HIGHEST;
        }
    }
    // 动作路径用同一个读取函数（1 起始索引 + XML 兜底），否则界面会一直误报“路径已变化”
    status.path = task_command(&task);
    status.path_matches = match (&status.path, &current) {
        (Some(a), Some(b)) => a.eq_ignore_ascii_case(b),
        _ => false,
    };
    Ok(status)
}

#[cfg(not(windows))]
fn query_status() -> Result<AutostartStatus, String> {
    Ok(AutostartStatus::default())
}

#[cfg(not(windows))]
fn apply_elevated(_request: &Request) -> Result<(), String> {
    Err("仅 Windows 支持开机自启".into())
}

#[cfg(windows)]
fn run_elevated(request: &Request) -> Result<(), String> {
    use std::os::windows::ffi::OsStrExt;
    use windows::Win32::Foundation::{HANDLE, WAIT_TIMEOUT};
    use windows::Win32::System::Threading::{
        GetExitCodeProcess, TerminateProcess, WaitForSingleObject,
    };
    use windows::Win32::UI::Shell::{SEE_MASK_NOCLOSEPROCESS, SHELLEXECUTEINFOW, ShellExecuteExW};
    use windows::Win32::UI::WindowsAndMessaging::SW_HIDE;
    use windows::core::PCWSTR;

    let exe = std::env::current_exe().map_err(|e| format!("获取程序路径失败：{e}"))?;
    let json = serde_json::to_string(request).map_err(|e| format!("构造请求失败：{e}"))?;
    let parameters = format!("{} {}", ELEVATED_FLAG, encode_hex(json.as_bytes()));

    let wide =
        |s: &std::ffi::OsStr| -> Vec<u16> { s.encode_wide().chain(std::iter::once(0)).collect() };
    let verb = wide(std::ffi::OsStr::new("runas"));
    let file = wide(exe.as_os_str());
    let params = wide(std::ffi::OsStr::new(&parameters));
    let directory = wide(exe.parent().unwrap_or(std::path::Path::new("")).as_os_str());
    let mut info = SHELLEXECUTEINFOW {
        cbSize: std::mem::size_of::<SHELLEXECUTEINFOW>() as u32,
        fMask: SEE_MASK_NOCLOSEPROCESS,
        lpVerb: PCWSTR(verb.as_ptr()),
        lpFile: PCWSTR(file.as_ptr()),
        lpParameters: PCWSTR(params.as_ptr()),
        lpDirectory: PCWSTR(directory.as_ptr()),
        nShow: SW_HIDE.0,
        ..Default::default()
    };
    if let Err(error) = unsafe { ShellExecuteExW(&mut info) } {
        let code = error.code().0;
        // ShellExecuteEx 取消时可能是 Win32 1223，也可能是 HRESULT 0x800704C7
        let cancelled = code == 1223 || code == 0x8007_04c7u32 as i32;
        return Err(if cancelled {
            "已取消管理员授权，开机自启未修改".into()
        } else {
            format!("请求管理员权限失败（Windows 错误码 {code}）")
        });
    }
    let process: HANDLE = info.hProcess;
    if process.is_invalid() {
        return Err("提权进程未启动".into());
    }
    // 最多等 5 分钟：UAC 被长期搁置时不至于让前端命令永远不返回
    const MAX_WAIT_MS: u32 = 5 * 60 * 1000;
    let timed_out = unsafe {
        let waited = WaitForSingleObject(process, MAX_WAIT_MS);
        let timed_out = waited == WAIT_TIMEOUT;
        if timed_out {
            let _ = TerminateProcess(process, 1);
        }
        let mut exit_code = 0u32;
        let _ = GetExitCodeProcess(process, &mut exit_code);
        let _ = windows::Win32::Foundation::CloseHandle(process);
        timed_out
    };
    if timed_out {
        let _ = std::fs::remove_file(result_path(&request.token));
        return Err("等待管理员授权超时，请重试并在弹窗中确认".into());
    }

    let result_path = result_path(&request.token);
    let result = std::fs::read(&result_path)
        .ok()
        .and_then(|bytes| serde_json::from_slice::<ElevatedResult>(&bytes).ok());
    let _ = std::fs::remove_file(&result_path);
    match result {
        Some(value) if value.ok => Ok(()),
        Some(value) => Err(value.message),
        None if request.enabled => Err("提权进程没有返回结果，可能未完成管理员授权".into()),
        None => Err("提权进程没有返回结果".into()),
    }
}

#[cfg(not(windows))]
fn run_elevated(_request: &Request) -> Result<(), String> {
    Err("仅 Windows 支持开机自启".into())
}

/// 给前端读取当前状态。
#[tauri::command]
pub async fn autostart_status() -> AutostartStatus {
    tauri::async_runtime::spawn_blocking(query_status)
        .await
        .unwrap_or_else(|_| {
            Ok(AutostartStatus {
                error: Some("查询线程出错".into()),
                ..Default::default()
            })
        })
        .unwrap_or_else(|e| AutostartStatus {
            error: Some(e),
            ..Default::default()
        })
}

/// 开启/关闭开机自启。会弹一次 UAC，用户确认后由提权进程修改计划任务。
#[tauri::command]
pub async fn set_autostart(enabled: bool) -> Result<AutostartStatus, String> {
    tauri::async_runtime::spawn_blocking(move || {
        let exe = std::env::current_exe().map_err(|e| format!("获取程序路径失败：{e}"))?;
        let token = uuid::Uuid::new_v4().to_string();
        let request = Request {
            token: token.clone(),
            enabled,
            path: exe.to_string_lossy().to_string(),
        };
        // 防止上一次的残留结果被误读
        let _ = std::fs::remove_file(result_path(&token));
        run_elevated(&request)?;
        query_status()
    })
    .await
    .map_err(|e| format!("设置线程出错：{e}"))?
}

fn encode_hex(bytes: &[u8]) -> String {
    let mut out = String::with_capacity(bytes.len() * 2);
    for byte in bytes {
        out.push(char::from_digit((byte >> 4) as u32, 16).unwrap());
        out.push(char::from_digit((byte & 0x0f) as u32, 16).unwrap());
    }
    out
}

fn decode_hex(hex: &str) -> Result<Vec<u8>, ()> {
    if !hex.len().is_multiple_of(2) {
        return Err(());
    }
    let bytes = hex.as_bytes();
    let mut out = Vec::with_capacity(bytes.len() / 2);
    for pair in bytes.chunks(2) {
        let hi = (pair[0] as char).to_digit(16).ok_or(())?;
        let lo = (pair[1] as char).to_digit(16).ok_or(())?;
        out.push(((hi << 4) | lo) as u8);
    }
    Ok(out)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn 十六进制往返() {
        let raw = b"{\"enabled\":true,\"path\":\"C:\\Program Files\\furnace-clinet.exe\"}";
        let encoded = encode_hex(raw);
        assert_eq!(decode_hex(&encoded).unwrap(), raw);
    }

    #[test]
    fn 拒绝非法十六进制() {
        assert!(decode_hex("abc").is_err());
        assert!(decode_hex("zz").is_err());
    }

    #[cfg(windows)]
    #[test]
    fn 任务计划服务可查询() {
        // 只读查询，不改系统。默认跳过，CI/无任务计划服务的环境不会受影响。
        if std::env::var_os("FURNACE_TEST_TASK_SCHEDULER").is_none() {
            return;
        }
        let status = query_status();
        assert!(status.is_ok(), "查询失败：{status:?}");
    }
}
