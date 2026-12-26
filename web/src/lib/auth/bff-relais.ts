/**
 * BFF — relais générique `/api/v1/*` vers l'API Rust (architecture § 12.1,
 * guide frontend § C.5).
 *
 * Le navigateur n'envoie que ses cookies `HttpOnly` ; le relais les convertit
 * en `Authorization: Bearer`, prolonge la session une seule fois si l'accès a
 * expiré, et renvoie la réponse en flux. Il ne contient aucune règle métier :
 * l'API reste seule juge des permissions et du tenant.
 *
 * Barrières, dans l'ordre : chemin (liste blanche, aucun encodage), origine
 * des mutations, type et taille du corps, session, type de la réponse.
 */

import { appelerApi } from "@/lib/auth/appel-api";
import {
  COOKIE_ACCES,
  COOKIE_SORTIE,
  COOKIE_STEP_UP,
  MESSAGE_SESSION_INVALIDE,
  cookiesSession,
  lireCookie,
  reponseErreurBff,
  reponseSessionInvalideAvecPurge,
} from "@/lib/auth/bff-session";
import { estMemeOrigine } from "@/lib/auth/origine";
import {
  lireJetonRafraichissement,
  rafraichirSession,
  reponseEchecRafraichissement,
} from "@/lib/auth/rafraichissement";

export const PREFIXE_RELAIS = "/api/v1/";

/** Écoles suspendues ou archivées : seul domaine ouvert par un ticket de sortie. */
const ECOLES_FERMEES = "closed-schools";

/** Domaines relayés. `auth` en est exclu : ses réponses portent des jetons.
 * `users`, `roles`, `invitations`… gardent leurs relais dédiés. */
export const DOMAINES_RELAYES: ReadonlySet<string> = new Set([
  "me",
  "tenant",
  "platform",
  "school",
  ECOLES_FERMEES,
  "academics",
  "students",
  "guardians",
  "enrollments",
  "staff",
  "timetable",
  "attendance",
  "assessment",
  "report-cards",
  "finance",
  "payroll",
  "documents",
  "downloads",
  "notifications",
  "reports",
  "sync",
  "family",
  "subscriptions",
]);

const METHODES_LECTURE = new Set(["GET", "HEAD"]);
const LONGUEUR_MAX_CHEMIN = 512;
const LONGUEUR_MAX_REQUETE = 4_096;
/** Alignées sur `API_MAX_BODY_BYTES` : 1 Mio par défaut, 10 Mio au plus. */
export const TAILLE_MAX_JSON = 1_048_576;
export const TAILLE_MAX_TELEVERSEMENT = 10_485_760;

const DELAI_MS = 30_000;
/** Générer un PDF ou un export peut dépasser le délai d'une lecture simple. */
const DELAI_DOCUMENTS_MS = 120_000;
const DOMAINES_DOCUMENTS = new Set([
  "documents",
  "downloads",
  "report-cards",
  "reports",
  "payroll",
]);

const MESSAGE_INDISPONIBLE =
  "Le service est momentanément indisponible. Réessayez dans un instant.";
const MESSAGE_INTROUVABLE = "La ressource demandée est introuvable.";

/**
 * Types que le navigateur peut recevoir sur notre origine. Un document HTML ou
 * SVG servi ici s'exécuterait avec la session de l'utilisateur.
 */
const TYPES_REPONSE_AUTORISES = new Set([
  "application/json",
  "application/problem+json",
  "application/pdf",
  "application/zip",
  "application/octet-stream",
  "application/vnd.openxmlformats-officedocument.spreadsheetml.sheet",
  "text/csv",
  "text/plain",
  "image/png",
  "image/jpeg",
  "image/webp",
]);

/** Seule politique de cache relayée : garder, mais revérifier à chaque lecture. */
const REVALIDATION = "private, no-cache";
const TYPES_REVALIDABLES = new Set(["image/png", "image/jpeg"]);

const ENTETES_REPONSE_RELAYES = [
  "content-type",
  "content-disposition",
  "etag",
  "last-modified",
  "retry-after",
  "x-request-id",
];

const SEGMENT_AUTORISE = /^[A-Za-z0-9][A-Za-z0-9._~-]*$/;
const ENTETE_CONDITION = /^[\x20-\x7e]{1,200}$/;
export const CLE_IDEMPOTENCE = /^[A-Za-z0-9_-]{8,128}$/;

function estLecture(methode: string): boolean {
  return METHODES_LECTURE.has(methode);
}

/**
 * Valide le chemin reçu et rend le chemin API, ou `null` s'il est refusé.
 * Aucun identifiant du produit n'a besoin d'encodage : `%`, segment vide,
 * `.`/`..` ou caractère inattendu sont refusés plutôt que normalisés.
 */
export function cheminApiAutorise(pathname: string): string | null {
  if (!pathname.startsWith(PREFIXE_RELAIS)) return null;
  if (pathname.length > LONGUEUR_MAX_CHEMIN) return null;
  const segments = pathname.slice(PREFIXE_RELAIS.length).split("/");
  if (!DOMAINES_RELAYES.has(segments[0] ?? "")) return null;
  for (const segment of segments) {
    if (!SEGMENT_AUTORISE.test(segment) || segment.includes("..")) return null;
  }
  return `${PREFIXE_RELAIS}${segments.join("/")}`;
}

type Corps = { octets: ArrayBuffer | null; type: string | null };

/** Lit le corps en mémoire : il doit pouvoir être rejoué après un `401`. */
async function lireCorps(request: Request): Promise<Corps | Response> {
  if (estLecture(request.method)) return { octets: null, type: null };

  const type = request.headers.get("content-type");
  const multipart = type?.toLowerCase().startsWith("multipart/form-data");
  const limite = multipart ? TAILLE_MAX_TELEVERSEMENT : TAILLE_MAX_JSON;
  const tropVolumineux = () =>
    reponseErreurBff(
      413,
      "PAYLOAD_TOO_LARGE",
      multipart
        ? "Le fichier dépasse la taille autorisée (10 Mo)."
        : "La requête est trop volumineuse.",
    );

  if (Number(request.headers.get("content-length") ?? 0) > limite) {
    return tropVolumineux();
  }

  const morceaux: Uint8Array[] = [];
  let taille = 0;
  if (request.body) {
    const lecteur = request.body.getReader();
    try {
      for (;;) {
        const { done, value } = await lecteur.read();
        if (done) break;
        taille += value.byteLength;
        if (taille > limite) {
          await lecteur.cancel();
          return tropVolumineux();
        }
        morceaux.push(value);
      }
    } catch {
      return reponseErreurBff(
        400,
        "VALIDATION_ERROR",
        "La requête est illisible.",
      );
    }
  }
  if (taille === 0) return { octets: null, type: null };

  if (!multipart && !type?.toLowerCase().startsWith("application/json")) {
    return reponseErreurBff(
      415,
      "UNSUPPORTED_MEDIA_TYPE",
      "Le format de la requête n'est pas pris en charge.",
    );
  }

  const octets = new Uint8Array(taille);
  let position = 0;
  for (const morceau of morceaux) {
    octets.set(morceau, position);
    position += morceau.byteLength;
  }
  return { octets: octets.buffer, type };
}

function entetesVersApi(
  request: Request,
  jeton: string,
  corps: Corps,
): Record<string, string> {
  const entetes: Record<string, string> = {
    Accept: request.headers.get("accept") ?? "application/json",
    Authorization: `Bearer ${jeton}`,
  };
  if (corps.type) entetes["Content-Type"] = corps.type;

  const cle = request.headers.get("idempotency-key");
  if (cle && CLE_IDEMPOTENCE.test(cle)) entetes["Idempotency-Key"] = cle;

  for (const nom of ["If-Match", "If-None-Match"]) {
    const valeur = request.headers.get(nom);
    if (valeur && ENTETE_CONDITION.test(valeur)) entetes[nom] = valeur;
  }

  // Le jeton de step-up vit dans un cookie `HttpOnly` : seul le serveur peut
  // le présenter à l'API pour une action sensible.
  const stepUp = lireCookie(request, COOKIE_STEP_UP);
  if (stepUp) entetes["X-Step-Up-Token"] = stepUp;
  return entetes;
}

/** `401` qui ne disent rien de la session : la prolonger ou la purger serait faux. */
const REFUS_HORS_SESSION: ReadonlySet<unknown> = new Set([
  "STEP_UP_REQUIRED",
  "DOWNLOAD_LINK_EXPIRED",
]);

/** `true` si le `401` porte sur la session elle-même. */
async function estRefusDeSession(reponse: Response): Promise<boolean> {
  if (reponse.status !== 401) return false;
  try {
    const corps = (await reponse.clone().json()) as { code?: unknown };
    return !REFUS_HORS_SESSION.has(corps.code);
  } catch {
    return true;
  }
}

/** Réponse hors contrat : enveloppe d'erreur du produit, sans son contenu. */
function traduireEchecBrut(statut: number): Response {
  if (statut === 404) {
    return reponseErreurBff(404, "NOT_FOUND", MESSAGE_INTROUVABLE);
  }
  if (statut === 429) {
    return reponseErreurBff(
      429,
      "RATE_LIMITED",
      "Trop de requêtes en peu de temps. Patientez une minute.",
    );
  }
  return statut >= 500
    ? reponseErreurBff(503, "SERVICE_UNAVAILABLE", MESSAGE_INDISPONIBLE)
    : reponseErreurBff(502, "INTERNAL_ERROR", MESSAGE_INDISPONIBLE);
}

function relayerReponse(reponseApi: Response, cookies: string[]): Response {
  const type = reponseApi.headers.get("content-type");
  const typeNu = type?.split(";")[0]?.trim().toLowerCase();
  // Le logo de l'école se revérifie au lieu de se retélécharger à chaque page.
  // Ni un document, ni une donnée, ni une réponse qui porte des jetons ne se garde.
  const revalidable =
    reponseApi.headers.get("cache-control") === REVALIDATION &&
    cookies.length === 0 &&
    (reponseApi.status === 304 || TYPES_REVALIDABLES.has(typeNu ?? ""));
  const entetes = new Headers({
    "Cache-Control": revalidable ? REVALIDATION : "no-store",
    "X-Content-Type-Options": "nosniff",
  });
  for (const cookie of cookies) entetes.append("Set-Cookie", cookie);

  const sansCorps =
    reponseApi.status === 204 ||
    reponseApi.status === 205 ||
    reponseApi.status === 304 ||
    reponseApi.body === null;

  const typeAdmis = typeNu !== undefined && TYPES_REPONSE_AUTORISES.has(typeNu);
  if (!typeAdmis && (!sansCorps || reponseApi.status >= 400)) {
    // Une page d'erreur de proxy, une route inconnue de l'API (réponse vide) ou
    // un contenu actif n'atteint pas le navigateur : seul le sens est rendu.
    void reponseApi.body?.cancel();
    const echec = traduireEchecBrut(reponseApi.status);
    for (const cookie of cookies) echec.headers.append("Set-Cookie", cookie);
    return echec;
  }

  for (const nom of ENTETES_REPONSE_RELAYES) {
    const valeur = reponseApi.headers.get(nom);
    if (valeur) entetes.set(nom, valeur);
  }
  return new Response(sansCorps ? null : reponseApi.body, {
    status: reponseApi.status,
    headers: entetes,
  });
}

/** Gestionnaire unique des cinq méthodes du relais. */
export async function relayerVersApi(request: Request): Promise<Response> {
  const url = new URL(request.url);
  const chemin = cheminApiAutorise(url.pathname);
  if (!chemin || url.search.length > LONGUEUR_MAX_REQUETE) {
    return reponseErreurBff(404, "NOT_FOUND", MESSAGE_INTROUVABLE);
  }

  if (!estLecture(request.method) && !estMemeOrigine(request)) {
    return reponseErreurBff(
      403,
      "CSRF_REJECTED",
      "La requête ne provient pas de l'application. Rechargez la page.",
    );
  }

  const corps = await lireCorps(request);
  if (corps instanceof Response) return corps;

  const acces = lireCookie(request, COOKIE_ACCES);
  const jeton = lireJetonRafraichissement(request);
  const domaine = chemin.slice(PREFIXE_RELAIS.length).split("/")[0] ?? "";
  // Un ticket efface la session du navigateur en arrivant (bff-session.ts). S'il y en a une,
  // elle a été ouverte ensuite, peut-être par quelqu'un d'autre : elle seule compte.
  const sortie =
    domaine === ECOLES_FERMEES && !acces && !jeton
      ? lireCookie(request, COOKIE_SORTIE)
      : undefined;
  if (!acces && !jeton && !sortie) {
    return reponseErreurBff(401, "SESSION_INVALID", MESSAGE_SESSION_INVALIDE);
  }

  const delai = DOMAINES_DOCUMENTS.has(domaine) ? DELAI_DOCUMENTS_MS : DELAI_MS;

  const appeler = (porteur: string): Promise<Response> =>
    appelerApi(request, `${chemin}${url.search}`, {
      method: request.method,
      headers: entetesVersApi(request, porteur, corps),
      body: corps.octets,
      redirect: "manual",
      signal: AbortSignal.any([request.signal, AbortSignal.timeout(delai)]),
    });

  let cookies: string[] = [];
  try {
    if (sortie) return relayerReponse(await appeler(sortie), cookies);
    if (acces) {
      const reponse = await appeler(acces);
      if (!(await estRefusDeSession(reponse))) {
        return relayerReponse(reponse, cookies);
      }
      if (!jeton) return reponseSessionInvalideAvecPurge();
    }

    // `jeton` est défini ici : l'absence des deux cookies est déjà traitée.
    const prolongation = await rafraichirSession(request, jeton as string);
    if (!prolongation.ok) {
      return reponseEchecRafraichissement(
        prolongation.motif,
        MESSAGE_INDISPONIBLE,
      );
    }
    cookies = cookiesSession(prolongation.jetons);

    const rejouee = await appeler(prolongation.jetons.access_token);
    if (await estRefusDeSession(rejouee)) {
      return reponseSessionInvalideAvecPurge();
    }
    return relayerReponse(rejouee, cookies);
  } catch {
    // Délai dépassé ou API injoignable. Les jetons déjà tournés doivent
    // atteindre le navigateur, sinon il représenterait l'ancien.
    const echec = reponseErreurBff(
      503,
      "SERVICE_UNAVAILABLE",
      MESSAGE_INDISPONIBLE,
    );
    for (const cookie of cookies) echec.headers.append("Set-Cookie", cookie);
    return echec;
  }
}
