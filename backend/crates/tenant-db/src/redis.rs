//! Client Redis minimal (protocole RESP2) partagé par le cache cloisonné par
//! tenant et la file de jobs (US-04-04, architecture § 6.4).
//!
//! Aucune dépendance externe : une connexion TCP à durée bornée par commande,
//! authentification optionnelle (`AUTH`) et sélection de base (`SELECT`)
//! d'après l'URL `redis://[utilisateur:mot_de_passe@]hôte[:port][/base]`. Le
//! mot de passe n'est jamais journalisé ni inclus dans un message d'erreur.

use std::fmt;
use std::time::Duration;

use tokio::io::{AsyncBufReadExt, AsyncReadExt, AsyncWriteExt, BufReader};
use tokio::net::TcpStream;
use tokio::net::tcp::OwnedWriteHalf;

const DELAI_OPERATION: Duration = Duration::from_secs(5);
const TAILLE_LIGNE_MAX: usize = 64 * 1024;
const TAILLE_REPONSE_MAX: usize = 16 * 1024 * 1024;

/// Configuration de connexion à Redis (mot de passe jamais affiché).
#[derive(Clone)]
pub struct RedisConfig {
    host: String,
    port: u16,
    username: Option<String>,
    password: Option<String>,
    db: u32,
}

impl fmt::Debug for RedisConfig {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("RedisConfig")
            .field("host", &self.host)
            .field("port", &self.port)
            .field("db", &self.db)
            .field("authentification", &self.password.is_some())
            .finish()
    }
}

/// Erreur du client Redis (aucune donnée secrète dans le message).
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum RedisError {
    Configuration(String),
    Io(String),
    Protocole(String),
    Commande(String),
}

impl fmt::Display for RedisError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Configuration(message)
            | Self::Io(message)
            | Self::Protocole(message)
            | Self::Commande(message) => f.write_str(message),
        }
    }
}

impl std::error::Error for RedisError {}

/// Réponse RESP2 prise en charge par les usages du socle.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum Reponse {
    Simple(String),
    Entier(i64),
    Bulk(Option<Vec<u8>>),
}

impl Reponse {
    /// Exige une réponse `+OK` (authentification, sélection de base).
    pub(crate) fn exiger_ok(self) -> Result<(), RedisError> {
        match self {
            Self::Simple(ref valeur) if valeur == "OK" => Ok(()),
            autre => Err(RedisError::Protocole(format!(
                "réponse Redis inattendue : {autre:?}"
            ))),
        }
    }
}

impl RedisConfig {
    /// Analyse `redis://[utilisateur:mot_de_passe@]hôte[:port][/base]`.
    pub fn depuis_url(url: &str) -> Result<Self, RedisError> {
        let url = url.trim();
        let Some(reste) = url.strip_prefix("redis://") else {
            return Err(RedisError::Configuration(
                "URL Redis invalide : préfixe redis:// attendu".to_string(),
            ));
        };
        let (userinfo, hote_base) = match reste.rsplit_once('@') {
            Some((infos, hote)) => (Some(infos), hote),
            None => (None, reste),
        };
        let (hote_port, base) = match hote_base.split_once('/') {
            Some((hote_port, base)) => (hote_port, base),
            None => (hote_base, ""),
        };
        if hote_port.is_empty() {
            return Err(RedisError::Configuration(
                "URL Redis invalide : hôte manquant".to_string(),
            ));
        }
        let (host, port) = if let Some(reste_v6) = hote_port.strip_prefix('[') {
            let (hote, apres) = reste_v6.split_once(']').ok_or_else(|| {
                RedisError::Configuration(
                    "URL Redis invalide : adresse IPv6 incomplète".to_string(),
                )
            })?;
            let port = match apres.strip_prefix(':') {
                Some(port) => port.parse::<u16>().map_err(|_| {
                    RedisError::Configuration("URL Redis invalide : port invalide".to_string())
                })?,
                None if apres.is_empty() => 6379,
                None => {
                    return Err(RedisError::Configuration(
                        "URL Redis invalide : port invalide".to_string(),
                    ));
                }
            };
            (format!("[{hote}]"), port)
        } else if let Some((hote, port)) = hote_port.rsplit_once(':') {
            if hote.is_empty() {
                return Err(RedisError::Configuration(
                    "URL Redis invalide : hôte manquant".to_string(),
                ));
            }
            let port = port.parse::<u16>().map_err(|_| {
                RedisError::Configuration("URL Redis invalide : port invalide".to_string())
            })?;
            (hote.to_string(), port)
        } else {
            (hote_port.to_string(), 6379)
        };
        let db = if base.is_empty() {
            0
        } else {
            base.parse::<u32>().map_err(|_| {
                RedisError::Configuration("URL Redis invalide : base invalide".to_string())
            })?
        };
        let (username, password) = match userinfo {
            Some(infos) if !infos.is_empty() => match infos.split_once(':') {
                Some((user, mot_de_passe)) => (
                    (!user.is_empty()).then(|| user.to_string()),
                    Some(mot_de_passe.to_string()),
                ),
                None => (None, Some(infos.to_string())),
            },
            _ => (None, None),
        };
        Ok(Self {
            host,
            port,
            username,
            password,
            db,
        })
    }

    pub fn host(&self) -> &str {
        &self.host
    }

    pub fn port(&self) -> u16 {
        self.port
    }

    /// Exécute une commande et retourne sa réponse.
    pub(crate) async fn executer(&self, args: &[&[u8]]) -> Result<Reponse, RedisError> {
        tokio::time::timeout(DELAI_OPERATION, self.executer_sans_delai(args))
            .await
            .map_err(|_| RedisError::Io("délai d'opération Redis dépassé".to_string()))?
    }

    async fn executer_sans_delai(&self, args: &[&[u8]]) -> Result<Reponse, RedisError> {
        if args.is_empty() {
            return Err(RedisError::Protocole(
                "commande Redis vide refusée".to_string(),
            ));
        }
        let flux = TcpStream::connect((self.host.as_str(), self.port))
            .await
            .map_err(|err| RedisError::Io(format!("connexion Redis impossible : {err}")))?;
        let (lecture, mut ecriture) = flux.into_split();
        let mut lecteur = BufReader::new(lecture);

        if let Some(mot_de_passe) = &self.password {
            match &self.username {
                Some(utilisateur) => {
                    envoyer(
                        &mut ecriture,
                        &[b"AUTH", utilisateur.as_bytes(), mot_de_passe.as_bytes()],
                    )
                    .await?;
                }
                None => {
                    envoyer(&mut ecriture, &[b"AUTH", mot_de_passe.as_bytes()]).await?;
                }
            }
            lire_reponse(&mut lecteur).await?.exiger_ok()?;
        }
        if self.db != 0 {
            let base = self.db.to_string();
            envoyer(&mut ecriture, &[b"SELECT", base.as_bytes()]).await?;
            lire_reponse(&mut lecteur).await?.exiger_ok()?;
        }

        envoyer(&mut ecriture, args).await?;
        lire_reponse(&mut lecteur).await
    }
}

/// Vérifie que Redis répond, authentifié comme le reste de l'API.
pub async fn verifier(url: &str) -> Result<(), RedisError> {
    match RedisConfig::depuis_url(url)?.executer(&[b"PING"]).await? {
        Reponse::Simple(reponse) if reponse == "PONG" => Ok(()),
        autre => Err(RedisError::Protocole(format!(
            "réponse Redis inattendue : {autre:?}"
        ))),
    }
}

/// Encode et envoie une commande RESP2 sous forme de tableau de chaînes binaires.
async fn envoyer(ecriture: &mut OwnedWriteHalf, args: &[&[u8]]) -> Result<(), RedisError> {
    let mut tampon = Vec::with_capacity(64);
    tampon.extend_from_slice(format!("*{}\r\n", args.len()).as_bytes());
    for arg in args {
        tampon.extend_from_slice(format!("${}\r\n", arg.len()).as_bytes());
        tampon.extend_from_slice(arg);
        tampon.extend_from_slice(b"\r\n");
    }
    ecriture
        .write_all(&tampon)
        .await
        .map_err(|err| RedisError::Io(format!("écriture Redis impossible : {err}")))?;
    ecriture
        .flush()
        .await
        .map_err(|err| RedisError::Io(format!("écriture Redis impossible : {err}")))
}

async fn lire_ligne(
    lecteur: &mut BufReader<tokio::net::tcp::OwnedReadHalf>,
) -> Result<Vec<u8>, RedisError> {
    let mut ligne = Vec::new();
    let lus = lecteur
        .read_until(b'\n', &mut ligne)
        .await
        .map_err(|err| RedisError::Io(format!("lecture Redis impossible : {err}")))?;
    if lus == 0 {
        return Err(RedisError::Protocole(
            "connexion Redis fermée avant la réponse".to_string(),
        ));
    }
    if ligne.len() > TAILLE_LIGNE_MAX {
        return Err(RedisError::Protocole("ligne Redis trop longue".to_string()));
    }
    if ligne.ends_with(b"\n") {
        ligne.pop();
        if ligne.ends_with(b"\r") {
            ligne.pop();
        }
    }
    Ok(ligne)
}

async fn lire_reponse(
    lecteur: &mut BufReader<tokio::net::tcp::OwnedReadHalf>,
) -> Result<Reponse, RedisError> {
    let ligne = lire_ligne(lecteur).await?;
    let Some((&prefixe, reste)) = ligne.split_first() else {
        return Err(RedisError::Protocole("réponse Redis vide".to_string()));
    };
    match prefixe {
        b'+' => Ok(Reponse::Simple(String::from_utf8_lossy(reste).into_owned())),
        b'-' => Err(RedisError::Commande(
            String::from_utf8_lossy(reste).into_owned(),
        )),
        b':' => {
            let nombre = std::str::from_utf8(reste)
                .ok()
                .and_then(|texte| texte.parse::<i64>().ok())
                .ok_or_else(|| RedisError::Protocole("entier Redis invalide".to_string()))?;
            Ok(Reponse::Entier(nombre))
        }
        b'$' => {
            let taille = std::str::from_utf8(reste)
                .ok()
                .and_then(|texte| texte.parse::<i64>().ok())
                .ok_or_else(|| RedisError::Protocole("longueur Redis invalide".to_string()))?;
            if taille < 0 {
                return Ok(Reponse::Bulk(None));
            }
            let taille = usize::try_from(taille)
                .map_err(|_| RedisError::Protocole("longueur Redis invalide".to_string()))?;
            if taille > TAILLE_REPONSE_MAX {
                return Err(RedisError::Protocole(
                    "réponse Redis trop volumineuse".to_string(),
                ));
            }
            let mut contenu = vec![0u8; taille + 2];
            lecteur
                .read_exact(&mut contenu)
                .await
                .map_err(|err| RedisError::Io(format!("lecture Redis impossible : {err}")))?;
            if !contenu.ends_with(b"\r\n") {
                return Err(RedisError::Protocole(
                    "réponse Redis mal terminée".to_string(),
                ));
            }
            contenu.truncate(taille);
            Ok(Reponse::Bulk(Some(contenu)))
        }
        autre => Err(RedisError::Protocole(format!(
            "type de réponse Redis non pris en charge : {}",
            autre as char
        ))),
    }
}

/// Double Redis en mémoire pour les tests unitaires (aucun réseau externe).
#[cfg(test)]
pub(crate) mod test_support {
    use std::collections::HashMap;
    use std::sync::{Arc, Mutex};

    use tokio::io::{AsyncBufReadExt, AsyncReadExt, AsyncWriteExt, BufReader};
    use tokio::net::tcp::OwnedReadHalf;
    use tokio::net::{TcpListener, TcpStream};

    #[derive(Default)]
    pub(crate) struct EtatRedis {
        pub valeurs: HashMap<String, Vec<u8>>,
        pub listes: HashMap<String, Vec<Vec<u8>>>,
        pub expires: HashMap<String, u64>,
        pub commandes: Vec<Vec<String>>,
    }

    /// Serveur RESP2 minimal qui enregistre chaque commande et simule les
    /// commandes utilisées par le cache et la file de jobs.
    pub(crate) struct FakeRedis {
        pub adresse: String,
        etat: Arc<Mutex<EtatRedis>>,
    }

    impl FakeRedis {
        pub async fn demarrer() -> Self {
            let ecoute = TcpListener::bind("127.0.0.1:0")
                .await
                .expect("écoute du faux Redis");
            let adresse = ecoute
                .local_addr()
                .expect("adresse du faux Redis")
                .to_string();
            let etat = Arc::new(Mutex::new(EtatRedis::default()));
            let etat_serveur = Arc::clone(&etat);
            tokio::spawn(async move {
                loop {
                    let Ok((flux, _)) = ecoute.accept().await else {
                        break;
                    };
                    let etat = Arc::clone(&etat_serveur);
                    tokio::spawn(async move {
                        servir_connexion(flux, etat).await;
                    });
                }
            });
            Self { adresse, etat }
        }

        pub fn url(&self) -> String {
            format!("redis://{}", self.adresse)
        }

        pub fn commandes(&self) -> Vec<Vec<String>> {
            self.etat
                .lock()
                .expect("état du faux Redis")
                .commandes
                .clone()
        }

        pub fn pousser_liste_brute(&self, cle: &str, charge: &[u8]) {
            self.etat
                .lock()
                .expect("état du faux Redis")
                .listes
                .entry(cle.to_string())
                .or_default()
                .insert(0, charge.to_vec());
        }

        pub fn ecrire_valeur_brute(&self, cle: &str, valeur: &str) {
            self.etat
                .lock()
                .expect("état du faux Redis")
                .valeurs
                .insert(cle.to_string(), valeur.as_bytes().to_vec());
        }

        pub fn expiration(&self, cle: &str) -> Option<u64> {
            self.etat
                .lock()
                .expect("état du faux Redis")
                .expires
                .get(cle)
                .copied()
        }
    }

    async fn servir_connexion(flux: TcpStream, etat: Arc<Mutex<EtatRedis>>) {
        let (lecture, mut ecriture) = flux.into_split();
        let mut lecteur = BufReader::new(lecture);
        while let Some(args) = lire_commande(&mut lecteur).await {
            let texte: Vec<String> = args
                .iter()
                .map(|arg| String::from_utf8_lossy(arg).into_owned())
                .collect();
            let reponse = {
                let mut garde = etat.lock().expect("état du faux Redis");
                garde.commandes.push(texte);
                executer_commande(&mut garde, &args)
            };
            if ecriture.write_all(&reponse).await.is_err() {
                break;
            }
            if ecriture.flush().await.is_err() {
                break;
            }
        }
    }

    fn executer_commande(etat: &mut EtatRedis, args: &[Vec<u8>]) -> Vec<u8> {
        let Some(commande) = args
            .first()
            .map(|arg| String::from_utf8_lossy(arg).to_uppercase())
        else {
            return b"-ERR commande vide\r\n".to_vec();
        };
        let texte = |index: usize| {
            args.get(index)
                .map(|arg| String::from_utf8_lossy(arg).into_owned())
                .unwrap_or_default()
        };
        match commande.as_str() {
            "PING" => b"+PONG\r\n".to_vec(),
            "AUTH" | "SELECT" => b"+OK\r\n".to_vec(),
            "SET" => {
                let cle = texte(1);
                let valeur = args.get(2).cloned().unwrap_or_default();
                let mut ttl = None;
                let mut index = 3;
                while index < args.len() {
                    if String::from_utf8_lossy(&args[index]).eq_ignore_ascii_case("EX") {
                        ttl = args
                            .get(index + 1)
                            .and_then(|valeur| String::from_utf8_lossy(valeur).parse::<u64>().ok());
                        index += 2;
                    } else {
                        index += 1;
                    }
                }
                etat.valeurs.insert(cle.clone(), valeur);
                match ttl {
                    Some(secondes) => {
                        etat.expires.insert(cle, secondes);
                    }
                    None => {
                        etat.expires.remove(&cle);
                    }
                }
                b"+OK\r\n".to_vec()
            }
            "GET" => match etat.valeurs.get(&texte(1)) {
                Some(valeur) => bulk(valeur),
                None => b"$-1\r\n".to_vec(),
            },
            "INCR" => {
                let cle = texte(1);
                let courant: i64 = etat
                    .valeurs
                    .get(&cle)
                    .and_then(|valeur| String::from_utf8_lossy(valeur).parse::<i64>().ok())
                    .unwrap_or(0);
                let suivant = courant.saturating_add(1);
                etat.valeurs.insert(cle, suivant.to_string().into_bytes());
                format!(":{suivant}\r\n").into_bytes()
            }
            "TTL" => {
                let cle = texte(1);
                if !etat.valeurs.contains_key(&cle) && !etat.listes.contains_key(&cle) {
                    b":-2\r\n".to_vec()
                } else if let Some(secondes) = etat.expires.get(&cle) {
                    format!(":{secondes}\r\n").into_bytes()
                } else {
                    b":-1\r\n".to_vec()
                }
            }
            "DEL" => {
                let mut supprimees = 0;
                for arg in args.iter().skip(1) {
                    let cle = String::from_utf8_lossy(arg).into_owned();
                    if etat.valeurs.remove(&cle).is_some() || etat.listes.remove(&cle).is_some() {
                        supprimees += 1;
                    }
                    etat.expires.remove(&cle);
                }
                format!(":{supprimees}\r\n").into_bytes()
            }
            "EXPIRE" => {
                let cle = texte(1);
                let secondes: u64 = texte(2).parse().unwrap_or(0);
                let existe = etat.valeurs.contains_key(&cle) || etat.listes.contains_key(&cle);
                if existe {
                    etat.expires.insert(cle, secondes);
                    b":1\r\n".to_vec()
                } else {
                    b":0\r\n".to_vec()
                }
            }
            "LPUSH" => {
                let cle = texte(1);
                let liste = etat.listes.entry(cle).or_default();
                for arg in args.iter().skip(2) {
                    liste.insert(0, arg.clone());
                }
                format!(":{}\r\n", liste.len()).into_bytes()
            }
            "RPOP" => {
                let cle = texte(1);
                let element = etat.listes.get_mut(&cle).and_then(|liste| liste.pop());
                match element {
                    Some(valeur) => bulk(&valeur),
                    None => b"$-1\r\n".to_vec(),
                }
            }
            _ => b"-ERR commande inconnue\r\n".to_vec(),
        }
    }

    fn bulk(valeur: &[u8]) -> Vec<u8> {
        let mut sortie = format!("${}\r\n", valeur.len()).into_bytes();
        sortie.extend_from_slice(valeur);
        sortie.extend_from_slice(b"\r\n");
        sortie
    }

    async fn lire_commande(lecteur: &mut BufReader<OwnedReadHalf>) -> Option<Vec<Vec<u8>>> {
        let mut ligne = String::new();
        let lus = lecteur.read_line(&mut ligne).await.ok()?;
        if lus == 0 {
            return None;
        }
        let ligne = ligne.trim_end_matches(['\r', '\n']);
        let nombre: usize = ligne.strip_prefix('*')?.parse().ok()?;
        let mut args = Vec::with_capacity(nombre);
        for _ in 0..nombre {
            let mut entete = String::new();
            lecteur.read_line(&mut entete).await.ok()?;
            let taille: usize = entete
                .trim_end_matches(['\r', '\n'])
                .strip_prefix('$')?
                .parse()
                .ok()?;
            let mut valeur = vec![0u8; taille + 2];
            lecteur.read_exact(&mut valeur).await.ok()?;
            valeur.truncate(taille);
            args.push(valeur);
        }
        Some(args)
    }
}
