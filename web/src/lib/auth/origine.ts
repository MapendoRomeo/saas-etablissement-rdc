/**
 * Contrôle d'origine des mutations (CSRF), en plus de `SameSite=Lax` : le
 * navigateur envoie toujours `Origin` sur une mutation. À défaut, seul
 * `Sec-Fetch-Site: same-origin`, que la page ne peut pas forger, est admis.
 */
export function estMemeOrigine(request: Request): boolean {
  const origine = request.headers.get("origin");
  if (origine === null) {
    return request.headers.get("sec-fetch-site") === "same-origin";
  }
  // Derrière un mandataire, `Host` est interne. Un site tiers ne peut pas
  // ajouter `X-Forwarded-Host` sans pré-vérification CORS, qui échoue ici.
  const hote =
    request.headers.get("x-forwarded-host")?.split(",")[0]?.trim() ||
    request.headers.get("host") ||
    new URL(request.url).host;
  try {
    return new URL(origine).host.toLowerCase() === hote.toLowerCase();
  } catch {
    return false;
  }
}
