use crate::models::PropertyEntry;
use crate::state::AppState;
use std::fs;
use std::path::Path;
use std::sync::Arc;
use tauri::State;

pub fn default_property_pairs(name: &str, port: u16) -> Vec<(String, String)> {
    let _ = name;
    [
        ("server-port", port.to_string()),
        ("server-ip", "".into()),
        ("max-players", "20".into()),
        ("view-distance", "10".into()),
        ("simulation-distance", "10".into()),
        ("entity-broadcast-range-percentage", "100".into()),
        ("sync-chunk-writes", "true".into()),
        ("motd", "A Minecraft Server".into()),
        ("difficulty", "easy".into()),
        ("gamemode", "survival".into()),
        ("force-gamemode", "false".into()),
        ("hardcore", "false".into()),
        ("pvp", "true".into()),
        ("allow-nether", "true".into()),
        ("allow-flight", "false".into()),
        ("spawn-monsters", "true".into()),
        ("spawn-animals", "true".into()),
        ("spawn-npcs", "true".into()),
        ("generate-structures", "true".into()),
        ("level-name", "world".into()),
        ("level-seed", "".into()),
        ("level-type", "minecraft:normal".into()),
        ("max-world-size", "29999984".into()),
        ("spawn-protection", "16".into()),
        ("enable-command-block", "false".into()),
        ("function-permission-level", "2".into()),
        ("op-permission-level", "4".into()),
        ("player-idle-timeout", "0".into()),
        ("require-resource-pack", "false".into()),
        ("resource-pack", "".into()),
        ("resource-pack-prompt", "".into()),
        ("resource-pack-sha1", "".into()),
        ("resource-pack-id", "".into()),
        ("white-list", "false".into()),
        ("enforce-whitelist", "false".into()),
        ("enforce-secure-profile", "true".into()),
        ("online-mode", "true".into()),
        ("prevent-proxy-connections", "false".into()),
        ("network-compression-threshold", "256".into()),
        ("max-tick-time", "60000".into()),
        ("max-chained-neighbor-updates", "1000000".into()),
        ("rate-limit", "0".into()),
        ("hide-online-players", "false".into()),
        ("enable-status", "true".into()),
        ("enable-query", "false".into()),
        ("query.port", port.to_string()),
        ("enable-rcon", "false".into()),
        ("rcon.port", "25575".into()),
        ("rcon.password", "".into()),
        ("broadcast-rcon-to-ops", "true".into()),
        ("broadcast-console-to-ops", "true".into()),
        ("log-ips", "true".into()),
        ("pause-when-empty-seconds", "60".into()),
        ("initial-enabled-packs", "vanilla".into()),
        ("initial-disabled-packs", "".into()),
        ("text-filtering-config", "".into()),
        ("bug-report-link", "".into()),
        ("accepts-transfers", "false".into()),
        ("region-file-compression", "deflate".into()),
        ("use-native-transport", "true".into()),
        ("enable-jmx-monitoring", "false".into()),
        ("snooper-enabled", "false".into()),
    ]
    .into_iter()
    .map(|(k, v)| (k.to_string(), v))
    .collect()
}

pub fn parse_properties(text: &str) -> Vec<(String, String)> {
    let mut out: Vec<(String, String)> = Vec::new();
    for raw in text.lines() {
        let line = raw.trim();
        if line.is_empty() || line.starts_with('#') || line.starts_with('!') {
            continue;
        }
        let (key, value) = match line.find(['=', ':']) {
            Some(idx) => {
                let k = line[..idx].trim().to_string();
                let v = line[idx + 1..].trim().to_string();
                (k, v)
            }
            None => (line.to_string(), String::new()),
        };
        if key.is_empty() {
            continue;
        }
        if let Some(existing) = out.iter_mut().find(|(k, _)| k == &key) {
            existing.1 = value;
        } else {
            out.push((key, value));
        }
    }
    out
}

pub fn serialize_properties(pairs: &[(String, String)]) -> String {
    let mut out = String::from("#Minecraft server properties\n#Managed by Fable Servers\n");
    for (k, v) in pairs {
        out.push_str(k);
        out.push('=');
        out.push_str(&v.replace(['\r', '\n'], " "));
        out.push('\n');
    }
    out
}

pub fn write_property_pairs(path: &Path, pairs: &[(String, String)]) -> Result<(), String> {
    fs::write(path, serialize_properties(pairs))
        .map_err(|e| format!("Could not write server.properties: {e}"))
}

pub fn read_property_pairs(path: &Path) -> Vec<(String, String)> {
    fs::read_to_string(path)
        .map(|t| parse_properties(&t))
        .unwrap_or_default()
}

#[tauri::command]
pub fn read_properties(
    state: State<'_, Arc<AppState>>,
    id: String,
) -> Result<Vec<PropertyEntry>, String> {
    let path = state.disk_path(&id, "server.properties")?;
    Ok(read_property_pairs(&path)
        .into_iter()
        .map(|(key, value)| PropertyEntry { key, value })
        .collect())
}

#[tauri::command]
pub fn write_properties(
    state: State<'_, Arc<AppState>>,
    id: String,
    entries: Vec<PropertyEntry>,
) -> Result<(), String> {
    let path = state.disk_path(&id, "server.properties")?;
    let mut cleaned: Vec<(String, String)> = Vec::new();
    for e in entries {
        let key = e.key.trim().to_string();
        if key.is_empty() || key.contains(['\n', '\r', '=']) {
            continue;
        }
        if let Some(existing) = cleaned.iter_mut().find(|(k, _)| k == &key) {
            existing.1 = e.value;
        } else {
            cleaned.push((key, e.value));
        }
    }
    write_property_pairs(&path, &cleaned)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_and_serializes_properties() {
        let pairs = parse_properties(
            "# comment\nserver-port=25565\nmotd=Hello World\nempty=\nweird:value\n",
        );
        assert_eq!(pairs.len(), 4);
        assert_eq!(pairs[0], ("server-port".into(), "25565".into()));
        assert_eq!(pairs[1], ("motd".into(), "Hello World".into()));
        assert_eq!(pairs[2], ("empty".into(), "".into()));
        assert_eq!(pairs[3], ("weird".into(), "value".into()));
        let text = serialize_properties(&pairs);
        let reparsed = parse_properties(&text);
        assert_eq!(pairs, reparsed);
    }

    #[test]
    fn defaults_include_required_keys_without_duplicates() {
        let pairs = default_property_pairs("Test", 25570);
        let keys: Vec<&str> = pairs.iter().map(|(k, _)| k.as_str()).collect();
        assert!(keys.contains(&"server-port"));
        assert!(keys.contains(&"enable-rcon"));
        assert!(keys.contains(&"pause-when-empty-seconds"));
        assert!(keys.contains(&"motd"));
        let mut unique = keys.clone();
        unique.sort();
        unique.dedup();
        assert_eq!(unique.len(), keys.len());
        assert_eq!(
            pairs.iter().find(|(k, _)| k == "server-port").unwrap().1,
            "25570"
        );
    }

    #[test]
    fn later_duplicate_keys_win() {
        let pairs = parse_properties("difficulty=easy\ndifficulty=hard\n");
        assert_eq!(pairs, vec![("difficulty".to_string(), "hard".to_string())]);
    }
}
