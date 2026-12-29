//! Tout Sam Mix en un seul fichier : réglages, sauvegardes et sons. C'est un .zip ordinaire.
use crate::config::Config;
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;
use std::fs::File;
use std::io::{BufReader, BufWriter, Read};
use std::path::{Path, PathBuf};
use zip::{write::SimpleFileOptions, CompressionMethod, ZipArchive, ZipWriter};

pub const EXT: &str = "sampack";
const HEAD: &str = "sam-mix.json";
#[derive(Serialize, Deserialize)]
struct Save { name: String, config: Config }
#[derive(Serialize, Deserialize)]
struct Head { format: String, config: Config, saves: Vec<Save> }

/// Renvoie (sons ajoutés, sons introuvables).
pub fn export(to: &Path, cfg: &Config, saves: Vec<(String, Config)>) -> Result<(usize, usize), String> {
    let err = |e: String| format!("Export impossible : {e}");
    let tmp = to.with_extension("tmp");
    let mut z = ZipWriter::new(BufWriter::new(File::create(&tmp).map_err(|e| err(e.to_string()))?));
    let mut head = Head { format: "sam-mix-complet".into(), config: cfg.clone(), saves: saves.into_iter().map(|(name, config)| Save { name, config }).collect() };
    let mut names: BTreeMap<String, Option<String>> = BTreeMap::new();
    let mut go = || -> Result<(), String> {
        for c in std::iter::once(&mut head.config).chain(head.saves.iter_mut().map(|s| &mut s.config)) {
            for s in &mut c.sounds {
                if !names.contains_key(&s.path) {
                    let p = Path::new(&s.path);
                    let inside = if p.is_file() {
                        let n = format!("sons/{:03} {}", names.len() + 1, p.file_name().map(|f| f.to_string_lossy().into_owned()).unwrap_or_default());
                        z.start_file(&n, SimpleFileOptions::default().compression_method(CompressionMethod::Stored).large_file(true)).map_err(|e| e.to_string())?;
                        std::io::copy(&mut File::open(p).map_err(|e| e.to_string())?, &mut z).map_err(|e| e.to_string())?;
                        Some(n)
                    } else { None };
                    names.insert(s.path.clone(), inside);
                }
                if let Some(Some(n)) = names.get(&s.path) { s.path = n.clone(); }
            }
        }
        z.start_file(HEAD, SimpleFileOptions::default().compression_method(CompressionMethod::Stored)).map_err(|e| e.to_string())?;
        serde_json::to_writer(&mut z, &head).map_err(|e| e.to_string())?;
        Ok(())
    };
    let r = go().and_then(|_| z.finish().map_err(|e| e.to_string())?.into_inner().map_err(|e| e.to_string())?.sync_all().map_err(|e| e.to_string())).and_then(|_| std::fs::rename(&tmp, to).map_err(|e| e.to_string()));
    if let Err(e) = r { let _ = std::fs::remove_file(&tmp); return Err(err(e)); }
    let ok = names.values().filter(|v| v.is_some()).count();
    Ok((ok, names.len() - ok))
}

/// Lit le fichier et range ses sons dans `bank`.
pub fn import(from: &Path, bank: &Path) -> Result<(Config, Vec<(String, Config)>), String> {
    let bad = "Ce fichier n'est pas un export complet de Sam Mix";
    let mut z = ZipArchive::new(BufReader::new(File::open(from).map_err(|_| "Fichier illisible")?)).map_err(|_| bad)?;
    let mut text = String::new();
    z.by_name(HEAD).map_err(|_| bad)?.read_to_string(&mut text).map_err(|_| bad)?;
    let mut head: Head = serde_json::from_str(&text).map_err(|_| bad)?;
    if head.format != "sam-mix-complet" { return Err(bad.into()); }
    std::fs::create_dir_all(bank).map_err(|e| format!("Dossier des sons inaccessible : {e}"))?;
    let mut names: BTreeMap<String, String> = BTreeMap::new();
    for i in 0..z.len() {
        let mut f = z.by_index(i).map_err(|_| bad)?;
        let n = f.name().to_string();
        // Seul le nom du fichier compte : une archive piégée ne peut pas écrire ailleurs que dans la banque.
        let Some(base) = n.strip_prefix("sons/").filter(|b| !b.is_empty() && !b.contains(['/', '\\', ':'])) else { continue };
        let to = free(bank, base.split_once(' ').map_or(base, |x| x.1));
        std::io::copy(&mut f, &mut File::create(&to).map_err(|e| format!("Son impossible à écrire : {e}"))?).map_err(|e| format!("Son impossible à écrire : {e}"))?;
        names.insert(n, to.to_string_lossy().into_owned());
    }
    for c in std::iter::once(&mut head.config).chain(head.saves.iter_mut().map(|s| &mut s.config)) {
        for s in &mut c.sounds { if let Some(p) = names.get(&s.path) { s.path = p.clone(); } }
        c.clean();
    }
    Ok((head.config, head.saves.into_iter().map(|s| (s.name, s.config)).collect()))
}

/// Premier nom libre dans le dossier : « ding.wav », puis « ding (2).wav »…
pub fn free(dir: &Path, name: &str) -> PathBuf {
    let p = Path::new(name);
    let stem = crate::store::safe_name(&p.file_stem().map(|s| s.to_string_lossy().into_owned()).unwrap_or_default());
    let ext = p.extension().map(|e| crate::store::safe_name(&e.to_string_lossy())).unwrap_or_else(|| "wav".into());
    (1..).map(|i| dir.join(if i == 1 { format!("{stem}.{ext}") } else { format!("{stem} ({i}).{ext}") })).find(|p| !p.exists()).unwrap()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::config::{new_id, Sound};
    #[test]
    fn everything_travels_to_another_pc() {
        let d = std::env::temp_dir().join(format!("pk-{}", new_id())); std::fs::create_dir_all(&d).unwrap();
        std::fs::write(d.join("ding.wav"), b"AAAA").unwrap(); std::fs::write(d.join("été.wav"), b"BB").unwrap();
        let snd = |n: &str| Sound { id: new_id(), name: n.into(), path: d.join(n).to_string_lossy().into_owned(), ..Default::default() };
        let mut c = Config { sounds: vec![snd("ding.wav"), snd("perdu.wav")], ..Default::default() }; c.clean();
        let mut old = Config { sounds: vec![snd("ding.wav"), snd("été.wav")], ..Default::default() }; old.clean();
        let f = d.join("tout.sampack");
        assert_eq!(export(&f, &c, vec![("Stream".into(), old)]).unwrap(), (2, 1));
        let bank = d.join("autre pc");
        let (a, s) = import(&f, &bank).unwrap();
        assert_eq!(std::fs::read(&a.sounds[0].path).unwrap(), b"AAAA");
        assert_eq!(s[0].0, "Stream"); assert_eq!(s[0].1.sounds[0].path, a.sounds[0].path); assert_eq!(std::fs::read(&s[0].1.sounds[1].path).unwrap(), b"BB");
        assert!(Path::new(&a.sounds[0].path).starts_with(&bank));
        import(&f, &bank).unwrap(); assert!(bank.join("ding (2).wav").exists(), "un deuxième import n'écrase rien");
        assert!(import(&d.join("ding.wav"), &bank).is_err());
        let _ = std::fs::remove_dir_all(d);
    }
}
