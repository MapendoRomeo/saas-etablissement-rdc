/**
 * `next/navigation` simulé pour les tests : une URL en mémoire que le routeur
 * modifie réellement, donc filtres, pagination et liens se testent sans Next.
 * Installé pour tous les tests par `tests/setup.ts`.
 */

import * as React from "react";
import { vi } from "vitest";

const abonnes = new Set<() => void>();

function notifier() {
  for (const abonne of abonnes) abonne();
}

function sabonner(surChangement: () => void) {
  abonnes.add(surChangement);
  return () => abonnes.delete(surChangement);
}

// Comme Next, suit les écrans qui modifient l'historique sans le routeur.
if (typeof window !== "undefined") {
  for (const methode of ["pushState", "replaceState"] as const) {
    const origine = window.history[methode].bind(window.history);
    window.history[methode] = (...parametres) => {
      origine(...parametres);
      notifier();
    };
  }
}

/** Place le test sur une adresse, ex. `allerA("/eleves?q=Kabeya")`. */
export function allerA(chemin: string): void {
  window.history.replaceState(null, "", chemin);
}

export const routeur = {
  push: vi.fn(allerA),
  replace: vi.fn((chemin: string) => allerA(chemin)),
  refresh: vi.fn(),
  back: vi.fn(),
  forward: vi.fn(),
  prefetch: vi.fn(),
};

export const useRouter = () => routeur;

export function usePathname(): string {
  return React.useSyncExternalStore(
    sabonner,
    () => window.location.pathname,
    () => "/",
  );
}

export function useSearchParams(): URLSearchParams {
  const recherche = React.useSyncExternalStore(
    sabonner,
    () => window.location.search,
    () => "",
  );
  return React.useMemo(() => new URLSearchParams(recherche), [recherche]);
}

export const useParams = () => ({});

export function redirect(chemin: string): never {
  throw new Error(`NEXT_REDIRECT ${chemin}`);
}

export function notFound(): never {
  throw new Error("NEXT_NOT_FOUND");
}
