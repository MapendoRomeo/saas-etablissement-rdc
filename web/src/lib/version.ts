/* Identification de la version déployée (EN-01-03). Les valeurs sont injectées
 * à la construction de l'image (NEXT_PUBLIC_APP_VERSION, NEXT_PUBLIC_GIT_SHA)
 * et affichées dans l'interface. */

export const APP_VERSION = process.env.NEXT_PUBLIC_APP_VERSION ?? "0.1.0";
export const GIT_SHA = process.env.NEXT_PUBLIC_GIT_SHA ?? "local";

export function formatBuildVersion(
  version: string = APP_VERSION,
  gitSha: string = GIT_SHA,
): string {
  const shortSha = gitSha.length > 7 ? gitSha.slice(0, 7) : gitSha;
  return `Version ${version} · ${shortSha}`;
}
