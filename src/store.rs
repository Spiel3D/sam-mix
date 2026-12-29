//! Fichiers : réglages courants, sauvegardes manuelles, sauvegardes automatiques.
use crate::config::Config;
use serde::{Deserialize, Serialize};
use std::fs;
use std::collections::HashMap;
use std::io::Write;
use std::path::{Path, PathBuf};
use std::sync::Mutex;
use std::time::SystemTime;
use time::macros::format_description as fd;

pub const EXT: &str = "sammix";
/// Copies automatiques gardées : les plus récentes écrasent les plus anciennes. Les sauvegardes manuelles ne sont jamais effacées.
pub const AUTO_KEPT: usize = 3;
/// Ancien nom de l'appli : ses sauvegardes restent lisibles.
const OLD: (&str, &str) = ("nova-mix", "novamix");

pub struct Store { pub dir: PathBuf, cache: Mutex<HashMap<PathBuf, (SystemTime, u64, SaveInfo)>> }
#[derive(Serialize, Deserialize, Clone)]
struct SaveFile { format: String, name: String, created: String, reason: String, config: Config }
#[derive(Serialize, Clone, PartialEq, Debug)]
pub struct SaveInfo { pub file: String, pub name: String, pub created: String, pub reason: String, pub auto: bool, pub strips: usize, pub buses: usize }

pub fn now() -> time::OffsetDateTime { time::OffsetDateTime::now_local().unwrap_or_else(|_| time::OffsetDateTime::now_utc()) }
pub fn stamp() -> String { now().format(fd!("[year]-[month]-[day] [hour]h[minute]m[second]")).unwrap_or_default() }

/// Écrit à côté puis renomme : une coupure ne laisse jamais un fichier à moitié écrit.
fn write(p: &Path, s: &str) -> std::io::Result<()> {
    if let Some(d) = p.parent() { fs::create_dir_all(d)?; }
    let tmp = p.with_extension("tmp");
    let mut f = fs::File::create(&tmp)?;
    f.write_all(s.as_bytes())?;
    f.sync_all()?;
    drop(f);
    fs::rename(&tmp, p)
}
pub fn safe_name(s: &str) -> String {
    let t: String = s.chars().map(|c| if c.is_alphanumeric() || " -_().,'".contains(c) { c } else { ' ' }).take(60).collect();
    let t = t.split_whitespace().collect::<Vec<_>>().join(" ");
    let t = t.trim_matches('.').trim().to_string();
    let up = t.to_uppercase();
    if t.is_empty() || ["CON", "PRN", "AUX", "NUL"].contains(&up.as_str()) || ((up.starts_with("COM") || up.starts_with("LPT")) && up.len() == 4) { format!("Sauvegarde {t}").trim().into() } else { t }
}

impl Store {
    /// Reprend réglages et sauvegardes de « Nova Mix ». L'ancien dossier n'est pas modifié.
    pub fn adopt(&self, from: &Path) -> bool {
        if self.cfg_path().exists() || !from.join("reglages.json").is_file() { return false; }
        for sub in ["manuel", "auto"] {
            let to = self.saves_dir().join(sub);
            let _ = fs::create_dir_all(&to);
            for e in fs::read_dir(from.join("sauvegardes").join(sub)).into_iter().flatten().flatten() {
                if e.path().extension().is_some_and(|x| x == OLD.1) { let _ = fs::copy(e.path(), to.join(e.path().with_extension(EXT).file_name().unwrap_or_default())); }
            }
        }
        let Ok(s) = fs::read_to_string(from.join("reglages.json")) else { return false };
        // Les raccourcis « charger une sauvegarde » pointent vers le nom du fichier.
        let _ = write(&self.cfg_path(), &s.replace(".novamix\"", ".sammix\"").replace("\"NovaMix\"", "\"SamMix\""));
        let _ = fs::copy(from.join("fenetre.json"), self.dir.join("fenetre.json"));
        true
    }
    pub fn new(dir: PathBuf) -> Self { Store { dir, cache: Mutex::default() } }
    pub fn saves_dir(&self) -> PathBuf { self.dir.join("sauvegardes") }
    fn cfg_path(&self) -> PathBuf { self.dir.join("reglages.json") }

    /// Réglages courants. Si le fichier est abîmé, on le met de côté et on repart de la dernière sauvegarde.
    pub fn load(&self) -> (Option<Config>, Option<String>) {
        let p = self.cfg_path();
        let Ok(s) = fs::read_to_string(&p) else { return (None, None) };
        if let Ok(mut c) = serde_json::from_str::<Config>(&s) { c.clean(); return (Some(c), None); }
        let _ = fs::rename(&p, self.dir.join(format!("reglages abimes {}.json", stamp())));
        for i in self.list() { if let Ok(c) = self.read(&i.file) { return (Some(c), Some(format!("Le fichier de réglages était abîmé. J'ai repris la sauvegarde « {} ».", i.name))); } }
        (None, Some("Le fichier de réglages était abîmé et aucune sauvegarde n'existe. Réglages de départ chargés.".into()))
    }
    pub fn save_current(&self, c: &Config) -> std::io::Result<()> { write(&self.cfg_path(), &serde_json::to_string_pretty(c)?) }

    fn resolve(&self, file: &str) -> Result<PathBuf, String> {
        let ok = matches!(file.split('/').collect::<Vec<_>>().as_slice(), ["manuel" | "auto", f] if !f.contains(['\\', ':']) && !f.starts_with('.') && f.ends_with(&format!(".{EXT}")));
        if ok { Ok(self.saves_dir().join(file)) } else { Err("Sauvegarde inconnue".into()) }
    }
    fn build(name: &str, reason: &str, c: &Config) -> String {
        let f = SaveFile { format: "sam-mix".into(), name: name.into(), created: now().format(fd!("[year]-[month]-[day]T[hour]:[minute]:[second].[subsecond digits:6]")).unwrap_or_default(), reason: reason.into(), config: c.clone() };
        serde_json::to_string_pretty(&f).unwrap_or_default()
    }
    pub fn save(&self, name: &str, c: &Config) -> Result<String, String> {
        let n = safe_name(name);
        let file = format!("manuel/{n}.{EXT}");
        write(&self.saves_dir().join(&file), &Self::build(&n, "", c)).map_err(|e| format!("Sauvegarde impossible : {e}"))?;
        Ok(file)
    }
    pub fn backup(&self, reason: &str, c: &Config) {
        // Inutile d'empiler des copies identiques.
        self.prune(AUTO_KEPT);
        if let Some(last) = self.list().into_iter().find(|i| i.auto) { if self.read(&last.file).is_ok_and(|l| l == *c) { return; } }
        let base = stamp();
        let mut file = self.saves_dir().join(format!("auto/{base}.{EXT}"));
        let mut i = 2;
        while file.exists() { file = self.saves_dir().join(format!("auto/{base}-{i}.{EXT}")); i += 1; }
        let _ = write(&file, &Self::build(&base, reason, c));
        self.prune(AUTO_KEPT);
    }
    fn prune(&self, keep: usize) { for old in self.list().into_iter().filter(|i| i.auto).skip(keep) { if let Ok(p) = self.resolve(&old.file) { let _ = fs::remove_file(p); } } }
    pub fn bank(&self) -> PathBuf { self.dir.join("sons") }
    pub fn read(&self, file: &str) -> Result<Config, String> { Self::parse(&fs::read_to_string(self.resolve(file)?).map_err(|_| "Sauvegarde introuvable")?).map(|f| f.config) }
    fn parse(s: &str) -> Result<SaveFile, String> {
        let mut f: SaveFile = serde_json::from_str(s).map_err(|_| "Ce fichier n'est pas une sauvegarde Sam Mix lisible")?;
        if f.format != "sam-mix" && f.format != OLD.0 { return Err("Ce fichier n'est pas une sauvegarde Sam Mix".into()); }
        f.config.clean();
        Ok(f)
    }
    pub fn delete(&self, file: &str) -> Result<(), String> { fs::remove_file(self.resolve(file)?).map_err(|e| format!("Suppression impossible : {e}")) }
    pub fn rename(&self, file: &str, name: &str) -> Result<String, String> {
        let c = self.read(file)?;
        let new = format!("manuel/{}.{EXT}", safe_name(name));
        if new == file { return Ok(new); }
        if self.saves_dir().join(&new).exists() { return Err("Une sauvegarde porte déjà ce nom".into()); }
        self.save(name, &c)?;
        self.delete(file)?;
        Ok(new)
    }
    pub fn export(&self, file: &str, to: &Path) -> Result<(), String> { fs::copy(self.resolve(file)?, to).map(|_| ()).map_err(|e| format!("Export impossible : {e}")) }
    pub fn import(&self, from: &Path) -> Result<String, String> {
        let f = Self::parse(&fs::read_to_string(from).map_err(|_| "Fichier illisible")?)?;
        let base = safe_name(&f.name);
        let name = (1..).map(|i| if i == 1 { base.clone() } else { format!("{base} ({i})") }).find(|n| !self.saves_dir().join(format!("manuel/{n}.{EXT}")).exists()).unwrap();
        self.save(&name, &f.config)
    }
    /// Les plus récentes d'abord.
    pub fn list(&self) -> Vec<SaveInfo> {
        let mut v = vec![];
        let mut old = self.cache.lock().unwrap_or_else(|e| e.into_inner());
        let mut new = HashMap::new();
        for (sub, auto) in [("manuel", false), ("auto", true)] {
            for e in fs::read_dir(self.saves_dir().join(sub)).into_iter().flatten().flatten() {
                let n = e.file_name().to_string_lossy().into_owned();
                if !n.ends_with(&format!(".{EXT}")) { continue; }
                // Un fichier déjà lu et inchangé n'est pas relu.
                let key = e.metadata().ok().and_then(|m| Some((m.modified().ok()?, m.len())));
                if let (Some((t, l)), Some(c)) = (key, old.get(&e.path())) { if c.0 == t && c.1 == l { v.push(c.2.clone()); new.insert(e.path(), c.clone()); continue; } }
                if let Some(f) = fs::read_to_string(e.path()).ok().and_then(|s| Self::parse(&s).ok()) {
                    let info = SaveInfo { file: format!("{sub}/{n}"), name: n.trim_end_matches(&format!(".{EXT}")).into(), created: f.created, reason: f.reason, auto, strips: f.config.mix.strips.len(), buses: f.config.mix.buses.len() };
                    if let Some((t, l)) = key { new.insert(e.path(), (t, l, info.clone())); }
                    v.push(info);
                }
            }
        }
        *old = new;
        v.sort_by(|a, b| b.created.cmp(&a.created).then(b.file.cmp(&a.file)));
        v
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::config::Strip;
    fn tmp() -> Store { let d = std::env::temp_dir().join(format!("nm-{}", crate::config::new_id())); Store::new(d) }
    fn cfg(n: &str) -> Config { let mut c = Config::default(); c.mix.strips.push(Strip { id: "s".into(), name: n.into(), ..Default::default() }); c.clean(); c }
    #[test]
    fn save_restore_rename_export_import() {
        let s = tmp(); let c = cfg("Micro");
        let f = s.save("Stream / soirée:*?", &c).unwrap();
        assert_eq!(f, "manuel/Stream soirée.sammix");
        assert_eq!(s.read(&f).unwrap(), c);
        let g = s.rename(&f, "Jeu").unwrap();
        assert!(s.read(&f).is_err());
        let out = s.dir.join("x.sammix");
        s.export(&g, &out).unwrap();
        assert_eq!(s.import(&out).unwrap(), "manuel/Jeu (2).sammix");
        assert!(s.import(&s.dir.join("reglages.json")).is_err());
        assert_eq!(s.list().len(), 2);
        for bad in ["../reglages.json", "manuel/../x.sammix", "manuel/..\\x.sammix", "auto/C:x.sammix", ""] { assert!(s.delete(bad).is_err(), "{bad}"); }
    }
    #[test]
    fn takes_over_from_nova_mix() {
        let old = tmp(); let c = cfg("Ancien");
        fs::create_dir_all(old.dir.join("sauvegardes/manuel")).unwrap();
        fs::write(old.dir.join("reglages.json"), serde_json::to_string(&c).unwrap()).unwrap();
        fs::write(old.dir.join("sauvegardes/manuel/Stream.novamix"), Store::build("Stream", "", &c).replace("sam-mix", "nova-mix")).unwrap();
        let s = tmp();
        assert!(s.adopt(&old.dir) && !s.adopt(&old.dir));
        assert_eq!(s.load().0.unwrap(), c);
        assert_eq!(s.read("manuel/Stream.sammix").unwrap(), c);
        assert!(old.dir.join("sauvegardes/manuel/Stream.novamix").exists());
    }
    #[test]
    fn automatic_backups_rotate_and_skip_duplicates() {
        let s = tmp();
        for i in 0..12 { let c = cfg(&format!("v{i}")); s.save(&format!("à moi {i}"), &c).unwrap(); s.backup("test", &c); s.backup("test", &c); }
        assert_eq!(s.list().iter().filter(|i| !i.auto).count(), 12, "les sauvegardes manuelles restent toutes");
        let l: Vec<_> = s.list().into_iter().filter(|i| i.auto).collect();
        assert_eq!(l.len(), 3);
        assert_eq!(s.read(&l[0].file).unwrap().mix.strips[0].name, "v11");
    }
    #[test]
    fn corrupted_settings_fall_back_to_last_backup() {
        let s = tmp(); let c = cfg("Bon");
        s.save_current(&c).unwrap(); s.backup("test", &c);
        fs::write(s.dir.join("reglages.json"), "{\"strips\":[{\"na").unwrap();
        let (got, msg) = s.load();
        assert_eq!(got.unwrap(), c); assert!(msg.is_some());
    }
}
