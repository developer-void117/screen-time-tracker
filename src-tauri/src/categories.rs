//! Default category for an app, from its exe path and name. Users can override it.

/// This app's own exe. Looking at your screen time is not screen time.
pub const OWN_EXE: &str = "screen-time-tracker.exe";

/// Every category, in the fixed order the dashboard colours them.
pub const IDLE_CATEGORY: &str = "Idle";
pub const CATEGORIES: [&str; 6] = ["Games", "Work", "Browsing", "Social", "Entertainment", "Other"];

/// Folders that game launchers install games into (lower-case, backslash separated).
const GAME_FOLDERS: [&str; 11] = [
    "\\steamapps\\common\\",
    "\\epic games\\",
    "\\riot games\\",
    "\\xboxgames\\",
    "\\gog galaxy\\games\\",
    "\\ubisoft game launcher\\games\\",
    "\\ea games\\",
    "\\battle.net\\",
    "\\hoyoplay\\games\\",
    "\\rockstar games\\",
    "\\kurogames launcher\\",
];

/// Known game and launcher executables that may live anywhere.
const GAME_EXES: [&str; 14] = [
    "steam.exe",
    "epicgameslauncher.exe",
    "riotclientservices.exe",
    "riotclientux.exe",
    "valorant-win64-shipping.exe",
    "league of legends.exe",
    "robloxplayerbeta.exe",
    "minecraft.exe",
    "minecraftlauncher.exe",
    "forzahorizon5.exe",
    "client-win64-shipping.exe",
    "genshinimpact.exe",
    "cs2.exe",
    "fortniteclient-win64-shipping.exe",
];

const WORK: [&str; 22] = [
    "code.exe",
    "cursor.exe",
    "devenv.exe",
    "idea64.exe",
    "pycharm64.exe",
    "webstorm64.exe",
    "rider64.exe",
    "clion64.exe",
    "android studio.exe",
    "studio64.exe",
    "windowsterminal.exe",
    "powershell.exe",
    "pwsh.exe",
    "cmd.exe",
    "winword.exe",
    "excel.exe",
    "powerpnt.exe",
    "onenote.exe",
    "notion.exe",
    "obsidian.exe",
    "acrobat.exe",
    "sumatrapdf.exe",
];

const BROWSING: [&str; 8] = [
    "chrome.exe",
    "msedge.exe",
    "firefox.exe",
    "brave.exe",
    "opera.exe",
    "opera_gx.exe",
    "vivaldi.exe",
    "arc.exe",
];

const SOCIAL: [&str; 8] = [
    "discord.exe",
    "whatsapp.exe",
    "telegram.exe",
    "slack.exe",
    "ms-teams.exe",
    "teams.exe",
    "zoom.exe",
    "signal.exe",
];

const ENTERTAINMENT: [&str; 6] = [
    "spotify.exe",
    "vlc.exe",
    "mpc-hc64.exe",
    "potplayermini64.exe",
    "netflix.exe",
    "music.ui.exe",
];

/// The default category for an app.
pub fn default_category(path: &str, exe: &str) -> &'static str {
    let path = path.to_lowercase().replace('/', "\\");
    let exe = exe.to_lowercase();
    if GAME_FOLDERS.iter().any(|f| path.contains(f)) || GAME_EXES.contains(&exe.as_str()) {
        return "Games";
    }
    for (list, category) in [
        (&WORK[..], "Work"),
        (&BROWSING[..], "Browsing"),
        (&SOCIAL[..], "Social"),
        (&ENTERTAINMENT[..], "Entertainment"),
    ] {
        if list.contains(&exe.as_str()) {
            return category;
        }
    }
    "Other"
}

/// Whether `name` is one of the known categories.
pub fn is_category(name: &str) -> bool {
    CATEGORIES.contains(&name)
}

/// Stable identity of an app: its lower-case path without version numbers in folder names,
/// so an update that installs into a new folder is still the same app.
pub fn app_key(path: &str) -> String {
    let path = path.to_lowercase().replace('/', "\\");
    let parts: Vec<&str> = path.split('\\').collect();
    let last = parts.len() - 1;
    let mut key = Vec::with_capacity(parts.len());
    for (i, part) in parts.iter().enumerate() {
        let versioned_app = part.strip_prefix("app-").unwrap_or(part);
        let store_package = i > 0 && parts[i - 1] == "windowsapps";
        key.push(if i == last {
            part.to_string()
        } else if store_package {
            // name_version_arch__publisher
            let name = part.split('_').next().unwrap_or(part);
            let publisher = part.rsplit('_').next().unwrap_or(part);
            format!("{name}_{publisher}")
        } else if is_version(versioned_app) {
            "*".to_string()
        } else {
            part.to_string()
        });
    }
    key.join("\\")
}

/// "1.0.9001" is a version; "2048" (could be a game) and "v2" are not.
fn is_version(text: &str) -> bool {
    text.contains('.')
        && text.split('.').all(|n| !n.is_empty() && n.bytes().all(|b| b.is_ascii_digit()))
}

/// A readable fallback name from an exe file name: "forzahorizon5.exe" -> "Forzahorizon5".
pub fn name_from_exe(exe: &str) -> String {
    let stem = exe.strip_suffix(".exe").or_else(|| exe.strip_suffix(".EXE")).unwrap_or(exe);
    let mut chars = stem.chars();
    match chars.next() {
        Some(first) => first.to_uppercase().chain(chars).collect(),
        None => exe.to_string(),
    }
}

/// What to call an app: its own description, unless it is missing or just a file name.
pub fn display_name(description: Option<String>, exe: &str) -> String {
    match description {
        Some(d) if !d.to_lowercase().ends_with(".exe") => d,
        _ => name_from_exe(exe),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn games_by_install_folder_or_exe() {
        assert_eq!(
            default_category("D:\\SteamLibrary\\steamapps\\common\\Hades\\Hades.exe", "Hades.exe"),
            "Games"
        );
        assert_eq!(default_category("C:\\Riot Games\\VALORANT\\live\\x.exe", "x.exe"), "Games");
        assert_eq!(
            default_category("E:\\anywhere\\ForzaHorizon5.exe", "ForzaHorizon5.exe"),
            "Games"
        );
    }

    #[test]
    fn common_apps_get_their_category() {
        assert_eq!(default_category("C:\\x\\chrome.exe", "chrome.exe"), "Browsing");
        assert_eq!(default_category("C:\\x\\Code.exe", "Code.exe"), "Work");
        assert_eq!(default_category("C:\\x\\Discord.exe", "Discord.exe"), "Social");
        assert_eq!(default_category("C:\\x\\Spotify.exe", "Spotify.exe"), "Entertainment");
        assert_eq!(default_category("C:\\x\\mystery.exe", "mystery.exe"), "Other");
    }

    #[test]
    fn app_key_ignores_versions_but_not_different_apps() {
        let key = |v: &str| app_key(&format!("C:\\Users\\me\\Discord\\{v}\\Discord.exe"));
        assert_eq!(key("app-1.0.9001"), key("app-1.0.9002"));
        let store = |v: &str| {
            app_key(&format!(
                "C:\\Program Files\\WindowsApps\\Spotify.Music_{v}_x64__zpdn\\Spotify.exe"
            ))
        };
        assert_eq!(store("1.2.3"), store("1.3.0"));
        assert_eq!(
            store("1.2.3"),
            "c:\\program files\\windowsapps\\spotify.music_zpdn\\spotify.exe"
        );
        assert_ne!(app_key("C:\\games\\2048\\g.exe"), app_key("C:\\games\\2049\\g.exe"));
        assert_eq!(app_key("Game.exe"), "game.exe");
    }

    #[test]
    fn readable_names_and_valid_categories() {
        assert_eq!(name_from_exe("forzahorizon5.exe"), "Forzahorizon5");
        assert_eq!(name_from_exe("APP.EXE"), "APP");
        assert_eq!(display_name(Some("Google Chrome".into()), "chrome.exe"), "Google Chrome");
        assert_eq!(
            display_name(Some("SnippingTool.exe".into()), "SnippingTool.exe"),
            "SnippingTool"
        );
        assert_eq!(display_name(None, "a.exe"), "A");
        assert!(is_category("Games") && !is_category("Gaming"));
    }
}
