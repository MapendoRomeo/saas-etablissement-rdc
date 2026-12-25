/**
 * Rafraîchissement de session côté BFF, partagé par `/api/auth/*` et par le
 * relais `/api/v1/*` (US-02-05, FR-AUTH-002).
 *
 * L'API fait tourner le jeton de rafraîchissement à chaque usage et révoque
 * toute la famille si un jeton déjà consommé réapparaît. Deux situations
 * ordinaires représentent pourtant l'ancien jeton :
 * - une page lance plusieurs lectures en parallèle à l'expiration de l'accès ;
 * - la réponse qui portait les nouveaux cookies s'est perdue (réseau coupé,
 *   page quittée pendant l'appel).
 *
 * Un seul échange est donc fait par jeton, et son résultat est gardé jusqu'à ce
 * que le navigateur présente le nouveau jeton, preuve qu'il l'a reçu. Passé ce
 * moment, l'ancien repart vers l'API, qui détecte la réutilisation.
 *
 * Le registre vit dans la mémoire du processus : plusieurs instances web
 * derrière un répartiteur exigent une affinité de session.
 */

import { createHash } from "node:crypto";
import { appelerApi } from "@/lib/auth/appel-api";
import {
  COOKIE_ACCES,
  COOKIE_REFRESH,
  MESSAGE_SESSION_INVALIDE,
  cookiesSession,
  lireCookie,
  reponseErreurBff,
  reponseSessionInvalideAvecPurge,
  type JetonsBff,
} from "@/lib/auth/bff-session";

/** Laisse finir les requêtes parties avec l'ancien jeton. */
const GRACE_MS = 30_000;
/** Durée d'une journée de travail, tant que la réception n'est pas confirmée. */
const RETENTION_MS = 12 * 60 * 60_000;
/** Un accès proche de sa fin ne vaut pas la peine d'être remis. */
const MARGE_ACCES_MS = 60_000;

export type MotifEchecRafraichissement =
  /** Jeton consommé, révoqué ou compte fermé : reconnexion obligatoire. */
  | "refuse"
  /** API injoignable, en panne ou débit limité : la session reste valable. */
  | "indisponible"
  /** Réponse hors contrat. */
  | "inattendu";

export type ResultatRafraichissement =
  /** `corps` est la réponse brute de l'API : ne jamais la relayer telle quelle. */
  | { ok: true; jetons: JetonsBff; corps: string }
  | { ok: false; motif: MotifEchecRafraichissement };

type Echange = {
  resultat: Promise<ResultatRafraichissement>;
  /** Fin utile de l'accès émis, connue une fois l'échange réussi. */
  accesJusqua: number;
};

type Registre = {
  /** Empreinte du jeton consommé → échange. */
  echanges: Map<string, Echange>;
  /** Empreinte du jeton émis → empreinte du jeton consommé. */
  origines: Map<string, string>;
};

const CLE_REGISTRE = Symbol.for("saas.bff.echanges");

/** Sur `globalThis` : chaque route compilée a sa propre copie des modules. */
function registre(): Registre {
  const porteur = globalThis as unknown as Record<symbol, Registre | undefined>;
  return (porteur[CLE_REGISTRE] ??= {
    echanges: new Map(),
    origines: new Map(),
  });
}

/** Vide le registre ; réservé aux tests. */
export function reinitialiserRafraichissements(): void {
  registre().echanges.clear();
  registre().origines.clear();
}

/** Les jetons ne servent jamais de clé en clair. */
function empreinte(jeton: string): string {
  return createHash("sha256").update(jeton).digest("base64url");
}

function plusTard(action: () => void, delai: number): void {
  setTimeout(action, delai).unref?.();
}

/**
 * Le navigateur présente un jeton issu d'un échange : il a reçu les nouveaux
 * cookies. L'ancien jeton, et ceux dont il descend, cessent d'être tolérés.
 */
function confirmerReception(jeton: string): void {
  const { echanges, origines } = registre();
  let cle: string | undefined = empreinte(jeton);
  while (cle) {
    const consomme: string | undefined = origines.get(cle);
    origines.delete(cle);
    if (consomme) {
      const perime = consomme;
      plusTard(() => echanges.delete(perime), GRACE_MS);
    }
    cle = consomme;
  }
}

/**
 * Jeton de rafraîchissement présenté par le navigateur. À lire à chaque requête
 * relayée, même si l'accès suffit : c'est ce qui clôt l'échange précédent.
 */
export function lireJetonRafraichissement(
  request: Request,
): string | undefined {
  const jeton = lireCookie(request, COOKIE_REFRESH);
  if (jeton) confirmerReception(jeton);
  return jeton;
}

function estTexteNonVide(valeur: unknown): valeur is string {
  return typeof valeur === "string" && valeur.trim() !== "";
}

function estNombrePositif(valeur: unknown): valeur is number {
  return typeof valeur === "number" && Number.isFinite(valeur) && valeur > 0;
}

function lireJetons(texte: string): JetonsBff | null {
  let corps: unknown;
  try {
    corps = JSON.parse(texte);
  } catch {
    return null;
  }
  if (typeof corps !== "object" || corps === null) return null;
  const donnees = corps as Record<string, unknown>;
  if (
    !estTexteNonVide(donnees.access_token) ||
    !estTexteNonVide(donnees.refresh_token) ||
    !estNombrePositif(donnees.expires_in) ||
    !estNombrePositif(donnees.refresh_expires_in)
  ) {
    return null;
  }
  return {
    access_token: donnees.access_token,
    refresh_token: donnees.refresh_token,
    expires_in: donnees.expires_in,
    refresh_expires_in: donnees.refresh_expires_in,
  };
}

async function echanger(
  request: Request,
  jeton: string,
): Promise<ResultatRafraichissement> {
  let statut: number;
  let texte: string;
  try {
    const reponse = await appelerApi(request, "/api/v1/auth/refresh", {
      method: "POST",
      headers: { "Content-Type": "application/json" },
      body: JSON.stringify({ refresh_token: jeton }),
    });
    statut = reponse.status;
    texte = await reponse.text();
  } catch {
    return { ok: false, motif: "indisponible" };
  }

  if (statut === 401) return { ok: false, motif: "refuse" };
  if (statut !== 200) {
    const passager = statut === 429 || statut >= 500;
    return { ok: false, motif: passager ? "indisponible" : "inattendu" };
  }
  const jetons = lireJetons(texte);
  // L'ancien jeton est déjà consommé : forcer la reconnexion plutôt que de le
  // représenter et faire révoquer la famille.
  return jetons
    ? { ok: true, jetons, corps: texte }
    : { ok: false, motif: "refuse" };
}

/** Échange le jeton une seule fois, même sous des appels simultanés. */
export async function rafraichirSession(
  request: Request,
  jeton: string,
): Promise<ResultatRafraichissement> {
  const { echanges, origines } = registre();
  const cle = empreinte(jeton);
  const existant = echanges.get(cle);
  if (existant) {
    const resultat = await existant.resultat;
    if (!resultat.ok || Date.now() < existant.accesJusqua) return resultat;
    // Réponse perdue il y a longtemps : l'accès émis alors a expiré, mais son
    // jeton de rafraîchissement n'a jamais servi.
    return rafraichirSession(request, resultat.jetons.refresh_token);
  }

  const echange: Echange = {
    accesJusqua: Number.POSITIVE_INFINITY,
    resultat: echanger(request, jeton).then((resultat) => {
      if (!resultat.ok) {
        echanges.delete(cle);
        return resultat;
      }
      const emis = empreinte(resultat.jetons.refresh_token);
      origines.set(emis, cle);
      echange.accesJusqua =
        Date.now() + resultat.jetons.expires_in * 1_000 - MARGE_ACCES_MS;
      plusTard(() => {
        echanges.delete(cle);
        origines.delete(emis);
      }, RETENTION_MS);
      return resultat;
    }),
  };
  echanges.set(cle, echange);
  return echange.resultat;
}

/** Traduit un échec en réponse BFF ; seul un refus purge les cookies. */
export function reponseEchecRafraichissement(
  motif: MotifEchecRafraichissement,
  messageIndisponible: string,
): Response {
  if (motif === "refuse") return reponseSessionInvalideAvecPurge();
  return motif === "indisponible"
    ? reponseErreurBff(503, "SERVICE_UNAVAILABLE", messageIndisponible)
    : reponseErreurBff(502, "INTERNAL_ERROR", messageIndisponible);
}

/** `true` si la réponse pose ou purge déjà les cookies de la session. */
function decideDeLaSession(reponse: Response): boolean {
  return reponse.headers
    .getSetCookie()
    .some((cookie) => cookie.startsWith(`${COOKIE_ACCES}=`));
}

/**
 * Exécute un appel d'API avec le jeton d'accès de la session. Le cookie d'accès
 * disparaît au bout de quinze minutes : s'il manque, la session est prolongée
 * et les nouveaux cookies accompagnent toute réponse, échec compris, sinon le
 * navigateur représenterait un jeton déjà consommé. Un `401` ne dit pas toujours
 * que la session est finie (identité à confirmer, mot de passe refusé) : seule
 * une réponse qui purge les cookies, ou en pose d'autres, garde la main.
 */
export async function avecSession(
  request: Request,
  messageIndisponible: string,
  action: (acces: string) => Promise<Response>,
): Promise<Response> {
  const jeton = lireJetonRafraichissement(request);
  const acces = lireCookie(request, COOKIE_ACCES);
  if (acces) return action(acces);
  if (!jeton) {
    return reponseErreurBff(401, "SESSION_INVALID", MESSAGE_SESSION_INVALIDE);
  }
  const prolongation = await rafraichirSession(request, jeton);
  if (!prolongation.ok) {
    return reponseEchecRafraichissement(
      prolongation.motif,
      messageIndisponible,
    );
  }
  const reponse = await action(prolongation.jetons.access_token);
  if (!decideDeLaSession(reponse)) {
    for (const cookie of cookiesSession(prolongation.jetons)) {
      reponse.headers.append("Set-Cookie", cookie);
    }
  }
  return reponse;
}
