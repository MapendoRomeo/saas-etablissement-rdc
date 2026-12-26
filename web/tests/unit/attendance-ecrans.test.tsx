/** Journée d'appels, assiduité et justificatifs. */

import { screen, waitFor, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { afterEach, describe, expect, it, vi } from "vitest";
import { AssiduiteEleve } from "@/features/attendance/assiduite";
import { EcranPresences } from "@/features/attendance/ecran-presences";
import { decaler, plage, resumer } from "@/features/attendance/libelles";
import type {
  ClasseDuJour,
  Justificatif,
  ResumeFeuille,
} from "@/features/attendance/types";
import { routeur } from "../aide/navigation";
import { rendreEcran, simulerApi, type ReponsesApi } from "../aide/ecran";

const resume = (partiel: Partial<ResumeFeuille> = {}): ResumeFeuille => ({
  id: "f-1",
  status: "submitted",
  session_type: "daily",
  half_day: null,
  slot_label: null,
  start_time: null,
  subject_name: null,
  present: 26,
  absent: 2,
  justified: 1,
  late: 0,
  submitted_at: "2026-10-05T07:00:00Z",
  ...partiel,
});

const classe = (
  id: string,
  nom: string,
  session: ResumeFeuille | null,
  partiel: Partial<ClasseDuJour> = {},
): ClasseDuJour => ({
  class: { id, display_name: nom },
  student_count: 28,
  can_record: true,
  session,
  sessions: session ? [session] : [],
  ...partiel,
});

const JOURNEE = {
  date: "2026-10-05",
  today: "2026-10-05",
  classes: [
    classe("c-1", "1re Électronique A", null),
    classe("c-2", "2e Électronique A", resume({ id: "f-2", status: "open", present: 20, absent: 0, justified: 0 })),
    classe("c-3", "3e Électronique A", resume({ id: "f-3" })),
  ],
};

function afficher(
  reponses: ReponsesApi,
  options: { url?: string; permissions?: string[] } = {},
) {
  const appels = simulerApi(reponses);
  rendreEcran(<EcranPresences />, {
    url: options.url ?? "/scolarite/presences",
    session: {
      permissions: options.permissions ?? ["attendance.read", "attendance.create"],
    },
  });
  return (methode: string) =>
    appels.mock.calls.map(([appel]) => appel).filter((a) => a.methode === methode);
}

afterEach(() => vi.unstubAllGlobals());

describe("appels du jour", () => {
  it("met en tête les classes à appeler et ouvre la feuille d'un geste", async () => {
    const user = userEvent.setup();
    const envois = afficher({
      "GET /attendance/today": { corps: JOURNEE },
      "POST /attendance/sessions": { statut: 201, corps: { id: "f-9" } },
    });
    const titres = (await screen.findAllByRole("heading", { level: 2 })).map(
      (titre) => titre.textContent,
    );
    expect(titres).toEqual(["À faire", "En cours", "Validés"]);
    expect(
      screen.getByText("lundi 5 octobre 2026 · 1 appel validé sur 3"),
    ).toBeVisible();
    expect(screen.getByText("8 sans statut")).toBeVisible();
    expect(
      screen.getByText("26 présents · 2 absents, dont 1 justifié"),
    ).toBeVisible();
    expect(screen.getByRole("link", { name: "3e Électronique A" })).toHaveAttribute(
      "href",
      "/scolarite/presences/f-3",
    );

    await user.click(
      screen.getByRole("button", { name: "Faire l'appel de 1re Électronique A" }),
    );
    await waitFor(() =>
      expect(routeur.push).toHaveBeenCalledWith("/scolarite/presences/f-9"),
    );
    expect(envois("POST")[0]!.corps).toEqual({
      class_id: "c-1",
      date: "2026-10-05",
      session_type: "daily",
    });
    // La liste ne bouge pas pendant l'ouverture : un second appui ne doit pas
    // tomber sur le bouton d'une autre classe.
    expect(envois("GET")).toHaveLength(1);
  });

  it("change de jour et de moment dans l'URL, sans aller dans le futur", async () => {
    const user = userEvent.setup();
    const envois = afficher({
      "GET /attendance/today": ({ recherche }) => ({
        corps: { ...JOURNEE, date: recherche.get("date") ?? JOURNEE.date },
      }),
    });
    await screen.findByText(/lundi 5 octobre 2026/);
    expect(screen.getByRole("button", { name: "Jour suivant" })).toBeDisabled();
    await user.click(screen.getByRole("button", { name: "Jour précédent" }));
    await waitFor(() => expect(window.location.search).toBe("?date=2026-10-04"));
    expect(envois("GET").at(-1)!.recherche.get("date")).toBe("2026-10-04");
    await user.click(await screen.findByRole("button", { name: "Aujourd'hui" }));
    await waitFor(() => expect(window.location.search).toBe(""));

    await user.click(screen.getByRole("radio", { name: "Matin" }));
    // Aucune feuille du matin : les trois classes sont à appeler.
    expect(
      await screen.findAllByRole("button", { name: /^Faire l'appel de/ }),
    ).toHaveLength(3);
  });

  it("n'offre pas l'appel à qui ne fait que consulter", async () => {
    afficher(
      {
        "GET /attendance/today": {
          corps: {
            ...JOURNEE,
            classes: [classe("c-1", "1re Électronique A", null, { can_record: false })],
          },
        },
      },
      { permissions: ["attendance.read"] },
    );
    expect(await screen.findByText("1re Électronique A")).toBeVisible();
    expect(
      screen.queryByRole("button", { name: /Faire l'appel/ }),
    ).not.toBeInTheDocument();
    expect(
      screen.queryByRole("tab", { name: "Justificatifs" }),
    ).not.toBeInTheDocument();
  });

  it("met à part les classes sans élève, sans les compter", async () => {
    afficher({
      "GET /attendance/today": {
        corps: {
          ...JOURNEE,
          classes: [
            ...JOURNEE.classes,
            classe("c-4", "1re primaire B", null, { student_count: 0 }),
          ],
        },
      },
    });
    expect(
      await screen.findByText("lundi 5 octobre 2026 · 1 appel validé sur 3"),
    ).toBeVisible();
    expect(
      screen.getByText("Aucun élève inscrit à cette date : 1re primaire B."),
    ).toBeVisible();
    expect(
      screen.getAllByRole("button", { name: /^Faire l'appel de/ }),
    ).toHaveLength(1);
  });

  it("explique une journée sans classe", async () => {
    afficher({ "GET /attendance/today": { corps: { ...JOURNEE, classes: [] } } });
    expect(await screen.findByText("Aucune classe à appeler.")).toBeVisible();
  });
});

const bilan = {
  present: 7,
  absent: 1,
  justified: 1,
  late: 1,
  total: 10,
  absent_lessons: 0,
  justified_lessons: 0,
};

describe("assiduité", () => {
  it("donne le taux de chaque élève et mène à son détail", async () => {
    afficher(
      {
        "GET /academics/classes": {
          corps: { items: [{ id: "c-1", display_name: "1re Électronique A" }] },
        },
        "GET /attendance/classes/c-1/summary": {
          corps: {
            class: { id: "c-1", display_name: "1re Électronique A" },
            from: "2026-09-07",
            to: "2027-07-02",
            session_count: 10,
            summary: { ...bilan, rate: "80.00" },
            items: [
              {
                enrollment_id: "i-1",
                student: { id: "e-1", matricule: "ELV-1", display_name: "Kabila Aline" },
                summary: { ...bilan, rate: "80.00" },
              },
              {
                enrollment_id: "i-2",
                student: { id: "e-2", matricule: "ELV-2", display_name: "Mbuyi Benoît" },
                summary: { present: 0, absent: 0, justified: 0, late: 0, total: 0, rate: null },
              },
            ],
          },
        },
        "GET /attendance/sessions": {
          corps: { items: [], page: 1, page_size: 25, total: 0 },
        },
      },
      { url: "/scolarite/presences?onglet=assiduite" },
    );
    const tableau = await screen.findByRole("table", {
      name: "Assiduité des élèves de 1re Électronique A",
    });
    const [, aline, benoit] = within(tableau).getAllByRole("row");
    expect(aline).toHaveTextContent("80 %");
    expect(within(aline!).getByRole("link", { name: "Kabila Aline" })).toHaveAttribute(
      "href",
      "/scolarite/presences/eleves/e-1",
    );
    // Sans appel validé, le taux est inconnu : ni 0 % ni 100 %.
    expect(benoit).toHaveTextContent("—");
    expect(
      await screen.findByText("Aucun appel n'a été fait sur cette période."),
    ).toBeVisible();
  });

  it("liste les appels d'un élève et filtre par statut", async () => {
    const user = userEvent.setup();
    const appels = simulerApi({
      "GET /attendance/students/e-1/history": {
        corps: {
          student: { id: "e-1", matricule: "ELV-1", display_name: "Kabila Aline" },
          from: "2026-09-07",
          to: "2027-07-02",
          summary: { ...bilan, rate: "80.00" },
          records: [
            {
              session_id: "f-1",
              date: "2026-10-05",
              session_type: "half_day",
              half_day: "morning",
              slot_label: null,
              start_time: null,
              subject_name: null,
              class: { id: "c-1", display_name: "1re Électronique A" },
              status: "late",
              minutes_late: 12,
              note: "Pluie",
              counted: true,
            },
            {
              session_id: "f-2",
              date: "2026-10-05",
              session_type: "course",
              half_day: null,
              slot_label: "2e heure",
              start_time: "08:20",
              subject_name: "Mathématiques",
              class: { id: "c-1", display_name: "1re Électronique A" },
              status: "absent",
              minutes_late: null,
              note: null,
              counted: false,
            },
          ],
        },
      },
    });
    rendreEcran(<AssiduiteEleve id="e-1" />, {
      url: "/scolarite/presences/eleves/e-1",
    });
    expect(
      await screen.findByRole("heading", { level: 1, name: "Kabila Aline" }),
    ).toBeVisible();
    const tableau = screen.getByRole("table");
    expect(within(tableau).getByText("Retard de 12 min")).toBeVisible();
    expect(within(tableau).getByText("Matin")).toBeVisible();
    // Un cours du même jour se lit avec son heure, sans s'ajouter au total.
    const [, , ligneDuCours] = within(tableau).getAllByRole("row");
    expect(ligneDuCours).toHaveTextContent(
      "Mathématiques, 2e heure, 08:20 · hors total",
    );
    expect(screen.getByText(/Une journée ne se compte qu'une fois/)).toBeVisible();
    await user.click(screen.getByRole("combobox", { name: "Statut" }));
    await user.click(await screen.findByRole("option", { name: "Absent" }));
    await waitFor(() =>
      expect(appels.mock.calls.at(-1)![0].recherche.get("status")).toBe("absent"),
    );
  });

  it("garde les dates à corriger quand la période est à l'envers", async () => {
    const appels = simulerApi({
      "GET /attendance/students/e-1/history": ({ recherche }) =>
        recherche.get("from")
          ? { statut: 422, corps: { code: "VALIDATION_ERROR" } }
          : {
              corps: {
                student: { id: "e-1", matricule: "ELV-1", display_name: "Kabila Aline" },
                from: "2026-09-07",
                to: "2027-07-02",
                summary: { ...bilan, rate: "80.00" },
                records: [],
              },
            },
    });
    rendreEcran(<AssiduiteEleve id="e-1" />, {
      url: "/scolarite/presences/eleves/e-1?from=2026-12-10&to=2026-12-01",
    });
    const fin = await screen.findByLabelText("Au");
    expect(fin).toHaveValue("2026-12-01");
    expect(fin).toBeInvalid();
    expect(
      screen.getByText("La fin ne peut pas précéder le début."),
    ).toBeVisible();
    expect(appels).toHaveBeenCalledTimes(1);
  });
});

const JUSTIFICATIF: Justificatif = {
  id: "j-1",
  enrollment_id: "i-1",
  student: { id: "e-1", matricule: "ELV-1", display_name: "Kabila Aline" },
  class: { id: "c-1", display_name: "1re Électronique A" },
  start_date: "2026-10-05",
  end_date: "2026-10-06",
  reason: "Certificat remis par la famille",
  document_id: null,
  document_name: null,
  status: "pending",
  submitted_by: { user_id: "u-1", label: "Jean Mukendi" },
  created_at: "2026-10-07T08:00:00Z",
  reviewed_by: null,
  reviewed_at: null,
  review_note: null,
  unjustified_count: 2,
};

describe("justificatifs", () => {
  const permissions = ["attendance.read", "attendance.justify"];
  const url = "/scolarite/presences?onglet=justificatifs";
  const liste = {
    "GET /attendance/justifications": {
      corps: { items: [JUSTIFICATIF], page: 1, page_size: 25, total: 1 },
    },
  };

  it("exige une explication pour refuser, puis accepte", async () => {
    const user = userEvent.setup();
    const envois = afficher(
      {
        ...liste,
        "POST /attendance/justifications/j-1/review": {
          corps: { ...JUSTIFICATIF, status: "accepted", justified_records: 2, locked_records: 0 },
        },
      },
      { url, permissions },
    );
    const [traiter] = await screen.findAllByRole("button", {
      name: "Traiter le justificatif de Kabila Aline",
    });
    await user.click(traiter!);
    const panneau = await screen.findByRole("dialog", { name: "Kabila Aline" });
    expect(panneau).toHaveTextContent("2 jours d'absence seront justifiés");
    await user.click(within(panneau).getByRole("button", { name: "Refuser" }));
    expect(
      within(panneau).getByText("Indiquez pourquoi le justificatif est refusé."),
    ).toBeVisible();
    expect(envois("POST")).toHaveLength(0);
    await user.click(
      within(panneau).getByRole("button", { name: "Accepter le justificatif" }),
    );
    await waitFor(() =>
      expect(screen.queryByRole("dialog")).not.toBeInTheDocument(),
    );
    expect(envois("POST")[0]!.corps).toEqual({ status: "accepted", note: null });
  });

  it("enregistre une demande et rattache le refus de l'API", async () => {
    const user = userEvent.setup();
    const envois = afficher(
      {
        "GET /attendance/justifications": {
          corps: { items: [], page: 1, page_size: 25, total: 0 },
        },
        "GET /students": {
          corps: { items: [JUSTIFICATIF.student], page: 1, page_size: 20, total: 1 },
        },
        "POST /attendance/justifications": {
          statut: 409,
          corps: {
            code: "JUSTIFICATION_OVERLAP",
            message: "Un justificatif couvre déjà une partie de ces dates pour cet élève.",
            details: [],
          },
        },
      },
      { url, permissions },
    );
    await user.click(
      await screen.findByRole("button", { name: "Enregistrer un justificatif" }),
    );
    const panneau = await screen.findByRole("dialog");
    await user.click(within(panneau).getByLabelText("Élève"));
    await user.click(await screen.findByRole("option", { name: /Kabila Aline/ }));
    await user.type(within(panneau).getByLabelText("Premier jour"), "2026-10-05");
    await user.type(within(panneau).getByLabelText("Dernier jour"), "2026-10-06");
    await user.type(within(panneau).getByLabelText("Motif"), "Certificat médical");
    await user.click(
      within(panneau).getByRole("button", { name: "Enregistrer le justificatif" }),
    );
    expect(
      await within(panneau).findByText(/Un justificatif couvre déjà/),
    ).toBeVisible();
    expect(envois("POST")[0]!.corps).toEqual({
      student_id: "e-1",
      start_date: "2026-10-05",
      end_date: "2026-10-06",
      reason: "Certificat médical",
    });
  });
});

describe("libellés", () => {
  it("résume un appel sans compter deux fois les justifiés", () => {
    expect(resumer({ present: 1, absent: 0, justified: 0, late: 0 })).toBe(
      "1 présent · 0 absent",
    );
    expect(resumer({ present: 24, absent: 2, justified: 1, late: 1 }, 3)).toBe(
      "24 présents · 2 absents, dont 1 justifié · 1 retard · 3 sans statut",
    );
  });

  it("décale une date par-dessus un changement de mois", () => {
    expect(decaler("2026-11-01", -1)).toBe("2026-10-31");
    expect(decaler("2026-12-31", 1)).toBe("2027-01-01");
  });

  it("écrit une période d'un jour sans la répéter", () => {
    expect(plage("2026-10-05", "2026-10-05")).toBe("05/10/2026");
    expect(plage("2026-10-05", "2026-10-07")).toBe("du 05/10/2026 au 07/10/2026");
  });
});
