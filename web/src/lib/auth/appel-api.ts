/**
 * Appel de l'API depuis le serveur du site : le seul `fetch` vers elle. Il porte
 * toujours l'adresse et l'appareil du visiteur, dont dépendent les limites de
 * débit, le journal d'audit et la liste des appareils ; sinon toutes les écoles
 * n'auraient qu'une adresse, celle du site.
 */

const DELAI_MS = 10_000;

/** URL interne de l'API backend (`API_URL`, repli développement local). */
function baseApi(): string {
  const configuree = process.env.API_URL?.trim();
  const base =
    configuree && configuree.length > 0
      ? configuree
      : "http://127.0.0.1:8081";
  return base.replace(/\/+$/, "");
}

/**
 * `X-Forwarded-For` est transmis tel que reçu : le site n'y ajoute pas son
 * adresse, car l'API compte ses mandataires depuis la droite
 * (`API_TRUSTED_PROXY_HOPS`).
 */
function entetesVisiteur(request: Request): Record<string, string> {
  const entetes: Record<string, string> = {};
  for (const nom of ["User-Agent", "X-Forwarded-For"]) {
    const valeur = request.headers.get(nom)?.trim();
    if (valeur) entetes[nom] = valeur;
  }
  return entetes;
}

/** Comme `fetch`, avec dix secondes de délai si `signal` n'est pas donné. */
export function appelerApi(
  request: Request,
  chemin: string,
  init: RequestInit & { headers?: Record<string, string> } = {},
): Promise<Response> {
  return fetch(`${baseApi()}${chemin}`, {
    method: "GET",
    cache: "no-store",
    signal: AbortSignal.timeout(DELAI_MS),
    ...init,
    headers: {
      Accept: "application/json",
      ...init.headers,
      ...entetesVisiteur(request),
    },
  });
}
