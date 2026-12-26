import type { ErreurApi } from "@/lib/api/requetes";

export type ErreursServeur = {
  /** Message par champ connu du formulaire. */
  champs: Record<string, string>;
  /** Détails sans champ correspondant, à afficher en tête. */
  autres: string[];
};

const DETAIL = /^([a-z][a-z0-9_]*(?:[.[][a-z0-9_\]]+)*)\s*:\s*([\s\S]+)$/i;

/**
 * Répartit les `details` de l'API (« champ : message ») entre les champs du
 * formulaire. `correspondances` relie un champ de l'API à un champ d'écran
 * portant un autre nom.
 */
export function repartirDetails(
  details: readonly string[],
  estConnu: (champ: string) => boolean,
  correspondances: Readonly<Record<string, string>> = {},
): ErreursServeur {
  const champs: Record<string, string> = {};
  const autres: string[] = [];
  for (const detail of details) {
    const lu = DETAIL.exec(detail.trim());
    const brut = lu?.[1]?.replace(/\[(\w+)\]/g, ".$1");
    const champ = brut ? (correspondances[brut] ?? brut) : undefined;
    if (lu?.[2] && champ && estConnu(champ)) {
      champs[champ] ??= lu[2].trim();
    } else {
      autres.push(detail);
    }
  }
  return { champs, autres };
}

export function estErreurApi(erreur: unknown): erreur is ErreurApi {
  return erreur instanceof Error && erreur.name === "ErreurApi";
}
