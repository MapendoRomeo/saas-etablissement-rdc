/** Rend un écran connecté avec session, année et réponses d'API fournies. */

import { QueryClientProvider } from "@tanstack/react-query";
import { render, type RenderResult } from "@testing-library/react";
import type { ReactNode } from "react";
import { vi, type Mock } from "vitest";
import { creerClientRequetes } from "@/lib/api/requetes";
import { FournisseurAnnee } from "@/lib/session/annee";
import { FournisseurSession } from "@/lib/session/session";
import type { Session } from "@/lib/session/types";
import { allerA } from "./navigation";

export function sessionDeTest(partiel: Partial<Session> = {}): Session {
  return {
    user: { id: "u-1", email: "direction@ecole.test" },
    tenant: {
      id: "t-1",
      name: "Institut Lumière",
      base_currency: "USD",
      timezone: "Africa/Kinshasa",
      status: "active",
    },
    membership_id: "m-1",
    is_owner: false,
    roles: [{ kind: "system", code: "DIRECTEUR", name: "Directeur" }],
    permissions: [],
    person: { id: "p-1", display_name: "Jean Mukendi" },
    profiles: {
      teacher_id: null,
      student_id: null,
      guardian_id: null,
      employee_id: null,
    },
    current_year: { id: "a-2026", name: "2026-2027", status: "active" },
    periods: [],
    platform_permissions: [],
    ...partiel,
  };
}

export type AppelRecu = {
  methode: string;
  chemin: string;
  recherche: URLSearchParams;
  corps: unknown;
  entetes: Headers;
};

type Reponse = { statut?: number; corps?: unknown } | Response;
export type ReponsesApi = Record<
  string,
  Reponse | ((appel: AppelRecu) => Reponse)
>;

/**
 * Remplace `fetch`. Les clés sont « METHODE /chemin », sans `/api/v1` :
 * `{ "GET /students": { corps: { items: [], … } } }`. Un appel non prévu
 * échoue bruyamment.
 */
export function simulerApi(
  reponses: ReponsesApi,
): Mock<(appel: AppelRecu) => void> {
  const appels = vi.fn<(appel: AppelRecu) => void>();
  vi.stubGlobal(
    "fetch",
    async (entree: string, init: RequestInit = {}): Promise<Response> => {
      const url = new URL(entree, "http://localhost");
      const chemin = url.pathname.replace(/^\/api\/v1/, "");
      const methode = init.method ?? "GET";
      const appel: AppelRecu = {
        methode,
        chemin,
        recherche: url.searchParams,
        corps:
          typeof init.body === "string" ? JSON.parse(init.body) : init.body,
        entetes: new Headers(init.headers),
      };
      appels(appel);
      const prevue = reponses[`${methode} ${chemin}`];
      if (!prevue) throw new Error(`Appel non prévu : ${methode} ${chemin}`);
      const reponse = typeof prevue === "function" ? prevue(appel) : prevue;
      if (reponse instanceof Response) return reponse;
      const statut = reponse.statut ?? 200;
      return new Response(
        statut === 204 ? null : JSON.stringify(reponse.corps ?? {}),
        { status: statut, headers: { "Content-Type": "application/json" } },
      );
    },
  );
  return appels;
}

export function rendreEcran(
  ecran: ReactNode,
  options: { url?: string; session?: Partial<Session> } = {},
): RenderResult {
  const session = sessionDeTest(options.session);
  if (options.url) allerA(options.url);
  const client = creerClientRequetes();
  client.setDefaultOptions({ queries: { retry: false } });
  return render(
    <QueryClientProvider client={client}>
      <FournisseurSession valeur={session}>
        <FournisseurAnnee
          valeur={session.current_year ? [session.current_year] : []}
        >
          {ecran}
        </FournisseurAnnee>
      </FournisseurSession>
    </QueryClientProvider>,
  );
}
