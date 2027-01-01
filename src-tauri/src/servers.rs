use crate::java::{detect_java, probe_java};
use crate::loaders::{install_loader, is_known_loader};
use crate::models::*;
use crate::state::{get_process_usage, runtime_ring_push, AppState, Runtime};
use crate::util::*;
use std::collections::HashMap;
use std::fs::{self, OpenOptions};
use std::io::{BufRead, BufReader, Read, Write};
use std::net::TcpListener;
use std::path::Path;
use std::process::{Command, Stdio};
use std::sync::Arc;
use std::time::Duration;
use tauri::{AppHandle, State};
use tauri_plugin_opener::OpenerExt;
use walkdir::WalkDir;

pub fn port_free(port: u16) -> bool {
    if port == 0 {
        return false;
    }
    TcpListener::bind(("0.0.0.0", port)).is_ok()
}

fn configured_ports(state: &AppState, except: Option<&str>) -> std::collections::HashSet<u16> {
    state
        .list_servers()
        .into_iter()
        .filter(|s| Some(s.id.as_str()) != except)
        .map(|s| s.port)
        .collect()
}

pub fn suggest_port_inner(state: &AppState) -> u16 {
    let used = configured_ports(state, None);
    for port in 25565..26565u16 {
        if !used.contains(&port) && port_free(port) {
            return port;
        }
    }
    25565
}

#[tauri::command]
pub fn suggest_port(state: State<'_, Arc<AppState>>) -> u16 {
    suggest_port_inner(&state)
}

#[tauri::command]
pub fn get_meta(state: State<'_, Arc<AppState>>) -> AppMeta {
    let java = detect_java();
    let mut sys = sysinfo::System::new();
    sys.refresh_memory();
    let total_memory_mb = sys.total_memory() / 1024 / 1024;
    AppMeta {
        app_name: "Fable Servers".into(),
        version: env!("CARGO_PKG_VERSION").into(),
        os: std::env::consts::OS.into(),
        arch: std::env::consts::ARCH.into(),
        data_dir: state.data_dir.to_string_lossy().to_string(),
        servers_dir: state.servers_dir.to_string_lossy().to_string(),
        java,
        total_memory_mb,
        local_ip: local_ip(),
        default_port: suggest_port_inner(&state),
        demo_mode: false,
        database_engine: "SQLite".into(),
        database_path: state.database_path.to_string_lossy().to_string(),
    }
}

#[tauri::command]
pub fn probe_java_cmd(path: String) -> Result<JavaInfo, String> {
    probe_java(&path)
}

#[tauri::command]
pub async fn get_game_versions(
    loader: String,
    state: State<'_, Arc<AppState>>,
) -> Result<Vec<GameVersion>, String> {
    crate::loaders::get_game_versions(&state.client, &loader).await
}

#[tauri::command]
pub async fn get_loader_builds(
    loader: String,
    mc_version: String,
    state: State<'_, Arc<AppState>>,
) -> Result<Vec<LoaderBuild>, String> {
    crate::loaders::get_loader_builds(&state.client, &loader, &mc_version).await
}

#[tauri::command]
pub fn list_servers(state: State<'_, Arc<AppState>>) -> Vec<ServerConfig> {
    state.list_servers()
}

fn validate_settings(
    name: &str,
    port: u16,
    mem_min: u32,
    mem_max: u32,
    state: &AppState,
    except: Option<&str>,
) -> Result<(), String> {
    if name.trim().is_empty() {
        return Err("Server name is required".into());
    }
    if name.chars().count() > 60 {
        return Err("Server name is too long (max 60 characters)".into());
    }
    if port < 1 {
        return Err("Port must be between 1 and 65535".into());
    }
    if mem_max < 256 {
        return Err("Maximum memory must be at least 256 MB".into());
    }
    if mem_min > mem_max {
        return Err("Minimum memory cannot be greater than maximum memory".into());
    }
    let used = configured_ports(state, except);
    if used.contains(&port) {
        return Err(format!("Port {port} is already assigned to another server"));
    }
    Ok(())
}

async fn create_server_inner(
    app: &AppHandle,
    state: &Arc<AppState>,
    req: CreateServerRequest,
) -> Result<ServerConfig, String> {
    let id = req.id.trim().to_string();
    sanitize_server_id(&id)?;
    if state.server_exists(&id) {
        return Err("A server with that id already exists".into());
    }
    if !req.eula_accepted {
        return Err("You must accept the Minecraft EULA to create a server".into());
    }
    let loader = req.loader.trim().to_lowercase();
    if !is_known_loader(&loader) {
        return Err(format!("Unknown server software: {loader}"));
    }
    if req.mc_version.trim().is_empty() {
        return Err("A Minecraft version is required".into());
    }
    validate_settings(
        &req.name,
        req.port,
        req.memory_min_mb,
        req.memory_max_mb,
        state,
        None,
    )?;
    if req.memory_min_mb > 0 && req.memory_min_mb < 128 {
        return Err("Minimum memory must be at least 128 MB (or 0 to match maximum)".into());
    }
    let java_path = if req.java_path.trim().is_empty() {
        "java".into()
    } else {
        req.java_path.trim().to_string()
    };
    let java_info =
        probe_java(&java_path).map_err(|e| format!("{e}. Choose a valid Java installation."))?;

    let dir = state.server_dir(&id)?;
    fs::create_dir_all(dir.join(".fable"))
        .map_err(|e| format!("Could not create server directory: {e}"))?;
    fs::create_dir_all(dir.join("logs")).ok();

    let mut cfg = ServerConfig {
        id: id.clone(),
        name: req.name.trim().to_string(),
        loader,
        loader_version: req.loader_version.clone().filter(|s| !s.is_empty()),
        mc_version: req.mc_version.trim().to_string(),
        java_path,
        java_major: Some(java_info.major),
        memory_min_mb: if req.memory_min_mb == 0 {
            req.memory_max_mb
        } else {
            req.memory_min_mb
        },
        memory_max_mb: req.memory_max_mb,
        port: req.port,
        eula_accepted: true,
        jvm_args: req.jvm_args.trim().to_string(),
        jar_file: "server.jar".into(),
        launch_kind: "jar".into(),
        modpack: None,
        created_at: now_iso(),
        last_started_at: None,
        auto_start: false,
        auto_restart: false,
        auto_restart_delay_secs: 10,
        notes: String::new(),
    };
    state.save_server(&cfg)?;

    let result: Result<(), String> = async {
        emit_progress(app, &id, 2, "prepare", "Preparing server directory…", false);
        let has_modpack = req
            .modpack_version_id
            .as_ref()
            .map(|s| !s.is_empty())
            .unwrap_or(false)
            || req
                .local_modpack_path
                .as_ref()
                .map(|s| !s.is_empty())
                .unwrap_or(false);
        let has_launcher_instance = req
            .launcher_instance_path
            .as_ref()
            .map(|s| !s.trim().is_empty())
            .unwrap_or(false);
        if has_modpack && has_launcher_instance {
            return Err(
                "Choose either a modpack or a launcher instance to import, not both.".into(),
            );
        }
        if has_launcher_instance {
            crate::launcher_import::prepare_launcher_instance(app, state, &mut cfg, &req).await?;
            state.save_server(&cfg)?;
        } else if has_modpack {
            crate::modpacks::prepare_pack(app, state, &mut cfg, &req).await?;
            state.save_server(&cfg)?;
        }
        emit_progress(
            app,
            &id,
            4,
            "software",
            &format!("Installing {}…", cfg.loader),
            false,
        );
        install_loader(app, state, &mut cfg).await?;
        state.save_server(&cfg)?;
        if has_launcher_instance {
            emit_progress(
                app,
                &id,
                88,
                "launcher",
                "Copying server mods and configs from the launcher instance…",
                false,
            );
            crate::launcher_import::apply_launcher_instance(app, state, &cfg).await?;
        } else if has_modpack {
            emit_progress(
                app,
                &id,
                88,
                "modpack",
                "Applying modpack files and overrides…",
                false,
            );
            crate::modpacks::apply_staged_pack(app, state, &cfg).await?;
        }
        emit_progress(
            app,
            &id,
            97,
            "finalize",
            "Writing server configuration…",
            false,
        );
        finalize_new_server(state, &cfg)?;
        state.save_server(&cfg)?;
        emit_progress(app, &id, 100, "done", "Server created successfully", false);
        Ok(())
    }
    .await;

    if let Err(err) = result {
        let _ = fs::remove_dir_all(&dir);
        let _ = state.delete_server_record(&id);
        return Err(err);
    }
    Ok(cfg)
}

#[tauri::command]
pub async fn create_server(
    app: AppHandle,
    state: State<'_, Arc<AppState>>,
    req: CreateServerRequest,
) -> Result<ServerConfig, String> {
    let state = state.inner().clone();
    create_server_inner(&app, &state, req).await
}

fn finalize_new_server(state: &AppState, cfg: &ServerConfig) -> Result<(), String> {
    let dir = state.server_dir(&cfg.id)?;
    fs::write(dir.join("eula.txt"), "# By changing this to true you agree to the Minecraft EULA (https://aka.ms/MinecraftEULA)\neula=true\n")
        .map_err(|e| format!("Could not write eula.txt: {e}"))?;
    let props_path = dir.join("server.properties");
    let existing = fs::read_to_string(&props_path).unwrap_or_default();
    let mut map: Vec<(String, String)> = if existing.trim().is_empty() {
        crate::properties::default_property_pairs(&cfg.name, cfg.port)
    } else {
        crate::properties::parse_properties(&existing)
    };
    let set = |map: &mut Vec<(String, String)>, key: &str, val: &str| {
        if let Some(entry) = map.iter_mut().find(|(k, _)| k == key) {
            entry.1 = val.to_string();
        } else {
            map.push((key.to_string(), val.to_string()));
        }
    };
    set(&mut map, "server-port", &cfg.port.to_string());
    if !map.iter().any(|(k, _)| k == "motd")
        || map
            .iter()
            .any(|(k, v)| k == "motd" && v == "A Minecraft Server")
    {
        if existing.trim().is_empty() {
            // keep default MOTD unless empty
            if cfg.name.len() <= 59 {
                set(&mut map, "motd", &cfg.name);
            }
        }
    }
    crate::properties::write_property_pairs(&props_path, &map)?;
    Ok(())
}

#[tauri::command]
pub fn update_server(
    state: State<'_, Arc<AppState>>,
    req: UpdateServerRequest,
) -> Result<ServerConfig, String> {
    let mut cfg = state.load_server(&req.id)?;
    validate_settings(
        &req.name,
        req.port,
        req.memory_min_mb,
        req.memory_max_mb,
        &state,
        Some(&req.id),
    )?;
    if req.memory_min_mb > 0 && req.memory_min_mb < 128 {
        return Err("Minimum memory must be at least 128 MB (or 0 to match maximum)".into());
    }
    if req.java_path.trim().is_empty() {
        return Err("Java path cannot be empty".into());
    }
    cfg.name = req.name.trim().to_string();
    cfg.java_path = req.java_path.trim().to_string();
    cfg.java_major = req.java_major;
    cfg.memory_max_mb = req.memory_max_mb;
    cfg.memory_min_mb = if req.memory_min_mb == 0 {
        req.memory_max_mb
    } else {
        req.memory_min_mb
    };
    cfg.port = req.port;
    cfg.jvm_args = req.jvm_args.trim().to_string();
    cfg.auto_start = req.auto_start;
    cfg.auto_restart = req.auto_restart;
    cfg.auto_restart_delay_secs = req.auto_restart_delay_secs.clamp(1, 3600);
    cfg.notes = req.notes;
    state.save_server(&cfg)?;
    Ok(cfg)
}

#[tauri::command]
pub fn delete_server(state: State<'_, Arc<AppState>>, id: String) -> Result<(), String> {
    let removed = state.lock_runtimes().remove(&id);
    if let Some(mut rt) = removed {
        if let Some(mut child) = rt.child.take() {
            let _ = child.kill();
            let _ = child.wait();
        }
    }
    state.delete_server_files(&id)
}

fn jvm_args_vec(cfg: &ServerConfig) -> Vec<String> {
    cfg.jvm_args
        .split_whitespace()
        .filter(|s| !s.trim().is_empty())
        .map(|s| s.to_string())
        .collect()
}

fn write_user_jvm_args(dir: &Path, cfg: &ServerConfig) -> Result<(), String> {
    let min = if cfg.memory_min_mb == 0 {
        cfg.memory_max_mb
    } else {
        cfg.memory_min_mb
    };
    let mut text = String::new();
    text.push_str(&format!("-Xms{}M\n-Xmx{}M\n", min, cfg.memory_max_mb));
    for arg in jvm_args_vec(cfg) {
        text.push_str(&arg);
        text.push('\n');
    }
    fs::write(dir.join("user_jvm_args.txt"), text)
        .map_err(|e| format!("Could not write user_jvm_args.txt: {e}"))
}

fn append_system_log(app: &AppHandle, state: &AppState, id: &str, line: &str) {
    let entry = LogLine {
        ts: now_ts(),
        line: line.to_string(),
        stream: "system".into(),
    };
    {
        let mut runtimes = state.lock_runtimes();
        if let Some(rt) = runtimes.get_mut(id) {
            runtime_ring_push(rt, entry.clone());
        }
    }
    if let Ok(dir) = state.server_dir(id) {
        if let Ok(mut f) = OpenOptions::new()
            .create(true)
            .append(true)
            .open(dir.join(".fable").join("console.log"))
        {
            let _ = writeln!(f, "{line}");
        }
    }
    emit_log(app, id, &entry);
}

fn reader_thread<R: Read + Send + 'static>(
    app: AppHandle,
    state: Arc<AppState>,
    id: String,
    generation: u64,
    reader: R,
    stream: &'static str,
) {
    std::thread::spawn(move || {
        let log_path = state
            .server_dir(&id)
            .map(|d| d.join(".fable").join("console.log"))
            .ok();
        let mut log_file =
            log_path.and_then(|p| OpenOptions::new().create(true).append(true).open(p).ok());
        let mut buf_reader = BufReader::new(reader);
        let mut buf: Vec<u8> = Vec::new();
        loop {
            buf.clear();
            match buf_reader.read_until(b'\n', &mut buf) {
                Ok(0) => break,
                Ok(_) => {
                    let raw = String::from_utf8_lossy(&buf);
                    let clean = strip_ansi(raw.trim_end_matches(['\r', '\n']));
                    if clean.is_empty() {
                        continue;
                    }
                    if let Some(f) = log_file.as_mut() {
                        let _ = writeln!(f, "{clean}");
                    }
                    let entry = LogLine {
                        ts: now_ts(),
                        line: clean.clone(),
                        stream: stream.to_string(),
                    };
                    let status_change = {
                        let mut runtimes = state.lock_runtimes();
                        let Some(rt) = runtimes.get_mut(&id) else {
                            continue;
                        };
                        if rt.generation != generation {
                            continue;
                        }
                        let change = handle_log_line(rt, &clean);
                        runtime_ring_push(rt, entry.clone());
                        change
                    };
                    emit_log(&app, &id, &entry);
                    if let Some(status) = status_change {
                        emit_status(&app, &id, &status, None);
                    }
                }
                Err(_) => break,
            }
        }
    });
}

fn handle_log_line(rt: &mut Runtime, line: &str) -> Option<String> {
    let mut status_change = None;
    if line.contains("Done (") && line.contains("For help") && rt.status == "starting" {
        rt.status = "running".into();
        status_change = Some("running".into());
    }
    if let Some(idx) = line.find(" joined the game") {
        let prefix = &line[..idx];
        if let Some(name) = prefix.split_whitespace().last() {
            let name = name.trim_matches(|c| c == '<' || c == '>' || c == '[' || c == ']');
            if !name.is_empty() {
                rt.players.insert(name.to_string());
            }
        }
    }
    if let Some(idx) = line.find(" left the game") {
        let prefix = &line[..idx];
        if let Some(name) = prefix.split_whitespace().last() {
            let name = name.trim_matches(|c| c == '<' || c == '>' || c == '[' || c == ']');
            rt.players.remove(name);
        }
    }
    status_change
}

fn spawn_monitor(app: AppHandle, state: Arc<AppState>, id: String, generation: u64) {
    std::thread::spawn(move || loop {
        std::thread::sleep(Duration::from_millis(350));
        let outcome: Option<(Option<i32>, bool)> = {
            let mut runtimes = state.lock_runtimes();
            let Some(rt) = runtimes.get_mut(&id) else {
                return;
            };
            if rt.generation != generation {
                return;
            }
            let Some(child) = rt.child.as_mut() else {
                return;
            };
            match child.try_wait() {
                Ok(Some(status)) => {
                    rt.child.take();
                    rt.stdin.take();
                    let code = status.code();
                    let stopping = rt.stop_requested;
                    let crashed = !stopping && code != Some(0);
                    rt.status = if crashed {
                        "crashed".into()
                    } else {
                        "stopped".into()
                    };
                    rt.pid = None;
                    rt.started_at = None;
                    rt.exit_code = code;
                    rt.players.clear();
                    rt.stop_requested = false;
                    Some((code, crashed))
                }
                Ok(None) => None,
                Err(_) => {
                    rt.child.take();
                    rt.stdin.take();
                    rt.status = "crashed".into();
                    rt.pid = None;
                    rt.started_at = None;
                    rt.players.clear();
                    Some((None, true))
                }
            }
        };
        if let Some((code, crashed)) = outcome {
            let status = if crashed { "crashed" } else { "stopped" };
            let line = if crashed {
                format!(
                    "Server process exited unexpectedly (exit code {}).",
                    code.map(|c| c.to_string())
                        .unwrap_or_else(|| "unknown".into())
                )
            } else {
                "Server stopped.".to_string()
            };
            append_system_log(&app, &state, &id, &line);
            emit_status(&app, &id, status, code);
            crate::cloud::on_server_stopped(app.clone(), state.clone(), id.clone());
            if crashed {
                let auto = state
                    .load_server(&id)
                    .map(|c| c.auto_restart)
                    .unwrap_or(false);
                if auto {
                    let delay = state
                        .load_server(&id)
                        .map(|c| c.auto_restart_delay_secs.clamp(1, 3600))
                        .unwrap_or(10);
                    append_system_log(
                        &app,
                        &state,
                        &id,
                        &format!("Auto-restart is enabled. Restarting in {delay}s…"),
                    );
                    let app2 = app.clone();
                    let state2 = state.clone();
                    let id2 = id.clone();
                    tauri::async_runtime::spawn(async move {
                        tokio::time::sleep(Duration::from_secs(delay as u64)).await;
                        let still_configured = state2
                            .load_server(&id2)
                            .map(|c| c.auto_restart)
                            .unwrap_or(false);
                        if still_configured && !state2.is_active(&id2) {
                            if let Err(e) = crate::cloud::start_server_checked(
                                app2.clone(),
                                state2.clone(),
                                id2.clone(),
                            )
                            .await
                            {
                                append_system_log(
                                    &app2,
                                    &state2,
                                    &id2,
                                    &format!("Auto-restart failed: {e}"),
                                );
                                emit_error(&app2, Some(&id2), &format!("Auto-restart failed: {e}"));
                            }
                        }
                    });
                }
            }
            return;
        }
    });
}

pub fn start_server_inner(app: AppHandle, state: Arc<AppState>, id: String) -> Result<(), String> {
    let cfg = state.load_server(&id)?;
    {
        let runtimes = state.lock_runtimes();
        if let Some(rt) = runtimes.get(&id) {
            if status_is_active(&rt.status) && rt.child.is_some() {
                return Err("Server is already running".into());
            }
        }
    }
    let dir = state.server_dir(&id)?;
    if !dir.exists() {
        return Err("Server directory is missing".into());
    }
    if !port_free(cfg.port) {
        return Err(format!(
            "Port {} is already in use by another process. Change the port in Server Settings or close the other program.",
            cfg.port
        ));
    }
    let java = probe_java(&cfg.java_path)
        .map_err(|e| format!("{e}. Select a valid Java installation in Server Settings → Java."))?;
    let required = recommended_java(&cfg.mc_version);
    if let Some(req) = required {
        if java.major < req {
            return Err(format!(
                "This server needs Java {req} or newer, but '{}' is Java {}. Select a newer Java in Server Settings → Java.",
                cfg.java_path, java.major
            ));
        }
    }

    let proxy = is_proxy(&cfg.loader);
    let min_mem = if cfg.memory_min_mb == 0 {
        cfg.memory_max_mb
    } else {
        cfg.memory_min_mb
    };
    let mut command;
    if cfg.launch_kind == "run_script" {
        write_user_jvm_args(&dir, &cfg)?;
        let script = if cfg.jar_file.is_empty() {
            "run.sh"
        } else {
            cfg.jar_file.as_str()
        };
        let script_path = dir.join(script);
        if !script_path.exists() {
            return Err(format!(
                "Launch script '{script}' was not found in the server folder"
            ));
        }
        if cfg!(windows) {
            command = Command::new("cmd");
            command.args(["/C", script]);
        } else {
            command = Command::new("bash");
            command.arg(script);
        }
        if !proxy {
            command.arg("nogui");
        }
        // Forge/NeoForge launch scripts call plain `java`, so make sure they pick the
        // Java runtime configured for this server rather than whatever is first on PATH.
        if let Ok(canon) = std::fs::canonicalize(&cfg.java_path) {
            if canon.is_file() {
                if let Some(bin_dir) = canon.parent() {
                    let mut paths = vec![bin_dir.to_path_buf()];
                    if let Some(existing) = std::env::var_os("PATH") {
                        paths.extend(std::env::split_paths(&existing));
                    }
                    if let Ok(joined) = std::env::join_paths(paths) {
                        command.env("PATH", joined);
                    }
                }
            }
        }
    } else {
        let jar = if cfg.jar_file.is_empty() {
            "server.jar"
        } else {
            cfg.jar_file.as_str()
        };
        if !dir.join(jar).exists() {
            return Err(format!(
                "Server jar '{jar}' was not found. The installation may be incomplete."
            ));
        }
        command = Command::new(&cfg.java_path);
        command.arg(format!("-Xms{min_mem}M"));
        command.arg(format!("-Xmx{}M", cfg.memory_max_mb));
        for arg in jvm_args_vec(&cfg) {
            command.arg(arg);
        }
        command.arg("-jar").arg(jar);
        if !proxy {
            command.arg("nogui");
        }
    }
    command
        .current_dir(&dir)
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped());

    let _ = fs::write(dir.join(".fable").join("console.log"), "");
    let mut child = command
        .spawn()
        .map_err(|e| format!("Could not start Java ('{}'): {e}", cfg.java_path))?;
    let stdin = child.stdin.take();
    let stdout = child.stdout.take();
    let stderr = child.stderr.take();
    let pid = child.id();
    let started = now_ts();

    let generation = {
        let mut runtimes = state.lock_runtimes();
        let rt = runtimes.entry(id.clone()).or_default();
        rt.generation += 1;
        rt.child = Some(child);
        rt.stdin = stdin;
        rt.status = "starting".into();
        rt.pid = Some(pid);
        rt.started_at = Some(started);
        rt.stop_requested = false;
        rt.logs.clear();
        rt.players.clear();
        rt.exit_code = None;
        rt.generation
    };
    if let Some(mut updated) = state.load_server(&id).ok() {
        updated.last_started_at = Some(now_iso());
        updated.java_major = Some(java.major);
        let _ = state.save_server(&updated);
    }
    emit_status(&app, &id, "starting", None);
    append_system_log(
        &app,
        &state,
        &id,
        &format!(
            "Starting {} — {} {} with Java {} ({} MB – {} MB RAM)",
            cfg.name, cfg.loader, cfg.mc_version, java.major, min_mem, cfg.memory_max_mb
        ),
    );
    if let Some(out) = stdout {
        reader_thread(
            app.clone(),
            state.clone(),
            id.clone(),
            generation,
            out,
            "stdout",
        );
    }
    if let Some(err) = stderr {
        reader_thread(
            app.clone(),
            state.clone(),
            id.clone(),
            generation,
            err,
            "stderr",
        );
    }
    spawn_monitor(app, state, id, generation);
    Ok(())
}

#[tauri::command]
pub async fn start_server(
    app: AppHandle,
    state: State<'_, Arc<AppState>>,
    id: String,
) -> Result<(), String> {
    let state = state.inner().clone();
    crate::cloud::start_server_checked(app, state, id).await
}

pub fn request_stop(state: &AppState, id: &str) -> Result<(), String> {
    let cfg = state.load_server(id)?;
    let cmd = if is_proxy(&cfg.loader) { "end" } else { "stop" };
    let mut runtimes = state.lock_runtimes();
    let rt = runtimes.get_mut(id).ok_or("Server is not running")?;
    if !status_is_active(&rt.status) || rt.child.is_none() {
        return Err("Server is not running".into());
    }
    if rt.status == "stopping" {
        return Err("Server is already stopping".into());
    }
    let Some(stdin) = rt.stdin.as_mut() else {
        return Err("Server console is not available. Use Force kill instead.".into());
    };
    rt.stop_requested = true;
    rt.status = "stopping".into();
    writeln!(stdin, "{cmd}").map_err(|e| format!("Could not send stop command: {e}"))?;
    let _ = stdin.flush();
    Ok(())
}

#[tauri::command]
pub fn stop_server(
    app: AppHandle,
    state: State<'_, Arc<AppState>>,
    id: String,
) -> Result<(), String> {
    request_stop(&state, &id)?;
    emit_status(&app, &id, "stopping", None);
    Ok(())
}

#[tauri::command]
pub fn kill_server(
    app: AppHandle,
    state: State<'_, Arc<AppState>>,
    id: String,
) -> Result<(), String> {
    {
        let mut runtimes = state.lock_runtimes();
        let rt = runtimes.get_mut(&id).ok_or("Server is not running")?;
        if rt.child.is_none() {
            return Err("Server is not running".into());
        }
        rt.stop_requested = true;
        rt.status = "stopping".into();
        if let Some(child) = rt.child.as_mut() {
            child
                .kill()
                .map_err(|e| format!("Could not kill server process: {e}"))?;
        }
    }
    emit_status(&app, &id, "stopping", None);
    Ok(())
}

pub async fn restart_server_inner(
    app: AppHandle,
    state: Arc<AppState>,
    id: String,
) -> Result<(), String> {
    let active = state.is_active(&id);
    if active {
        let _ = request_stop(&state, &id);
        // Wait for graceful shutdown
        let mut stopped = false;
        for _ in 0..150 {
            tokio::time::sleep(Duration::from_millis(200)).await;
            if !state.is_active(&id) {
                stopped = true;
                break;
            }
        }
        if !stopped {
            {
                let mut runtimes = state.lock_runtimes();
                if let Some(rt) = runtimes.get_mut(&id) {
                    rt.stop_requested = true;
                    if let Some(child) = rt.child.as_mut() {
                        let _ = child.kill();
                    }
                }
            }
            for _ in 0..25 {
                tokio::time::sleep(Duration::from_millis(200)).await;
                if !state.is_active(&id) {
                    break;
                }
            }
        }
        tokio::time::sleep(Duration::from_millis(300)).await;
    }
    crate::cloud::start_server_checked(app, state, id).await
}

#[tauri::command]
pub fn restart_server(
    app: AppHandle,
    state: State<'_, Arc<AppState>>,
    id: String,
) -> Result<(), String> {
    let state = state.inner().clone();
    tauri::async_runtime::spawn(async move {
        if let Err(e) = restart_server_inner(app.clone(), state.clone(), id.clone()).await {
            emit_error(&app, Some(&id), &e);
            let view = state.runtime_view(&id);
            if view.status != "crashed" {
                emit_status(&app, &id, &view.status, view.exit_code);
            }
        }
    });
    Ok(())
}

pub fn send_command_inner(
    app: &AppHandle,
    state: &AppState,
    id: &str,
    command: &str,
) -> Result<(), String> {
    let command = command.trim();
    if command.is_empty() {
        return Err("Command is empty".into());
    }
    if command.contains('\n') || command.contains('\r') {
        return Err("Commands must be a single line".into());
    }
    {
        let mut runtimes = state.lock_runtimes();
        let rt = runtimes.get_mut(id).ok_or("Server is not running")?;
        if !status_is_active(&rt.status) || rt.child.is_none() {
            return Err("Server is not running".into());
        }
        let Some(stdin) = rt.stdin.as_mut() else {
            return Err("Server console is not available".into());
        };
        writeln!(stdin, "{command}").map_err(|e| format!("Could not send command: {e}"))?;
        let _ = stdin.flush();
        let entry = LogLine {
            ts: now_ts(),
            line: format!("> {command}"),
            stream: "command".into(),
        };
        runtime_ring_push(rt, entry.clone());
        emit_log(app, id, &entry);
    }
    Ok(())
}

#[tauri::command]
pub fn send_command(
    app: AppHandle,
    state: State<'_, Arc<AppState>>,
    id: String,
    command: String,
) -> Result<(), String> {
    send_command_inner(&app, &state, &id, &command)
}

#[tauri::command]
pub fn get_logs(state: State<'_, Arc<AppState>>, id: String) -> Result<Vec<LogLine>, String> {
    {
        let runtimes = state.lock_runtimes();
        if let Some(rt) = runtimes.get(&id) {
            if !rt.logs.is_empty() {
                return Ok(rt.logs.iter().cloned().collect());
            }
        }
    }
    let path = state.server_dir(&id)?.join(".fable").join("console.log");
    let Ok(content) = fs::read_to_string(path) else {
        return Ok(vec![]);
    };
    let lines: Vec<&str> = content.lines().collect();
    let start = lines.len().saturating_sub(2000);
    let out = lines[start..]
        .iter()
        .map(|line| LogLine {
            ts: 0,
            line: line.to_string(),
            stream: if line.starts_with('>') {
                "command".into()
            } else {
                "stdout".into()
            },
        })
        .collect();
    Ok(out)
}

#[tauri::command]
pub fn get_runtime(state: State<'_, Arc<AppState>>, id: String) -> RuntimeView {
    state.runtime_view(&id)
}

#[tauri::command]
pub fn get_runtimes(state: State<'_, Arc<AppState>>) -> Vec<RuntimeView> {
    state
        .list_servers()
        .into_iter()
        .map(|s| state.runtime_view(&s.id))
        .collect()
}

#[tauri::command]
pub fn get_server_stats(state: State<'_, Arc<AppState>>, id: String) -> ServerStats {
    let view = state.runtime_view(&id);
    let (cpu, mem) = if view.pid.is_some() {
        get_process_usage(&state, view.pid)
    } else {
        (0.0, 0)
    };
    stats_from_view(&view, cpu, mem, mem as f64 / 1024.0 / 1024.0)
}

fn dir_size(path: &Path) -> u64 {
    WalkDir::new(path)
        .follow_links(false)
        .into_iter()
        .filter_map(|e| e.ok())
        .filter_map(|e| e.metadata().ok())
        .filter(|m| m.is_file())
        .map(|m| m.len())
        .sum()
}

#[tauri::command]
pub async fn get_disk_usage(
    state: State<'_, Arc<AppState>>,
    id: String,
) -> Result<DiskUsage, String> {
    let dir = state.server_dir(&id)?;
    tokio::task::spawn_blocking(move || {
        let mut map: HashMap<String, u64> = HashMap::new();
        let mut total: u64 = 0;
        let Ok(entries) = fs::read_dir(&dir) else {
            return DiskUsage {
                total_bytes: 0,
                breakdown: vec![],
            };
        };
        for entry in entries.flatten() {
            let path = entry.path();
            let name = entry.file_name().to_string_lossy().to_string();
            let bytes = if path.is_dir() {
                dir_size(&path)
            } else {
                entry.metadata().map(|m| m.len()).unwrap_or(0)
            };
            total += bytes;
            let label = if path.is_dir() {
                name
            } else if name.ends_with(".jar") {
                "Server jars".to_string()
            } else {
                "Root files".to_string()
            };
            *map.entry(label).or_insert(0) += bytes;
        }
        let mut breakdown: Vec<DirUsage> = map
            .into_iter()
            .map(|(name, bytes)| DirUsage { name, bytes })
            .filter(|d| d.bytes > 0)
            .collect();
        breakdown.sort_by(|a, b| b.bytes.cmp(&a.bytes));
        DiskUsage {
            total_bytes: total,
            breakdown,
        }
    })
    .await
    .map_err(|e| format!("Could not measure disk usage: {e}"))
}

#[tauri::command]
pub fn open_server_path(
    app: AppHandle,
    state: State<'_, Arc<AppState>>,
    id: String,
    rel_path: String,
) -> Result<(), String> {
    let path = state.disk_path(&id, &rel_path)?;
    if !path.exists() {
        return Err("That file or folder no longer exists".into());
    }
    app.opener()
        .open_path(path.to_string_lossy().to_string(), None::<&str>)
        .map_err(|e| format!("Could not open folder: {e}"))
}

#[tauri::command]
pub fn open_data_dir(app: AppHandle, state: State<'_, Arc<AppState>>) -> Result<(), String> {
    let dir = state.data_dir.clone();
    fs::create_dir_all(&dir).ok();
    app.opener()
        .open_path(dir.to_string_lossy().to_string(), None::<&str>)
        .map_err(|e| format!("Could not open data folder: {e}"))
}

#[tauri::command]
pub fn open_external_url(app: AppHandle, url: String) -> Result<(), String> {
    if !(url.starts_with("https://") || url.starts_with("http://")) {
        return Err("Only http(s) links can be opened".into());
    }
    app.opener()
        .open_url(url, None::<&str>)
        .map_err(|e| format!("Could not open link: {e}"))
}
