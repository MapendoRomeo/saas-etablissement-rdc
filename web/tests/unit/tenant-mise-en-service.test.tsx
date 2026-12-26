/** Assistant de mise en service et rappel de l'accueil (UX-TNT-01). */

import { screen, waitFor, within } from "@testing-library/react";
import { afterEach, describe, expect, it, vi } from "vitest";
import { ConfigurationATerminer } from "@/features/tenant/configuration-a-terminer";
import { EcranMiseEnService } from "@/features/tenant/mise-en-service";
import type { EtapeConfiguration, MiseEnService } from "@/features/tenant/types";
import { rendreEcran, simulerApi } from "../aide/ecran";

vi.mock("@/lib/navigation/pages.gen", () => ({
  PAGES_EXISTANTES: [
    "/configuration",
    "/configuration/etablissement",
    "/configuration/annees",
    "/configuration/structure",
    "/configuration/finances",
    "/scolarite/classes",
    "/administration/utilisateurs",
    "/eleves",
    "/personnel",
    "/scolarite/emploi-du-temps",
  ],
}));

const DIRECTION = [
  "tenant.settings.read",
  "tenant.settings.update",
  "academic.year.manage",
  "academic.structure.manage",
  "academic.class.read",
  "fee.read",
  "user.read",
  "student.read",
];

function etape(
  code: string,
  label: string,
  href: string,
  partiel: Partial<EtapeConfiguration> = {},
): EtapeConfiguration {
  return {
    code,
    label,
    href,
    done: false,
    count: 0,
    detail: null,
    requires: [],
    ...partiel,
  };
}

function avancement(partiel: Partial<MiseEnService> = {}): MiseEnService {
  return {
    completed: false,
    year: { id: "a-1", name: "2026-2027", status: "planned" },
    steps: [
      etape("identity", "Identité de l'établissement", "/configuration/etablissement", {
        done: true,
        count: 4,
      }),
      etape("year", "Année scolaire", "/configuration/annees", {
        count: 1,
        detail: "L'année 2026-2027 est planifiée : il reste à l'activer.",
      }),
      etape("structure", "Cycles et années d'études", "/configuration/structure", {
        done: true,
        count: 12,
      }),
      etape("classes", "Classes et cours", "/scolarite/classes", {
        requires: ["year", "structure"],
      }),
      etape("fees", "Frais scolaires", "/configuration/finances"),
    ],
    ...partiel,
  };
}

const reponse = (corps: MiseEnService) => ({ "GET /school/setup": { corps } });

afterEach(() => vi.unstubAllGlobals());

describe("assistant de mise en service", () => {
  it("montre l'avancement réel et met en avant la prochaine étape", async () => {
    simulerApi(reponse(avancement()));
    rendreEcran(<EcranMiseEnService />, {
      url: "/configuration",
      session: { permissions: DIRECTION },
    });

    const progression = await screen.findByRole("progressbar", {
      name: "Avancement de la configuration",
    });
    expect(progression).toHaveAttribute("aria-valuenow", "2");
    expect(progression).toHaveAttribute("aria-valuemax", "5");
    expect(screen.getByText("2 étapes terminées sur 5")).toBeInTheDocument();
    expect(screen.getByText("Année 2026-2027")).toBeInTheDocument();

    const etapes = within(
      screen.getByRole("list", { name: "Étapes de la configuration" }),
    ).getAllByRole("listitem");
    expect(etapes).toHaveLength(5);
    expect(etapes[0]).toHaveTextContent("Identité de l'établissement : terminée");
    expect(
      within(etapes[0]!).getByRole("link", {
        name: "Voir : Identité de l'établissement",
      }),
    ).toHaveAttribute("href", "/configuration/etablissement");
    expect(etapes[1]).toHaveTextContent("il reste à l'activer");
    expect(
      within(etapes[1]!).getByRole("link", { name: "Activer l'année" }),
    ).toHaveAttribute("href", "/configuration/annees");
    expect(etapes[2]).toHaveTextContent("12 années d'études");
    // Une étape bloquée dit ce qu'il faut finir, sans lien trompeur.
    expect(etapes[3]).toHaveTextContent("À faire après : Année scolaire.");
    expect(within(etapes[3]!).queryByRole("link")).not.toBeInTheDocument();
  });

  it("mène du personnel jusqu'à la première période ouverte", async () => {
    simulerApi(
      reponse(
        avancement({
          year: { id: "a-1", name: "2026-2027", status: "active" },
          steps: [
            etape("staff", "Personnel et enseignants", "/personnel"),
            etape("students", "Élèves et parents", "/eleves", {
              count: 3,
              detail: "3 élèves n'ont pas encore de parent enregistré.",
            }),
            etape("timetable", "Emploi du temps", "/scolarite/emploi-du-temps"),
            etape("first_period", "Première période ouverte", "/configuration/annees", {
              detail: "« 1re période » attend d'être ouverte à la saisie des notes.",
            }),
          ],
        }),
      ),
    );
    rendreEcran(<EcranMiseEnService />, {
      url: "/configuration",
      session: { permissions: [...DIRECTION, "employee.read", "timetable.read"] },
    });
    const etapes = within(
      await screen.findByRole("list", { name: "Étapes de la configuration" }),
    ).getAllByRole("listitem");
    expect(
      etapes.map((e) => {
        const lien = within(e).getByRole("link");
        return [lien.textContent, lien.getAttribute("href")];
      }),
    ).toEqual([
      ["Ajouter le personnel", "/personnel"],
      // Déjà commencée : il reste à la compléter.
      ["Compléter", "/eleves"],
      ["Préparer l'emploi du temps", "/scolarite/emploi-du-temps"],
      ["Ouvrir la période", "/configuration/annees"],
    ]);
    expect(etapes[1]).toHaveTextContent("n'ont pas encore de parent enregistré");
    expect(etapes[3]).toHaveTextContent("« 1re période » attend d'être ouverte");
  });

  it("ne dit pas ouvertes des périodes closes depuis", async () => {
    simulerApi(
      reponse(
        avancement({
          year: { id: "a-1", name: "2026-2027", status: "active" },
          steps: [
            etape("first_period", "Première période ouverte", "/configuration/annees", {
              done: true,
              count: 2,
            }),
          ],
        }),
      ),
    );
    rendreEcran(<EcranMiseEnService />, {
      url: "/configuration",
      session: { permissions: DIRECTION },
    });
    expect(await screen.findByText("2 périodes commencées")).toBeInTheDocument();
  });

  it("ne propose pas un écran réservé à un autre rôle", async () => {
    simulerApi(reponse(avancement()));
    rendreEcran(<EcranMiseEnService />, {
      url: "/configuration",
      session: { permissions: ["tenant.settings.read"] },
    });
    const etapes = within(
      await screen.findByRole("list", { name: "Étapes de la configuration" }),
    ).getAllByRole("listitem");
    expect(etapes[1]).toHaveTextContent("Réservé à un autre rôle");
    expect(within(etapes[1]!).queryByRole("link")).not.toBeInTheDocument();
  });

  it("conclut quand tout est en place", async () => {
    const donnees = avancement();
    simulerApi(
      reponse({
        ...donnees,
        completed: true,
        steps: donnees.steps.map((e) => ({ ...e, done: true })),
      }),
    );
    rendreEcran(<EcranMiseEnService />, {
      url: "/configuration",
      session: { permissions: DIRECTION },
    });
    expect(
      await screen.findByText("L'école est configurée."),
    ).toBeInTheDocument();
    expect(
      screen.getByRole("link", { name: "Inscrire les élèves" }),
    ).toHaveAttribute("href", "/eleves");
    expect(screen.queryByRole("progressbar")).not.toBeInTheDocument();
  });

  it("affiche une panne avec sa référence et permet de réessayer", async () => {
    simulerApi({
      "GET /school/setup": {
        statut: 500,
        corps: {
          code: "INTERNAL_ERROR",
          message: "Erreur interne.",
          details: [],
          request_id: "req_7",
        },
      },
    });
    rendreEcran(<EcranMiseEnService />, {
      url: "/configuration",
      session: { permissions: DIRECTION },
    });
    expect(
      await screen.findByText("L'avancement n'a pas pu être calculé."),
    ).toBeInTheDocument();
    expect(screen.getByText("req_7")).toBeInTheDocument();
    expect(
      screen.getByRole("button", { name: /réessayer/i }),
    ).toBeInTheDocument();
  });
});

describe("rappel de configuration sur l'accueil", () => {
  it("liste les étapes à traiter maintenant et mène à l'assistant", async () => {
    simulerApi(reponse(avancement()));
    rendreEcran(<ConfigurationATerminer />, {
      url: "/espace",
      session: { permissions: DIRECTION },
    });
    const region = await screen.findByRole("region", {
      name: "Configuration à terminer",
    });
    const liens = within(region).getAllByRole("link");
    expect(liens.map((lien) => lien.getAttribute("href"))).toEqual([
      "/configuration/annees",
      "/configuration/finances",
      "/configuration",
    ]);
    expect(region).toHaveTextContent("2 sur 5");
  });

  it("disparaît une fois la configuration terminée", async () => {
    const appels = simulerApi(
      reponse({ ...avancement(), completed: true }),
    );
    const { container } = rendreEcran(<ConfigurationATerminer />, {
      url: "/espace",
      session: { permissions: DIRECTION },
    });
    await waitFor(() => expect(appels).toHaveBeenCalledTimes(1));
    expect(container).toBeEmptyDOMElement();
  });

  it("n'interroge pas l'API pour un rôle sans accès aux réglages", () => {
    const appels = simulerApi(reponse(avancement()));
    const { container } = rendreEcran(<ConfigurationATerminer />, {
      url: "/espace",
      session: { permissions: ["academic.class.read"] },
    });
    expect(container).toBeEmptyDOMElement();
    expect(appels).not.toHaveBeenCalled();
  });
});
