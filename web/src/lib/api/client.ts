/**
 * Client HTTP du navigateur vers le relais `/api/v1/*` (guide frontend § C.5).
 *
 * `appelApi` ne lève jamais d'exception : succès et échec sont deux formes d'un
 * même résultat typé. Le serveur garantit un code d'erreur stable ; le message
 * affiché vient de la table ci-dessous quand le code est générique, sinon du
 * message français de l'API, rédigé pour l'utilisateur.
 */

export type MethodeApi = "GET" | "POST" | "PUT" | "PATCH" | "DELETE";

export type EchecApi = {
  ok: false;
  /** Statut HTTP ; `0` si la requête n'a pas abouti (réseau, délai). */
  statut: number;
  code: string;
  message: string;
  /** Erreurs de champ, au format « champ : message ». */
  details: string[];
  /** Référence à communiquer au support. */
  requestId?: string;
  /** Données jointes à l'erreur (ex. valeur du serveur lors d'un conflit). */
  data?: unknown;
};

export type ResultatApi<T> =
  | { ok: true; donnees: T; statut: number; etag?: string }
  | EchecApi;

type ValeurParametre = string | number | boolean | null | undefined;

/** Paramètres d'URL ; les valeurs vides sont omises, les listes répétées. */
export type ParametresApi = Record<
  string,
  ValeurParametre | readonly ValeurParametre[]
>;

export type OptionsAppel = {
  parametres?: ParametresApi;
  /** Objet sérialisé en JSON, ou `FormData` pour un téléversement. */
  corps?: unknown;
  /** Rend une création rejouable sans doublon (paiements, factures…). */
  cleIdempotence?: string;
  /** Version attendue de la ressource (concurrence optimiste). */
  ifMatch?: string;
  signal?: AbortSignal;
};

/** Émis quand l'API refuse la session ; la coque ouvre la reconnexion. */
export const EVENEMENT_SESSION_EXPIREE = "saas:session-expiree";

export const CODE_SESSION_INVALIDE = "SESSION_INVALID";

const MESSAGES: Record<string, string> = {
  SESSION_INVALID: "Votre session a expiré. Reconnectez-vous pour continuer.",
  FORBIDDEN:
    "Votre rôle ne permet pas cette action. Contactez la direction de l'établissement.",
  NOT_FOUND: "Cet élément est introuvable ou n'existe plus.",
  RATE_LIMITED: "Trop de requêtes en peu de temps. Patientez une minute.",
  SERVICE_UNAVAILABLE:
    "Le service est momentanément indisponible. Réessayez dans un instant.",
  INTERNAL_ERROR: "L'action n'a pas pu aboutir. Réessayez.",
  NETWORK_ERROR:
    "La connexion est interrompue. Vérifiez votre réseau puis réessayez.",
  CSRF_REJECTED:
    "La requête ne provient pas de l'application. Rechargez la page.",
};

/** Codes dont le message local prime sur celui du serveur. */
const CODES_GENERIQUES = new Set([
  "SESSION_INVALID",
  "SERVICE_UNAVAILABLE",
  "INTERNAL_ERROR",
  "NETWORK_ERROR",
  "CSRF_REJECTED",
]);

/**
 * Chemin same-origin d'une ressource API : `/students` devient
 * `/api/v1/students?…`. Sert aussi aux liens de téléchargement.
 */
export function urlApi(chemin: string, parametres?: ParametresApi): string {
  const base = chemin.startsWith("/api/")
    ? chemin
    : `/api/v1/${chemin.replace(/^\/+/, "")}`;
  if (!parametres) return base;
  const recherche = new URLSearchParams();
  for (const [cle, valeur] of Object.entries(parametres)) {
    for (const element of Array.isArray(valeur) ? valeur : [valeur]) {
      if (element === null || element === undefined || element === "") continue;
      recherche.append(cle, String(element));
    }
  }
  const texte = recherche.toString();
  if (!texte) return base;
  return `${base}${base.includes("?") ? "&" : "?"}${texte}`;
}

function echec(
  statut: number,
  code: string,
  message?: string,
  details: string[] = [],
  requestId?: string,
): EchecApi {
  const texte =
    !message || CODES_GENERIQUES.has(code)
      ? (MESSAGES[code] ?? message ?? MESSAGES.INTERNAL_ERROR!)
      : message;
  return { ok: false, statut, code, message: texte, details, requestId };
}

function codeParStatut(statut: number): string {
  if (statut === 401) return "SESSION_INVALID";
  if (statut === 403) return "FORBIDDEN";
  if (statut === 404) return "NOT_FOUND";
  if (statut === 429) return "RATE_LIMITED";
  if (statut >= 500) return "SERVICE_UNAVAILABLE";
  return "INTERNAL_ERROR";
}

/** Traduit une réponse non 2xx de l'API ou du relais. */
export async function lireEchec(reponse: Response): Promise<EchecApi> {
  const requete = reponse.headers.get("x-request-id") ?? undefined;
  try {
    const corps = (await reponse.json()) as Record<string, unknown>;
    const lu = echec(
      reponse.status,
      typeof corps.code === "string"
        ? corps.code
        : codeParStatut(reponse.status),
      typeof corps.message === "string" ? corps.message : undefined,
      Array.isArray(corps.details)
        ? corps.details.filter((d): d is string => typeof d === "string")
        : [],
      typeof corps.request_id === "string" ? corps.request_id : requete,
    );
    return "data" in corps ? { ...lu, data: corps.data } : lu;
  } catch {
    return echec(
      reponse.status,
      codeParStatut(reponse.status),
      undefined,
      [],
      requete,
    );
  }
}

function signalerSessionExpiree(): void {
  if (typeof window === "undefined") return;
  window.dispatchEvent(new CustomEvent(EVENEMENT_SESSION_EXPIREE));
}

/** Envoie la requête ; `EchecApi` si le réseau ou la session fait défaut. */
export async function requeteApi(
  methode: MethodeApi,
  chemin: string,
  options: OptionsAppel = {},
): Promise<Response | EchecApi> {
  const { corps, parametres, cleIdempotence, ifMatch, signal } = options;
  const entetes: Record<string, string> = { Accept: "application/json" };
  let contenu: BodyInit | undefined;
  if (corps instanceof FormData) {
    // Le navigateur fixe lui-même la frontière multipart.
    contenu = corps;
  } else if (corps !== undefined) {
    entetes["Content-Type"] = "application/json";
    contenu = JSON.stringify(corps);
  }
  if (cleIdempotence) entetes["Idempotency-Key"] = cleIdempotence;
  if (ifMatch) entetes["If-Match"] = ifMatch;

  let reponse: Response;
  try {
    reponse = await fetch(urlApi(chemin, parametres), {
      method: methode,
      headers: entetes,
      body: contenu,
      credentials: "same-origin",
      cache: "no-store",
      signal,
    });
  } catch {
    return echec(0, "NETWORK_ERROR");
  }
  if (reponse.ok) return reponse;

  const erreur = await lireEchec(reponse);
  if (erreur.code === CODE_SESSION_INVALIDE) signalerSessionExpiree();
  return erreur;
}

/**
 * Appelle l'API et rend un résultat typé.
 *
 * @example
 * const resultat = await appelApi<Eleve>("POST", "/students", { corps });
 * if (!resultat.ok) return afficher(resultat.message);
 */
export async function appelApi<T>(
  methode: MethodeApi,
  chemin: string,
  options?: OptionsAppel,
): Promise<ResultatApi<T>> {
  const reponse = await requeteApi(methode, chemin, options);
  if (!(reponse instanceof Response)) return reponse;
  const etag = reponse.headers.get("etag") ?? undefined;
  if (reponse.status === 204) {
    return { ok: true, donnees: undefined as T, statut: 204, etag };
  }
  try {
    const donnees = (await reponse.json()) as T;
    return { ok: true, donnees, statut: reponse.status, etag };
  } catch {
    return echec(reponse.status, "INTERNAL_ERROR");
  }
}

/** Nom de fichier annoncé par `Content-Disposition` (RFC 6266). */
export function nomDeFichier(disposition: string | null): string | null {
  if (!disposition) return null;
  const etendu = /filename\*\s*=\s*UTF-8''([^;]+)/i.exec(disposition)?.[1];
  if (etendu) {
    try {
      return decodeURIComponent(etendu.trim());
    } catch {
      // Encodage invalide : retomber sur le nom simple.
    }
  }
  const simple = /filename\s*=\s*"?([^";]+)"?/i.exec(disposition)?.[1];
  return simple?.trim() || null;
}

export type FichierApi = { blob: Blob; nom: string | null };

/**
 * PDF qui passent par un lien signé, valable cinq minutes : bulletin, fiche de
 * paie, reçu, facture, avoir. La même liste que l'API (`liens_signes.rs`).
 */
const PDF_PAR_LIEN =
  /^\/api\/v1\/(report-cards|payroll\/payslips|finance\/(receipts|invoices|credit-notes|refunds)|(platform|subscriptions)\/(invoices|receipts))\/[\da-f]{8}(-[\da-f]{4}){3}-[\da-f]{12}\/pdf$/i;

/**
 * Demande un lien puis l'ouvre ; un lien expiré en route est redemandé une fois.
 * Une API d'avant les liens répond 404 pendant une mise à jour : la route directe
 * reste ouverte.
 */
async function ouvrirParLien(
  path: string,
  signal?: AbortSignal,
): Promise<Response | EchecApi> {
  const ouvrir = async () => {
    const lien = await appelApi<{ url: string }>("POST", "/downloads", {
      corps: { path },
      signal,
    });
    if (!lien.ok && lien.statut !== 404) return lien;
    return requeteApi("GET", lien.ok ? lien.donnees.url : path, { signal });
  };
  const reponse = await ouvrir();
  const expire =
    !(reponse instanceof Response) && reponse.code === "DOWNLOAD_LINK_EXPIRED";
  return expire ? ouvrir() : reponse;
}

/** Récupère un fichier (PDF, CSV…) sans quitter la page. */
export async function chargerFichier(
  chemin: string,
  options?: OptionsAppel & { methode?: MethodeApi },
): Promise<ResultatApi<FichierApi>> {
  const adresse = urlApi(chemin, options?.parametres);
  const reponse = PDF_PAR_LIEN.test(adresse)
    ? await ouvrirParLien(adresse, options?.signal)
    : await requeteApi(options?.methode ?? "GET", chemin, options);
  if (!(reponse instanceof Response)) return reponse;
  try {
    const blob = await reponse.blob();
    return {
      ok: true,
      statut: reponse.status,
      donnees: {
        blob,
        nom: nomDeFichier(reponse.headers.get("content-disposition")),
      },
    };
  } catch {
    return echec(0, "NETWORK_ERROR");
  }
}

/** Télécharge un fichier ; `nomParDefaut` sert si l'API n'en annonce pas. */
export async function telecharger(
  chemin: string,
  nomParDefaut: string,
  options?: OptionsAppel & { methode?: MethodeApi },
): Promise<ResultatApi<FichierApi>> {
  const resultat = await chargerFichier(chemin, options);
  if (!resultat.ok) return resultat;
  const url = URL.createObjectURL(resultat.donnees.blob);
  const lien = document.createElement("a");
  lien.href = url;
  lien.download = resultat.donnees.nom ?? nomParDefaut;
  document.body.append(lien);
  lien.click();
  lien.remove();
  // Laisse au navigateur le temps de démarrer l'enregistrement.
  setTimeout(() => URL.revokeObjectURL(url), 10_000);
  return resultat;
}

/** Identifiant aléatoire, y compris hors contexte sécurisé (HTTP local). */
export function nouvelIdentifiant(): string {
  if (typeof crypto.randomUUID === "function") return crypto.randomUUID();
  const octets = crypto.getRandomValues(new Uint8Array(16));
  return Array.from(octets, (o) => o.toString(16).padStart(2, "0")).join("");
}
