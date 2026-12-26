/** Pièce d'un justificatif, côté école ; dépôt et suivi par un parent. */

import { act, screen, waitFor, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import { EcranPresences } from "@/features/attendance/ecran-presences";
import type { Justificatif } from "@/features/attendance/types";
import { DossierEnfant } from "@/features/famille/dossier-enfant";
import type { Enfant } from "@/features/famille/types";
import type { Session } from "@/lib/session/types";
import { rendreEcran, simulerApi, type ReponsesApi } from "../aide/ecran";
import { FauxEnvoi, documentRecu, enAnalyse } from "./documents-jeu";
import { ALINE, ASSIDUITE, enfants } from "./famille-jeu";

beforeEach(() => {
  FauxEnvoi.envois = [];
  vi.stubGlobal("XMLHttpRequest", FauxEnvoi);
});
afterEach(() => vi.unstubAllGlobals());

const ligne = (partiel: Partial<Justificatif> = {}): Justificatif => ({
  id: "j-1",
  enrollment_id: "i-1",
  student: { id: "e-aline", matricule: "ELV-1", display_name: "Kabila Aline" },
  class: { id: "c-1", display_name: "1re Électronique A" },
  start_date: "2026-10-05",
  end_date: "2026-10-06",
  reason: "Paludisme",
  document_id: null,
  document_name: null,
  status: "pending",
  submitted_by: { user_id: "u-1", label: "Irène Kabila" },
  created_at: "2026-10-07T08:00:00Z",
  reviewed_by: null,
  reviewed_at: null,
  review_note: null,
  unjustified_count: 2,
  ...partiel,
});
const page = (items: Justificatif[], documents_available = true) => ({
  corps: { items, page: 1, page_size: 25, total: items.length, documents_available },
});
const AVEC_PIECE = ligne({ document_id: "d-9", document_name: "certificat.pdf" });
const envoiDePiece: ReponsesApi = {
  "POST /attendance/justifications/j-1/document": {
    statut: 201,
    corps: {
      document: { id: "d-9", original_filename: "certificat.pdf" },
      upload: {
        method: "PUT",
        url: "http://stockage.test/depot/d-9",
        headers: { "Content-Type": "application/pdf" },
        expires_in: 900,
      },
    },
  },
  "POST /attendance/justifications/j-1/document/d-9/complete": {
    corps: AVEC_PIECE,
  },
};
const CERTIFICAT = new File(["%PDF-1.7"], "certificat.pdf", {
  type: "application/pdf",
});
const chemins = (appels: ReturnType<typeof simulerApi>) =>
  appels.mock.calls
    .map(([{ methode, chemin }]) => `${methode} ${chemin}`)
    .filter((appel) => appel.startsWith("POST"));

/** Le stockage répond ; le fichier est bien parti à l'adresse réservée. */
async function stockageRepond(statut: number) {
  await waitFor(() => expect(FauxEnvoi.envois).toHaveLength(1));
  const [envoi] = FauxEnvoi.envois;
  expect([envoi!.methode, envoi!.url]).toEqual([
    "PUT",
    "http://stockage.test/depot/d-9",
  ]);
  await act(async () => {
    envoi!.status = statut;
    if (statut) envoi!.onload?.();
    else envoi!.onerror?.();
  });
}

describe("justificatifs de l'école", () => {
  function ouvrir(reponses: ReponsesApi, permissions: string[] = []) {
    const appels = simulerApi(reponses);
    rendreEcran(<EcranPresences />, {
      url: "/scolarite/presences?onglet=justificatifs",
      session: {
        permissions: ["attendance.read", "attendance.justify", ...permissions],
      },
    });
    return appels;
  }
  const traiter = async (user: ReturnType<typeof userEvent.setup>) => {
    const [bouton] = await screen.findAllByRole("button", {
      name: "Traiter le justificatif de Kabila Aline",
    });
    await user.click(bouton!);
    return screen.findByRole("dialog", { name: "Kabila Aline" });
  };

  it("joint le certificat remis au bureau, depuis la demande", async () => {
    const user = userEvent.setup();
    const appels = ouvrir({
      "GET /attendance/justifications": page([ligne()]),
      ...envoiDePiece,
    });
    const panneau = await traiter(user);
    await user.upload(
      within(panneau).getByLabelText("Joindre une pièce"),
      CERTIFICAT,
    );
    await stockageRepond(200);
    expect(await within(panneau).findByText("certificat.pdf")).toBeVisible();
    // Une pièce est une preuve : elle ne se remplace pas.
    expect(within(panneau).queryByLabelText("Joindre une pièce")).toBeNull();
    expect(chemins(appels)).toEqual(Object.keys(envoiDePiece));
  });

  it("ouvre la pièce reçue, une fois passée à l'antivirus", async () => {
    const user = userEvent.setup();
    let analyse = false;
    ouvrir(
      {
        "GET /attendance/justifications": page([AVEC_PIECE]),
        "GET /documents/d-9": () => ({
          corps: (analyse ? documentRecu : enAnalyse)({
            id: "d-9",
            title: "Justificatif d'absence",
            access_level: "restricted",
          }),
        }),
        "GET /documents/d-9/download": {
          statut: 503,
          corps: { code: "STORAGE_UNAVAILABLE", message: "Stockage fermé.", details: [] },
        },
      },
      ["document.read"],
    );
    const panneau = await traiter(user);
    const lire = within(panneau).getByRole("button", { name: "Ouvrir la pièce" });
    await user.click(lire);
    expect(
      await within(panneau).findByText("Analyse antivirus en cours."),
    ).toBeVisible();
    analyse = true;
    await user.click(lire);
    expect(
      await screen.findByRole("dialog", { name: "Justificatif d'absence" }),
    ).toBeVisible();
  });

  it("ne propose pas de joindre ce que l'école ne peut pas recevoir", async () => {
    const user = userEvent.setup();
    ouvrir({ "GET /attendance/justifications": page([ligne()], false) });
    const panneau = await traiter(user);
    expect(within(panneau).getByText("Aucune")).toBeVisible();
    expect(within(panneau).queryByLabelText("Joindre une pièce")).toBeNull();
  });
});

describe("justificatifs d'un parent", () => {
  const PARENT: Partial<Session> = { permissions: ["attendance.read"] };
  function ouvrir(reponses: ReponsesApi, enfant: Enfant = ALINE) {
    const appels = simulerApi({
      "GET /family/children": enfants(enfant),
      "GET /family/children/e-aline/attendance": { corps: ASSIDUITE },
      ...reponses,
    });
    rendreEcran(<DossierEnfant eleveId="e-aline" />, {
      url: "/famille/e-aline?onglet=absences",
      session: PARENT,
    });
    return appels;
  }
  async function remplir(user: ReturnType<typeof userEvent.setup>) {
    await user.click(
      await screen.findByRole("button", { name: "Justifier une absence" }),
    );
    const feuille = await screen.findByRole("dialog", {
      name: "Justifier une absence",
    });
    await user.type(within(feuille).getByLabelText("Motif"), "Paludisme");
    await user.upload(
      within(feuille).getByLabelText("Choisir un fichier"),
      CERTIFICAT,
    );
    await user.click(
      within(feuille).getByRole("button", { name: "Envoyer à l'école" }),
    );
  }

  it("envoie motif, dates et certificat, puis montre l'attente", async () => {
    const user = userEvent.setup();
    let depose = false;
    const appels = ouvrir({
      "GET /attendance/justifications": () => page(depose ? [AVEC_PIECE] : []),
      "POST /attendance/justifications": () => {
        depose = true;
        return { statut: 201, corps: ligne() };
      },
      ...envoiDePiece,
    });
    expect(await screen.findByText(/Envoyez à l'école le motif/)).toBeVisible();
    await remplir(user);
    await stockageRepond(200);
    const suivi = await screen.findByRole("list", { name: "Justificatifs envoyés" });
    expect(suivi).toHaveTextContent("Paludisme · certificat.pdf");
    expect(suivi).toHaveTextContent("En attente");
    const [demande] = appels.mock.calls
      .map(([appel]) => appel)
      .filter(({ methode }) => methode === "POST");
    // Le jour proposé est celui de la dernière absence à justifier.
    const absence = ASSIDUITE.records.find(({ status }) => status === "absent")!;
    expect(demande!.corps).toEqual({
      student_id: "e-aline",
      start_date: absence.date,
      end_date: absence.date,
      reason: "Paludisme",
    });
    // Rien ne renvoie plus vers le bureau de l'école.
    expect(screen.queryByText(/adressez-vous à l'école/)).toBeNull();
  });

  it("garde la demande quand la pièce se perd, et la laisse joindre ensuite", async () => {
    const user = userEvent.setup();
    let depose = false;
    ouvrir({
      "GET /attendance/justifications": () => page(depose ? [ligne()] : []),
      "POST /attendance/justifications": () => {
        depose = true;
        return { statut: 201, corps: ligne() };
      },
      ...envoiDePiece,
    });
    await remplir(user);
    await stockageRepond(0);
    await waitFor(() =>
      expect(screen.queryByRole("dialog")).not.toBeInTheDocument(),
    );
    const suivi = await screen.findByRole("list", { name: "Justificatifs envoyés" });
    expect(within(suivi).getByLabelText("Joindre une pièce")).toBeInTheDocument();
  });

  it("montre le refus et la réponse de l'école", async () => {
    const refuse = page([
      ligne({
        status: "rejected",
        submitted_by: null,
        review_note: "Joignez le certificat du médecin.",
      }),
    ]);
    ouvrir({
      "GET /attendance/justifications": { corps: { ...refuse.corps, total: 60 } },
    });
    const suivi = await screen.findByRole("list", { name: "Justificatifs envoyés" });
    expect(suivi).toHaveTextContent("Du 5 octobre 2026 au 6 octobre 2026");
    expect(suivi).toHaveTextContent("Refusé");
    // Une liste coupée le dit.
    expect(screen.getByText("Les 1 plus récents, sur 60.")).toBeInTheDocument();
    expect(suivi).toHaveTextContent(
      "Réponse de l'école : Joignez le certificat du médecin.",
    );
    expect(within(suivi).queryByLabelText("Joindre une pièce")).toBeNull();
  });

  it("ne propose rien pour un enfant qui n'a plus de classe", async () => {
    ouvrir({}, { ...ALINE, class: null });
    expect(await screen.findByText(/adressez-vous à l'école/)).toBeVisible();
    expect(
      screen.queryByRole("button", { name: "Justifier une absence" }),
    ).toBeNull();
  });

  it("laisse l'élève suivre, sans déposer pour lui-même", async () => {
    ouvrir(
      { "GET /attendance/justifications": page([]) },
      { ...ALINE, relationship_type: "self" },
    );
    expect(
      await screen.findByText(/Un parent peut envoyer un justificatif/),
    ).toBeVisible();
    expect(
      screen.queryByRole("button", { name: "Justifier une absence" }),
    ).toBeNull();
  });
});
