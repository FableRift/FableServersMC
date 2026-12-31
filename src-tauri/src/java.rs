use crate::models::JavaInfo;
use std::collections::HashSet;
use std::path::{Path, PathBuf};
use std::process::Command;

fn java_bin_name() -> &'static str {
    if cfg!(windows) {
        "java.exe"
    } else {
        "java"
    }
}

pub fn probe_java(path: &str) -> Result<JavaInfo, String> {
    if path.trim().is_empty() {
        return Err("Java path is empty".into());
    }
    let output = Command::new(path)
        .arg("-version")
        .output()
        .map_err(|e| format!("Could not run Java at {path}: {e}"))?;
    if !output.status.success() {
        return Err(format!("Java at {path} exited with an error"));
    }
    let text = format!(
        "{}\n{}",
        String::from_utf8_lossy(&output.stdout),
        String::from_utf8_lossy(&output.stderr)
    );
    let version = extract_quoted_version(&text).unwrap_or_else(|| "unknown".to_string());
    let major = parse_major(&version)
        .ok_or_else(|| format!("Could not determine Java version from '{version}'"))?;
    let lower = text.to_lowercase();
    let vendor = if lower.contains("temurin") || lower.contains("adoptium") {
        "Eclipse Temurin"
    } else if lower.contains("graal") {
        "GraalVM"
    } else if lower.contains("microsoft") {
        "Microsoft OpenJDK"
    } else if lower.contains("corretto") {
        "Amazon Corretto"
    } else if lower.contains("zulu") {
        "Azul Zulu"
    } else if lower.contains("openjdk") {
        "OpenJDK"
    } else if lower.contains("oracle") {
        "Oracle"
    } else {
        "Java"
    };
    Ok(JavaInfo {
        path: path.to_string(),
        version,
        major,
        vendor: vendor.to_string(),
        arch: std::env::consts::ARCH.to_string(),
    })
}

fn extract_quoted_version(text: &str) -> Option<String> {
    let start = text.find('"')?;
    let rest = &text[start + 1..];
    let end = rest.find('"')?;
    let value = &rest[..end];
    if value.is_empty() {
        None
    } else {
        Some(value.to_string())
    }
}

fn parse_major(version: &str) -> Option<u32> {
    let mut parts = version.split(['.', '_', '-', '+']);
    let first = parts.next()?;
    let first_num: u32 = first.parse().ok()?;
    if first_num == 1 {
        parts.next()?.parse::<u32>().ok()
    } else {
        Some(first_num)
    }
}

fn add_candidate(set: &mut HashSet<PathBuf>, list: &mut Vec<PathBuf>, p: PathBuf) {
    if p.exists() {
        let key = std::fs::canonicalize(&p).unwrap_or_else(|_| p.clone());
        if set.insert(key) {
            list.push(p);
        }
    }
}

fn scan_jvm_dir(parent: &str, set: &mut HashSet<PathBuf>, list: &mut Vec<PathBuf>) {
    let Ok(entries) = std::fs::read_dir(parent) else {
        return;
    };
    for entry in entries.flatten() {
        let dir = entry.path();
        if !dir.is_dir() {
            continue;
        }
        if cfg!(target_os = "macos") {
            add_candidate(
                set,
                list,
                dir.join("Contents/Home/bin").join(java_bin_name()),
            );
        }
        add_candidate(set, list, dir.join("bin").join(java_bin_name()));
        add_candidate(set, list, dir.join("jre/bin").join(java_bin_name()));
        // Some distributions nest the real JDK one level deeper (e.g. /usr/lib/jvm/java-25-openjdk).
        if let Ok(inner) = std::fs::read_dir(&dir) {
            for sub in inner.flatten() {
                let sub_dir = sub.path();
                if sub_dir.is_dir() {
                    add_candidate(set, list, sub_dir.join("bin").join(java_bin_name()));
                }
            }
        }
    }
}

pub fn detect_java() -> Vec<JavaInfo> {
    let mut set: HashSet<PathBuf> = HashSet::new();
    let mut candidates: Vec<PathBuf> = Vec::new();

    // PATH entries
    if let Ok(path_var) = std::env::var("PATH") {
        for dir in std::env::split_paths(&path_var) {
            add_candidate(&mut set, &mut candidates, dir.join(java_bin_name()));
        }
    }
    if let Ok(java_home) = std::env::var("JAVA_HOME") {
        add_candidate(
            &mut set,
            &mut candidates,
            Path::new(&java_home).join("bin").join(java_bin_name()),
        );
    }

    let home = std::env::var("HOME")
        .or_else(|_| std::env::var("USERPROFILE"))
        .unwrap_or_default();
    let mut dirs: Vec<String> = vec![
        "/usr/lib/jvm".into(),
        "/usr/lib64/jvm".into(),
        "/usr/java".into(),
        "/opt/java".into(),
        "/opt/jdk".into(),
        "/opt/jdks".into(),
        "/opt".into(),
    ];
    if !home.is_empty() {
        dirs.push(format!("{home}/.sdkman/candidates/java"));
        dirs.push(format!("{home}/.jdks"));
        dirs.push(format!("{home}/.gradle/jdks"));
        dirs.push(format!("{home}/.local/share/mise/installs/java"));
        dirs.push(format!("{home}/.asdf/installs/java"));
        dirs.push(format!("{home}/Library/Java/JavaVirtualMachines"));
    }
    if cfg!(windows) {
        for var in ["ProgramFiles", "ProgramFiles(x86)"] {
            if let Ok(base) = std::env::var(var) {
                dirs.push(format!("{base}/Java"));
                dirs.push(format!("{base}/Eclipse Adoptium"));
                dirs.push(format!("{base}/Microsoft"));
                dirs.push(format!("{base}/Zulu"));
                dirs.push(format!("{base}/Amazon Corretto"));
                dirs.push(format!("{base}/BellSoft"));
            }
        }
        if !home.is_empty() {
            dirs.push(format!("{home}/.jdks"));
        }
    }
    for dir in &dirs {
        scan_jvm_dir(dir, &mut set, &mut candidates);
    }

    let mut found: Vec<JavaInfo> = Vec::new();
    let mut seen_paths: HashSet<String> = HashSet::new();
    for cand in candidates {
        let path_str = cand.to_string_lossy().to_string();
        if let Ok(info) = probe_java(&path_str) {
            let key = std::fs::canonicalize(&cand)
                .map(|p| p.to_string_lossy().to_string())
                .unwrap_or_else(|_| info.path.clone());
            if seen_paths.insert(key) {
                found.push(info);
            }
        }
    }
    found.sort_by(|a, b| {
        b.major
            .cmp(&a.major)
            .then_with(|| b.version.cmp(&a.version))
    });
    found
}
