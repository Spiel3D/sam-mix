//! Classement des applis par type, pour les entrées « Jeux », « Communication », etc.
use std::collections::{HashMap, HashSet};

pub const TYPES: [(&str, &str); 6] = [("games", "Jeux"), ("chat", "Communication"), ("music", "Musique"), ("web", "Navigateur"), ("video", "Vidéo et création"), ("other", "Autres applis")];

/// « Autres applis » : tout le son du PC qui n'a pas déjà son entrée, quel que soit le type de l'appli.
pub const PC: &str = "other";

#[derive(Default, Clone, Debug, PartialEq)]
pub struct Rules {
    /// Choix de l'utilisateur : exe en minuscules -> type.
    pub chosen: HashMap<String, String>,
    /// Applis qui ont déjà leur propre entrée : on ne les prend pas une deuxième fois.
    pub alone: HashSet<String>,
    /// Types d'applis qui ont leur entrée.
    pub groups: HashSet<String>,
    /// Appareils qui ont déjà leur propre sortie : la sortie générale ne les joue pas une deuxième fois.
    pub outs: HashSet<String>,
}

const CHAT: &[&str] = &["discord", "discordptb", "discordcanary", "teams", "ms-teams", "slack", "zoom", "skype", "telegram", "whatsapp", "whatsapp.root", "signal", "ts3client_win64", "teamspeak", "mumble", "element", "guilded", "webex", "viber", "messenger", "vesktop"];
const MUSIC: &[&str] = &["spotify", "deezer", "applemusic", "itunes", "tidal", "amazon music", "qobuz", "foobar2000", "winamp", "musicbee", "aimp", "rekordbox", "serato dj pro", "traktor", "virtualdj", "youtube music", "soundcloud", "fl64", "ableton live 12 suite", "ableton live 11 suite", "mixxx", "microsoft.media.player", "wmplayer"];
const WEB: &[&str] = &["chrome", "msedge", "firefox", "opera", "opera_gx", "brave", "vivaldi", "arc", "zen", "librewolf", "thorium", "chromium", "waterfox", "msedgewebview2"];
const VIDEO: &[&str] = &["vlc", "mpv", "mpc-hc64", "mpc-be64", "potplayermini64", "obs64", "streamlabs obs", "capcut", "resolve", "adobe premiere pro", "afterfx", "vegas200", "jellyfinmediaplayer", "jellyfin media player", "plex", "stremio", "netflix", "disneyplus", "primevideo", "audacity", "video.ui"];
const GAMES: &[&str] = &["cod", "valorant-win64-shipping", "leagueclient", "league of legends", "csgo", "cs2", "fortniteclient-win64-shipping", "robloxplayerbeta", "gta5", "gta5_enhanced", "fivem", "rdr2", "minecraft.windows", "minecraft", "javaw", "rocketleague", "overwatch", "r5apex", "r5apex_dx12", "eurotrucks2", "forzahorizon5", "genshinimpact", "among us", "eldenring", "rainbowsix", "fc26", "fc25", "wow", "dota2", "osu!", "geometrydash"];
const GAME_DIRS: &[&str] = &["\\steamapps\\common\\", "\\epic games\\", "\\riot games\\", "\\xboxgames\\", "\\gog galaxy\\games\\", "\\gog games\\", "\\ubisoft game launcher\\games\\", "\\ea games\\", "\\origin games\\", "\\rockstar games\\", "\\call of duty\\", "\\battle.net\\games\\", "\\fivem", "\\.minecraft\\", "\\curseforge\\minecraft\\", "\\games\\", "\\jeux\\"];
/// Lanceurs rangés dans un dossier de jeux, mais qui ne sont pas des jeux.
const LAUNCHERS: &[&str] = &["steam", "steamwebhelper", "epicgameslauncher", "epicwebhelper", "riotclientservices", "riotclientux", "riotclientuxrender", "battle.net", "wallpaper32", "wallpaper64", "launcher"];

pub fn guess(exe: &str, path: &str) -> &'static str {
    let e = exe.to_lowercase();
    let n = e.strip_suffix(".exe").unwrap_or(&e);
    let has = |l: &[&str]| l.contains(&n);
    if has(CHAT) { return "chat"; }
    if has(MUSIC) { return "music"; }
    if has(WEB) { return "web"; }
    if has(VIDEO) { return "video"; }
    if has(LAUNCHERS) { return "other"; }
    let p = path.to_lowercase();
    if has(GAMES) || n.ends_with("-shipping") || GAME_DIRS.iter().any(|d| p.contains(d)) { return "games"; }
    "other"
}
/// Type retenu : le choix de l'utilisateur passe avant la supposition.
pub fn kind(rules: &Rules, exe: &str, path: &str) -> String { rules.chosen.get(&exe.to_lowercase()).cloned().unwrap_or_else(|| guess(exe, path).into()) }
pub fn belongs(rules: &Rules, group: &str, exe: &str, path: &str) -> bool { !rules.alone.contains(&exe.to_lowercase()) && !exe.eq_ignore_ascii_case("explorer.exe") && if group == PC { !taken(rules, exe, path) } else { kind(rules, exe, path) == group } }
/// Cette appli arrive-t-elle déjà par une autre entrée que « Autres applis » ?
pub fn taken(rules: &Rules, exe: &str, path: &str) -> bool { rules.alone.contains(&exe.to_lowercase()) || rules.groups.contains(&kind(rules, exe, path)) }

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn pc_takes_only_what_is_left() {
        let mut r = Rules::default();
        assert!(belongs(&r, PC, "Claude.exe", "") && belongs(&r, PC, "Discord.exe", ""));
        r.groups.insert("music".into()); r.alone.insert("discord.exe".into());
        assert!(!belongs(&r, PC, "Spotify.exe", ""), "déjà dans Musique"); assert!(!belongs(&r, PC, "Discord.exe", "")); assert!(belongs(&r, PC, "Claude.exe", "") && belongs(&r, PC, "chrome.exe", ""), "sans entrée à eux");
    }
    #[test]
    fn sorts_common_apps() {
        for (e, p, t) in [
            ("Discord.exe", r"C:\Users\a\AppData\Local\Discord\app-1\Discord.exe", "chat"), ("Spotify.exe", "", "music"), ("chrome.exe", r"C:\Program Files\Google\Chrome\Application\chrome.exe", "web"),
            ("cod.exe", r"D:\Call of Duty\cod.exe", "games"), ("Truc.exe", r"D:\SteamLibrary\steamapps\common\Truc\Truc.exe", "games"), ("Jeu-Win64-Shipping.exe", r"E:\x\y.exe", "games"), ("javaw.exe", "", "games"),
            ("steamwebhelper.exe", r"C:\Program Files (x86)\Steam\bin\steamwebhelper.exe", "other"), ("wallpaper64.exe", r"C:\Steam\steamapps\common\wallpaper_engine\wallpaper64.exe", "other"), ("notepad.exe", r"C:\Windows\notepad.exe", "other"),
        ] { assert_eq!(guess(e, p), t, "{e}"); }
        let mut r = Rules::default();
        r.chosen.insert("notepad.exe".into(), "games".into()); r.alone.insert("discord.exe".into());
        assert!(belongs(&r, "games", "Notepad.exe", "") && !belongs(&r, "chat", "Discord.exe", ""));
    }
}
