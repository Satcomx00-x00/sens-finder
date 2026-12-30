//! Mises à jour depuis les publications GitHub : recherche, téléchargement vérifié par
//! SHA-256, puis installation au redémarrage ou à la fermeture.
//!
//! Version installée : l'installateur de la publication est lancé sans assistant.
//! Version portable : l'exécutable est remplacé à côté de l'ancien, gardé jusqu'au lancement suivant.

use crate::i18n::{tr, trf};
use sha2::{Digest, Sha256};
use std::fs;
use std::io::Read;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::{channel, Receiver, Sender};
use std::sync::Mutex;
use std::time::Duration;
use ureq::tls::{RootCerts, TlsConfig, TlsProvider};

pub const AUTOMATIC: u8 = 0;
pub const NOTIFY: u8 = 1;
pub const OFF: u8 = 2;

/// Argument donné au programme relancé après une mise à jour : il attend que l'ancien se ferme.
pub const RELAUNCHED: &str = "--updated";

const CURRENT: &str = env!("CARGO_PKG_VERSION");
const REPOSITORY: &str = env!("CARGO_PKG_REPOSITORY");
const CHECKSUMS: &str = "SHA256SUMS.txt";
const MAX_FILE: u64 = 200 * 1024 * 1024;

/// Une publication plus récente que la version en cours.
#[derive(Clone, Debug, PartialEq)]
pub struct Release {
    pub version: String,
    file: String,
    url: String,
    sums_url: String,
    installer: bool,
}

/// Un fichier téléchargé et vérifié, prêt à être installé.
#[derive(Clone, Debug, PartialEq)]
pub struct Staged {
    pub version: String,
    path: PathBuf,
    sha256: String,
    installer: bool,
}

#[derive(Clone, Debug, PartialEq)]
pub enum Status {
    Idle,
    Checking,
    UpToDate,
    Available(Release),
    Downloading(String),
    Ready(Staged),
    Failed(String),
}

/// Ce qui sera installé à la fermeture, en mode automatique.
static PENDING: Mutex<Option<Staged>> = Mutex::new(None);
static INSTALL_ON_QUIT: AtomicBool = AtomicBool::new(true);

pub struct Updater {
    pub status: Status,
    /// Vrai si la recherche en cours a été demandée par l'utilisateur.
    pub asked: bool,
    folder: PathBuf,
    messages: Option<Receiver<Status>>,
}

impl Updater {
    pub fn new(data_file: &Path) -> Self {
        Updater { status: Status::Idle, asked: false, folder: data_file.with_file_name("updates"), messages: None }
    }

    fn busy(&self) -> bool {
        matches!(self.status, Status::Checking | Status::Downloading(_))
    }

    /// Cherche une publication ; en mode automatique, la télécharge dans la foulée.
    pub fn check(&mut self, mode: u8, asked: bool) {
        set_mode(mode);
        if self.busy() || matches!(self.status, Status::Ready(_)) {
            return;
        }
        self.asked = asked;
        let folder = self.folder.clone();
        self.run(Status::Checking, move |tx| {
            clean(&folder);
            match latest(CURRENT, installed()) {
                Ok(None) => {
                    let _ = tx.send(Status::UpToDate);
                }
                Ok(Some(release)) if mode == AUTOMATIC => fetch(&release, &folder, &tx),
                Ok(Some(release)) => {
                    let _ = tx.send(Status::Available(release));
                }
                Err(e) => {
                    let _ = tx.send(Status::Failed(e));
                }
            }
        });
    }

    pub fn download(&mut self) {
        let Status::Available(release) = self.status.clone() else { return };
        self.asked = true;
        let folder = self.folder.clone();
        self.run(Status::Downloading(release.version.clone()), move |tx| fetch(&release, &folder, &tx));
    }

    fn run(&mut self, status: Status, work: impl FnOnce(Sender<Status>) + Send + 'static) {
        let (tx, rx) = channel();
        self.status = status;
        self.messages = Some(rx);
        std::thread::spawn(move || work(tx));
    }

    /// Vrai quand l'état a changé.
    pub fn poll(&mut self) -> bool {
        let Some(rx) = &self.messages else { return false };
        let mut changed = false;
        while let Ok(status) = rx.try_recv() {
            self.status = status;
            changed = true;
        }
        changed
    }

    /// Installe maintenant puis relance ; l'appelant doit fermer l'application si tout va bien.
    pub fn restart(&mut self) -> bool {
        let Status::Ready(staged) = self.status.clone() else { return false };
        match install(&staged, true) {
            Ok(()) => {
                *lock() = None;
                true
            }
            Err(e) => {
                self.status = Status::Failed(e);
                self.asked = true;
                false
            }
        }
    }
}

fn lock() -> std::sync::MutexGuard<'static, Option<Staged>> {
    PENDING.lock().unwrap_or_else(|e| e.into_inner())
}

pub fn set_mode(mode: u8) {
    INSTALL_ON_QUIT.store(mode == AUTOMATIC, Ordering::Relaxed);
}

/// Appelé à la fermeture : installe sans relancer ce qui a été téléchargé.
pub fn install_on_quit() {
    if !INSTALL_ON_QUIT.load(Ordering::Relaxed) {
        return;
    }
    if let Some(staged) = lock().take() {
        // un échec n'a rien modifié : la version sera reproposée au prochain lancement
        let _ = install(&staged, false);
    }
}

/// L'installateur laisse son désinstallateur à côté du programme.
fn installed() -> bool {
    std::env::current_exe().is_ok_and(|exe| exe.with_file_name("unins000.exe").exists())
}

fn agent() -> ureq::Agent {
    ureq::Agent::config_builder()
        .tls_config(TlsConfig::builder().provider(TlsProvider::NativeTls).root_certs(RootCerts::PlatformVerifier).build())
        .https_only(true)
        .timeout_connect(Some(Duration::from_secs(10)))
        .timeout_global(Some(Duration::from_secs(600)))
        .user_agent("sens-finder")
        .build()
        .into()
}

fn get(url: &str, limit: u64) -> Result<Vec<u8>, String> {
    let unreachable = |e: &dyn std::fmt::Display| trf("GitHub injoignable : {0}", &[e.to_string()]);
    let mut response = agent().get(url).call().map_err(|e| unreachable(&e))?;
    let mut bytes = Vec::new();
    response.body_mut().with_config().limit(limit).reader().read_to_end(&mut bytes).map_err(|e| unreachable(&e))?;
    Ok(bytes)
}

fn latest(current: &str, installer: bool) -> Result<Option<Release>, String> {
    let api = format!("{}/releases/latest", REPOSITORY.replace("https://github.com/", "https://api.github.com/repos/"));
    let body = get(&api, 4 * 1024 * 1024)?;
    let json: serde_json::Value = serde_json::from_slice(&body).map_err(|_| tr("Réponse de GitHub illisible.").to_string())?;
    pick(&json, current, installer)
}

/// Lit la description d'une publication : `None` si elle n'est pas plus récente.
fn pick(json: &serde_json::Value, current: &str, installer: bool) -> Result<Option<Release>, String> {
    let unreadable = || tr("Réponse de GitHub illisible.").to_string();
    let tag = json["tag_name"].as_str().ok_or_else(unreadable)?;
    let version = tag.trim_start_matches('v');
    let (Some(new), Some(old)) = (parse(version), parse(current)) else { return Err(unreadable()) };
    if new <= old {
        return Ok(None);
    }
    let file = if installer { format!("sens-finder-{version}-setup.exe") } else { "sens-finder.exe".to_string() };
    // seuls les fichiers publiés par ce dépôt sont acceptés
    let prefix = format!("{REPOSITORY}/releases/download/");
    let url_of = |name: &str| {
        json["assets"].as_array()?.iter().find(|a| a["name"] == name)?["browser_download_url"]
            .as_str()
            .filter(|url| url.starts_with(&prefix))
            .map(str::to_string)
    };
    match (url_of(&file), url_of(CHECKSUMS)) {
        (Some(url), Some(sums_url)) => Ok(Some(Release { version: version.to_string(), file, url, sums_url, installer })),
        _ => Err(trf("La version {0} n'a pas de fichier installable automatiquement.", &[version.to_string()])),
    }
}

fn parse(version: &str) -> Option<(u64, u64, u64)> {
    let mut parts = version.split('.').map(|p| p.parse::<u64>().ok());
    let v = (parts.next()??, parts.next()??, parts.next()??);
    parts.next().is_none().then_some(v)
}

/// Empreinte attendue pour `file` dans un fichier « empreinte  nom ».
fn expected_hash(sums: &str, file: &str) -> Option<String> {
    sums.lines().find_map(|line| {
        let (hash, name) = line.trim().split_once(char::is_whitespace)?;
        (name.trim_start_matches([' ', '*']) == file && hash.len() == 64).then(|| hash.to_ascii_lowercase())
    })
}

fn sha256(bytes: &[u8]) -> String {
    Sha256::digest(bytes).iter().map(|b| format!("{b:02x}")).collect()
}

fn fetch(release: &Release, folder: &Path, tx: &Sender<Status>) {
    let _ = tx.send(Status::Downloading(release.version.clone()));
    let status = match stage(release, folder) {
        Ok(staged) => {
            *lock() = Some(staged.clone());
            Status::Ready(staged)
        }
        Err(e) => Status::Failed(e),
    };
    let _ = tx.send(status);
}

/// Télécharge le fichier et ne le garde que si son empreinte est celle publiée.
fn stage(release: &Release, folder: &Path) -> Result<Staged, String> {
    let damaged = || tr("Téléchargement refusé : l'empreinte ne correspond pas à celle publiée.").to_string();
    let sums = get(&release.sums_url, 64 * 1024)?;
    let sha = expected_hash(&String::from_utf8_lossy(&sums), &release.file).ok_or_else(damaged)?;
    let bytes = get(&release.url, MAX_FILE)?;
    if sha256(&bytes) != sha {
        return Err(damaged());
    }
    let cannot = |e: std::io::Error| trf("Installation impossible : {0}", &[e.to_string()]);
    fs::create_dir_all(folder).map_err(cannot)?;
    let path = folder.join(&release.file);
    fs::write(&path, bytes).map_err(cannot)?;
    Ok(Staged { version: release.version.clone(), path, sha256: sha, installer: release.installer })
}

fn install(staged: &Staged, relaunch: bool) -> Result<(), String> {
    let cannot = |e: std::io::Error| trf("Installation impossible : {0}", &[e.to_string()]);
    // revérifié juste avant de l'exécuter
    if sha256(&fs::read(&staged.path).map_err(cannot)?) != staged.sha256 {
        return Err(tr("Téléchargement refusé : l'empreinte ne correspond pas à celle publiée.").to_string());
    }
    if staged.installer {
        let mut setup = std::process::Command::new(&staged.path);
        setup.args(["/SP-", "/VERYSILENT", "/SUPPRESSMSGBOXES", "/NORESTART"]);
        if relaunch {
            setup.arg("/RELAUNCH=1");
        }
        setup.spawn().map_err(cannot)?;
    } else {
        let exe = std::env::current_exe().map_err(cannot)?;
        replace(&exe, &staged.path).map_err(cannot)?;
        if relaunch {
            std::process::Command::new(&exe).arg(RELAUNCHED).spawn().map_err(cannot)?;
        }
    }
    Ok(())
}

fn beside(exe: &Path, extension: &str) -> PathBuf {
    let mut name = exe.as_os_str().to_owned();
    name.push(extension);
    name.into()
}

/// Remplace `exe` par `new`. Windows permet de renommer un programme en cours, pas de l'écraser.
/// En cas d'échec, l'ancien reste en place.
fn replace(exe: &Path, new: &Path) -> std::io::Result<()> {
    let (copy, old) = (beside(exe, ".new"), beside(exe, ".old"));
    fs::copy(new, &copy)?;
    let _ = fs::remove_file(&old);
    fs::rename(exe, &old)?;
    fs::rename(&copy, exe).inspect_err(|_| {
        let _ = fs::rename(&old, exe);
    })
}

/// Efface les restes de la mise à jour précédente.
fn clean(folder: &Path) {
    let _ = fs::remove_dir_all(folder);
    if let Ok(exe) = std::env::current_exe() {
        let _ = fs::remove_file(beside(&exe, ".old"));
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn release(tag: &str, host: &str) -> serde_json::Value {
        let asset = |name: &str| serde_json::json!({"name": name, "browser_download_url": format!("{host}/releases/download/{tag}/{name}")});
        serde_json::json!({"tag_name": tag, "assets": [asset("sens-finder.exe"), asset("sens-finder-2.0.0-setup.exe"), asset(CHECKSUMS)]})
    }

    #[test]
    fn only_newer_releases_from_this_repository() {
        let json = release("v2.0.0", REPOSITORY);
        assert_eq!(pick(&json, "1.9.9", false).unwrap().unwrap().file, "sens-finder.exe");
        assert_eq!(pick(&json, "1.9.9", true).unwrap().unwrap().file, "sens-finder-2.0.0-setup.exe");
        assert_eq!(pick(&json, "2.0.0", false), Ok(None));
        assert_eq!(pick(&json, "10.0.0", false), Ok(None));
        assert!(pick(&release("v2.0.0", "https://example.com"), "1.0.0", false).is_err());
    }

    #[test]
    fn checksum_line_matches_the_exact_file() {
        let hash = "A".repeat(64);
        let sums = format!("{hash}  sens-finder.exe\r\n{}  other.exe\n", "b".repeat(64));
        assert_eq!(expected_hash(&sums, "sens-finder.exe"), Some("a".repeat(64)));
        assert_eq!(expected_hash(&sums, "finder.exe"), None);
        assert_eq!(sha256(b"abc"), "ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad");
    }

    #[test]
    fn replace_keeps_the_old_program_until_next_start() {
        let dir = std::env::temp_dir().join(format!("sf-update-{}", std::process::id()));
        fs::create_dir_all(&dir).unwrap();
        let (exe, new) = (dir.join("app.exe"), dir.join("download"));
        fs::write(&exe, "old").unwrap();
        fs::write(&new, "new").unwrap();
        replace(&exe, &new).unwrap();
        assert_eq!(fs::read_to_string(&exe).unwrap(), "new");
        assert_eq!(fs::read_to_string(beside(&exe, ".old")).unwrap(), "old");
        // un fichier absent ne doit rien casser
        assert!(replace(&exe, &dir.join("missing")).is_err());
        assert_eq!(fs::read_to_string(&exe).unwrap(), "new");
        fs::remove_dir_all(&dir).unwrap();
    }

    /// Contre la vraie publication (réseau) : `cargo test --release -- --ignored`.
    #[test]
    #[ignore]
    fn downloads_and_verifies_the_published_release() {
        let release = latest("0.0.1", true).unwrap().expect("une publication");
        let folder = std::env::temp_dir().join(format!("sf-release-{}", std::process::id()));
        let staged = stage(&release, &folder).unwrap();
        assert!(fs::metadata(&staged.path).unwrap().len() > 1_000_000);
        fs::remove_dir_all(&folder).unwrap();
    }
}
