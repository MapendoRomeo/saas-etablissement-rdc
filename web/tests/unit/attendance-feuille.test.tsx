/** Feuille d'appel : saisie au clavier, validation, conflit, correction, verrou. */

import { screen, waitFor, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { afterEach, describe, expect, it, vi } from "vitest";
import { FeuilleAppel } from "@/features/attendance/feuille-appel";
import type { Feuille, LigneFeuille } from "@/features/attendance/types";
import { rendreEcran, simulerApi, type ReponsesApi } from "../aide/ecran";

const CHEMIN = "/attendance/sessions/f-1";

const ligne = (
  rang: number,
  nom: string,
  partiel: Partial<LigneFeuille> = {},
): LigneFeuille => ({
  enrollment_id: `i-${rang}`,
  student: { id: `e-${rang}`, matricule: `ELV-${rang}`, display_name: nom },
  status: null,
  minutes_late: null,
  note: null,
  version: null,
  expected: true,
  recorded_by: null,
  recorded_at: null,
  ...partiel,
});

const feuille = (partiel: Partial<Feuille> = {}): Feuille => ({
  id: "f-1",
  class: { id: "c-1", display_name: "1re Électronique A" },
  date: "2026-10-05",
  session_type: "daily",
  half_day: null,
  slot_label: null,
  subject_name: null,
  status: "open",
  version: 1,
  taken_by: { user_id: "u-2", label: "Grâce Kalala" },
  submitted_at: null,
  locked_at: null,
  editable: true,
  lockable: false,
  records: [
    ligne(1, "Ilunga Chantal"),
    ligne(2, "Kabila Aline"),
    ligne(3, "Mbuyi Benoît"),
  ],
  ...partiel,
});

const present = { status: "present", version: 1 } as const;
const validee = (partiel: Partial<Feuille> = {}) =>
  feuille({
    status: "submitted",
    lockable: true,
    records: [
      ligne(1, "Ilunga Chantal", present),
      ligne(2, "Kabila Aline", { status: "absent", version: 1 }),
      ligne(3, "Mbuyi Benoît", { status: "late", minutes_late: 12, version: 1 }),
    ],
    ...partiel,
  });

function ouvrir(reponses: ReponsesApi) {
  const appels = simulerApi(reponses);
  rendreEcran(<FeuilleAppel id="f-1" />, {
    url: "/scolarite/presences/f-1",
    session: { permissions: ["attendance.read", "attendance.create"] },
  });
  const envois = (methode: string) =>
    appels.mock.calls.map(([appel]) => appel).filter((a) => a.methode === methode);
  return envois;
}

const statut = (nom: string) =>
  screen.findByRole("radiogroup", { name: `Présence de ${nom}` });

afterEach(() => vi.unstubAllGlobals());

describe("feuille d'appel", () => {
  it("ne présume aucun statut, puis note les exceptions au clavier", async () => {
    const user = userEvent.setup();
    ouvrir({ [`GET ${CHEMIN}`]: { corps: feuille() } });
    const premier = await statut("Ilunga Chantal");
    expect(screen.queryAllByRole("radio", { checked: true })).toHaveLength(0);
    expect(screen.getByText("0 présent · 0 absent · 3 sans statut")).toBeVisible();

    within(premier).getByRole("radio", { name: "Présent" }).focus();
    await user.keyboard("par");
    expect(within(premier).getByRole("radio", { name: "Présent" })).toBeChecked();
    expect(
      within(await statut("Kabila Aline")).getByRole("radio", { name: "Absent" }),
    ).toBeChecked();
    expect(
      within(await statut("Mbuyi Benoît")).getByRole("radio", { name: "Retard" }),
    ).toBeChecked();
    expect(screen.getByText("1 présent · 1 absent · 1 retard")).toBeVisible();
    // Les précisions ne sont demandées que pour une exception.
    expect(screen.getByLabelText("Minutes de retard de Mbuyi Benoît")).toBeVisible();
    expect(
      screen.queryByLabelText("Remarque sur Ilunga Chantal"),
    ).not.toBeInTheDocument();
  });

  it("note présents les élèves restants après confirmation, puis valide", async () => {
    const user = userEvent.setup();
    let etat = feuille();
    const envois = ouvrir({
      [`GET ${CHEMIN}`]: () => ({ corps: etat }),
      [`PUT ${CHEMIN}/records`]: () => {
        etat = validee({ status: "open", lockable: false });
        return { corps: etat };
      },
      [`POST ${CHEMIN}/submit`]: () => {
        etat = validee();
        return { corps: etat };
      },
    });
    await user.click(
      within(await statut("Kabila Aline")).getByRole("radio", { name: "Absent" }),
    );
    await user.click(screen.getByRole("button", { name: "Valider l'appel" }));
    const dialogue = await screen.findByRole("alertdialog", {
      name: "Noter 2 élèves présents ?",
    });
    expect(envois("PUT")).toHaveLength(0);
    await user.click(
      within(dialogue).getByRole("button", { name: "Noter présents et valider" }),
    );
    expect(await screen.findByText("Validé")).toBeVisible();
    expect(envois("PUT")[0]!.corps).toEqual({
      records: ["present", "absent", "present"].map((status, rang) => ({
        enrollment_id: `i-${rang + 1}`,
        status,
        minutes_late: null,
        note: null,
        version: null,
      })),
    });
    expect(envois("POST")).toHaveLength(1);
    // Validée, la feuille se consulte ; elle ne se modifie plus d'un geste.
    expect(screen.queryByRole("radio")).not.toBeInTheDocument();
    expect(screen.getAllByText("Retard de 12 min")[0]).toBeVisible();
  });

  it("annule « Tout présent » sans perdre les exceptions", async () => {
    const user = userEvent.setup();
    ouvrir({ [`GET ${CHEMIN}`]: { corps: feuille() } });
    await user.click(
      within(await statut("Kabila Aline")).getByRole("radio", { name: "Absent" }),
    );
    await user.click(screen.getByRole("button", { name: "Tout présent" }));
    expect(screen.getByText("2 présents · 1 absent")).toBeVisible();
    await user.click(
      screen.getByRole("button", { name: "Annuler « Tout présent »" }),
    );
    expect(screen.getByText("0 présent · 1 absent · 2 sans statut")).toBeVisible();
  });

  it("refuse des minutes impossibles et ramène au champ à corriger", async () => {
    const user = userEvent.setup();
    const envois = ouvrir({ [`GET ${CHEMIN}`]: { corps: feuille() } });
    await user.click(
      within(await statut("Mbuyi Benoît")).getByRole("radio", { name: "Retard" }),
    );
    const minutes = screen.getByLabelText("Minutes de retard de Mbuyi Benoît");
    await user.type(minutes, "900");
    expect(
      screen.getByText("Indiquez entre 1 et 480 minutes, ou laissez vide."),
    ).toBeVisible();
    // Sans cela, le bouton semblerait mort quand le champ est hors de l'écran.
    for (const action of ["Enregistrer", "Valider l'appel"]) {
      await user.click(screen.getByRole("button", { name: action }));
      expect(minutes).toHaveFocus();
    }
    expect(screen.queryByRole("alertdialog")).not.toBeInTheDocument();
    expect(envois("PUT")).toHaveLength(0);
  });

  it("fait trancher un conflit et garde le reste de la saisie", async () => {
    const user = userEvent.setup();
    let etat = feuille();
    let conflit = true;
    const envois = ouvrir({
      [`GET ${CHEMIN}`]: () => ({ corps: etat }),
      [`PUT ${CHEMIN}/records`]: () => {
        if (!conflit) return { corps: etat };
        conflit = false;
        etat = feuille({
          records: [
            ligne(1, "Ilunga Chantal"),
            ligne(2, "Kabila Aline", { status: "late", minutes_late: 5, version: 4 }),
            ligne(3, "Mbuyi Benoît"),
          ],
        });
        return {
          statut: 409,
          corps: {
            code: "VERSION_CONFLICT",
            message: "Cet élément a été modifié entre-temps.",
            details: [],
            data: {
              conflicts: [
                {
                  enrollment_id: "i-2",
                  status: "late",
                  minutes_late: 5,
                  note: null,
                  version: 4,
                  updated_by: { user_id: "u-3", label: "Henri Ngoy" },
                  updated_at: "2026-10-05T07:10:00Z",
                },
              ],
            },
          },
        };
      },
    });
    for (const nom of ["Ilunga Chantal", "Kabila Aline"]) {
      await user.click(
        within(await statut(nom)).getByRole("radio", { name: "Absent" }),
      );
    }
    await user.click(screen.getByRole("button", { name: "Enregistrer" }));
    const alerte = await screen.findByRole("alert");
    expect(alerte).toHaveTextContent(
      "Kabila Aline : Retard de 5 min, par Henri Ngoy",
    );
    await user.click(
      within(alerte).getByRole("button", { name: "Garder ma saisie « Absent »" }),
    );
    expect(screen.queryByRole("alert")).not.toBeInTheDocument();
    await user.click(screen.getByRole("button", { name: "Enregistrer" }));
    await waitFor(() => expect(envois("PUT")).toHaveLength(2));
    const { records } = envois("PUT")[1]!.corps as {
      records: { enrollment_id: string; status: string; version: number | null }[];
    };
    expect(
      records.map(({ enrollment_id, status, version }) => [
        enrollment_id,
        status,
        version,
      ]),
    ).toEqual([
      ["i-1", "absent", null],
      ["i-2", "absent", 4],
    ]);
  });

  it("exige un motif pour corriger un appel validé", async () => {
    const user = userEvent.setup();
    const envois = ouvrir({
      [`GET ${CHEMIN}`]: { corps: validee() },
      [`PUT ${CHEMIN}/records`]: { corps: validee() },
    });
    await user.click(await screen.findByRole("button", { name: "Corriger" }));
    await user.click(
      within(await statut("Kabila Aline")).getByRole("radio", { name: "Présent" }),
    );
    await user.click(
      screen.getByRole("button", { name: "Enregistrer la correction" }),
    );
    const panneau = await screen.findByRole("dialog", {
      name: "Motif de la correction",
    });
    const envoyer = within(panneau).getByRole("button", {
      name: "Enregistrer la correction",
    });
    await user.click(envoyer);
    expect(within(panneau).getByLabelText("Motif")).toHaveAccessibleDescription(
      "Indiquez le motif de la correction.",
    );
    expect(envois("PUT")).toHaveLength(0);
    await user.type(within(panneau).getByLabelText("Motif"), "Arrivée après l'appel");
    await user.click(envoyer);
    await waitFor(() =>
      expect(screen.queryByRole("dialog")).not.toBeInTheDocument(),
    );
    expect(envois("PUT")[0]!.corps).toEqual({
      records: [
        {
          enrollment_id: "i-2",
          status: "present",
          minutes_late: null,
          note: null,
          version: 1,
        },
      ],
      reason: "Arrivée après l'appel",
    });
  });

  it("verrouille après confirmation et ne propose plus aucune correction", async () => {
    const user = userEvent.setup();
    let etat = validee();
    const envois = ouvrir({
      [`GET ${CHEMIN}`]: () => ({ corps: etat }),
      [`POST ${CHEMIN}/lock`]: () => {
        etat = validee({ status: "locked", editable: false, lockable: false });
        return { corps: etat };
      },
    });
    await user.click(
      await screen.findByRole("button", {
        name: "Autres actions sur cette feuille",
      }),
    );
    await user.click(
      await screen.findByRole("menuitem", { name: "Verrouiller la feuille" }),
    );
    await user.click(
      within(await screen.findByRole("alertdialog")).getByRole("button", {
        name: "Verrouiller la feuille",
      }),
    );
    expect(await screen.findByText("Verrouillé")).toBeVisible();
    expect(envois("POST")).toHaveLength(1);
    expect(
      screen.queryByRole("button", { name: "Corriger" }),
    ).not.toBeInTheDocument();
  });

  it("explique une feuille hors d'atteinte sans proposer de réessayer", async () => {
    ouvrir({
      [`GET ${CHEMIN}`]: {
        statut: 404,
        corps: {
          code: "NOT_FOUND",
          message: "Cette feuille d'appel est introuvable.",
          details: [],
          request_id: "req_7",
        },
      },
    });
    expect(
      await screen.findByText("Cette feuille d'appel est introuvable."),
    ).toBeVisible();
    expect(
      screen.queryByRole("button", { name: "Réessayer" }),
    ).not.toBeInTheDocument();
  });
});
