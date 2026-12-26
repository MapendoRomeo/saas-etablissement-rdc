/** Horaires de la semaine et salles (US-09-01). */

import { screen, waitFor, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { afterEach, describe, expect, it, vi } from "vitest";
import { EcranSalles } from "@/features/timetable/ecran-salles";
import type {
  Creneau,
  ListeCreneaux,
  ListeSalles,
} from "@/features/timetable/types";
import { rendreEcran, simulerApi } from "../aide/ecran";

const GESTION = { permissions: ["academic.timetable_slot.manage", "timetable.read"] };

const creneau = (jour: number, debut: string, fin: string, label: string): Creneau => ({
  id: `${jour}-${debut}`,
  education_level_id: null,
  day_of_week: jour,
  start_time: debut,
  end_time: fin,
  label,
  sequence: 1,
  active: true,
  version: 1,
  used: false,
});

const niveaux: ListeCreneaux["levels"] = [
  { id: "n-p", code: "primaire", name: "Primaire", has_own_schedule: false },
];
const vide: ListeCreneaux = { items: [], levels: niveaux };
const lundi: ListeCreneaux = {
  items: [
    creneau(1, "08:00", "08:50", "1re heure"),
    creneau(1, "08:50", "09:40", "2e heure"),
  ],
  levels: niveaux,
};

/** Règle des heures prévues : l'école n'a encore rien choisi. */
const REGLE = {
  "GET /timetable/settings": { corps: { hours_policy: "warn", version: 0 } },
};

afterEach(() => vi.unstubAllGlobals());

describe("horaires", () => {
  it("compose une journée type et l'applique aux jours choisis", async () => {
    const user = userEvent.setup();
    const appels = simulerApi({
      ...REGLE,
      "GET /timetable/slots": { corps: vide },
      "PUT /timetable/slots/day": { corps: lundi },
      "POST /timetable/slots/duplicate": { corps: lundi },
    });
    rendreEcran(<EcranSalles />, { url: "/configuration/salles", session: GESTION });
    await user.click(
      await screen.findByRole("button", { name: "Composer une journée" }),
    );
    const dialogue = await screen.findByRole("dialog", {
      name: "Composer une journée",
    });
    const apercu = within(dialogue).getByRole("list", {
      name: "Aperçu de la journée",
    });
    expect(within(apercu).getAllByRole("listitem")).toHaveLength(6);
    expect(apercu).toHaveTextContent("4e heure 10:20 – 11:10");
    await user.click(within(dialogue).getByRole("checkbox", { name: "Vendredi" }));
    await user.click(
      within(dialogue).getByRole("button", { name: "Enregistrer les horaires" }),
    );
    await waitFor(() =>
      expect(screen.queryByRole("dialog")).not.toBeInTheDocument(),
    );
    const envois = appels.mock.calls
      .map(([appel]) => appel)
      .filter((appel) => appel.methode !== "GET");
    expect(envois[0]).toMatchObject({
      chemin: "/timetable/slots/day",
      corps: { education_level_id: null, day_of_week: 1, replace: false },
    });
    expect(envois[1]).toMatchObject({
      chemin: "/timetable/slots/duplicate",
      corps: { day_of_week: 1, target_days: [2, 3, 4] },
    });
  });

  it("demande confirmation avant de remplacer les créneaux d'un autre jour", async () => {
    const user = userEvent.setup();
    const appels = simulerApi({
      ...REGLE,
      "GET /timetable/slots": { corps: lundi },
      "POST /timetable/slots/duplicate": ({ corps }) =>
        (corps as { replace: boolean }).replace
          ? { corps: lundi }
          : {
              statut: 409,
              corps: {
                code: "DAY_NOT_EMPTY",
                message: "D'autres créneaux existent déjà : mercredi.",
                details: [],
                data: { days: [3] },
              },
            },
    });
    rendreEcran(<EcranSalles />, { url: "/configuration/salles", session: GESTION });
    await user.click(
      await screen.findByRole("button", { name: "Recopier une journée" }),
    );
    const dialogue = await screen.findByRole("dialog");
    // Le jour recopié n'est pas proposé comme destination.
    expect(
      within(dialogue).queryByRole("checkbox", { name: "Lundi" }),
    ).not.toBeInTheDocument();
    await user.click(within(dialogue).getByRole("checkbox", { name: "Mercredi" }));
    const envoyer = () =>
      user.click(
        within(dialogue).getByRole("button", { name: "Recopier la journée" }),
      );
    await envoyer();
    await user.click(
      await within(dialogue).findByRole("checkbox", {
        name: "Remplacer les créneaux libres de ces jours",
      }),
    );
    await envoyer();
    await waitFor(() =>
      expect(screen.queryByRole("dialog")).not.toBeInTheDocument(),
    );
    expect(
      appels.mock.calls.filter(([appel]) => appel.methode === "POST"),
    ).toHaveLength(2);
  });

  it("modifie un créneau depuis la grille et refuse une fin avant le début", async () => {
    const user = userEvent.setup();
    const appels = simulerApi({
      ...REGLE,
      "GET /timetable/slots": { corps: lundi },
      "PUT /timetable/slots/1-08:00": { corps: lundi.items[0] },
    });
    rendreEcran(<EcranSalles />, { url: "/configuration/salles", session: GESTION });
    const grille = await screen.findByRole("grid", { name: "Horaire commun" });
    await user.click(
      within(grille).getByRole("button", {
        name: "Lundi, 08:00 – 08:50 : 1re heure",
      }),
    );
    const feuille = await screen.findByRole("dialog", {
      name: "Modifier le créneau",
    });
    const fin = within(feuille).getByLabelText("Fin");
    await user.clear(fin);
    await user.type(fin, "07:30");
    const enregistrer = within(feuille).getByRole("button", {
      name: "Enregistrer le créneau",
    });
    await user.click(enregistrer);
    expect(await within(feuille).findAllByText("La fin doit suivre le début.")).not
      .toHaveLength(0);
    await user.clear(fin);
    await user.type(fin, "08:45");
    await user.click(enregistrer);
    await waitFor(() =>
      expect(screen.queryByRole("dialog")).not.toBeInTheDocument(),
    );
    const envoi = appels.mock.calls
      .map(([appel]) => appel)
      .find((appel) => appel.methode === "PUT");
    expect(envoi?.corps).toMatchObject({
      day_of_week: 1,
      start_time: "08:00",
      end_time: "08:45",
      version: 1,
    });
  });

  it("nomme les conflits d'un créneau déplacé, puis l'enregistre en le sachant", async () => {
    const user = userEvent.setup();
    const message =
      "Kalala Grâce figure aussi dans le brouillon de 6e primaire A (Français), lundi de 08:30 à 09:35.";
    const appels = simulerApi({
      ...REGLE,
      "GET /timetable/slots": { corps: lundi },
      "PUT /timetable/slots/1-08:00": ({ corps }) =>
        (corps as { confirm_conflicts?: boolean }).confirm_conflicts
          ? { corps: lundi.items[0] }
          : {
              statut: 409,
              corps: {
                code: "DRAFT_CONFLICT",
                message,
                details: [],
                request_id: "req_9",
                data: { conflicts: [{ message }] },
              },
            },
    });
    rendreEcran(<EcranSalles />, { url: "/configuration/salles", session: GESTION });
    await user.click(
      within(
        await screen.findByRole("grid", { name: "Horaire commun" }),
      ).getByRole("button", { name: "Lundi, 08:00 – 08:50 : 1re heure" }),
    );
    const feuille = await screen.findByRole("dialog");
    const debut = within(feuille).getByLabelText("Début");
    await user.clear(debut);
    await user.type(debut, "08:10");
    await user.click(
      within(feuille).getByRole("button", { name: "Enregistrer le créneau" }),
    );
    expect(await within(feuille).findByText(message)).toBeInTheDocument();
    await user.click(
      within(feuille).getByRole("button", { name: "Enregistrer quand même" }),
    );
    await waitFor(() =>
      expect(screen.queryByRole("dialog")).not.toBeInTheDocument(),
    );
    const dernier = appels.mock.calls
      .map(([appel]) => appel)
      .filter((appel) => appel.methode === "PUT")
      .at(-1);
    expect(dernier?.corps).toMatchObject({
      start_time: "08:10",
      confirm_conflicts: true,
    });
  });

  it("choisit de bloquer un emploi du temps qui dépasse les heures prévues", async () => {
    const user = userEvent.setup();
    let regle = { hours_policy: "warn", version: 0 };
    const appels = simulerApi({
      "GET /timetable/slots": { corps: lundi },
      "GET /timetable/settings": () => ({ corps: regle }),
      "PUT /timetable/settings": () => {
        regle = { hours_policy: "block", version: 1 };
        return { corps: regle };
      },
    });
    rendreEcran(<EcranSalles />, { url: "/configuration/salles", session: GESTION });
    await user.click(
      await screen.findByRole("button", {
        name: "Modifier la règle des heures prévues",
      }),
    );
    const feuille = await screen.findByRole("dialog", {
      name: "Heures prévues par cours",
    });
    await user.click(within(feuille).getByRole("radio", { name: "Bloquer" }));
    await user.click(
      within(feuille).getByRole("button", { name: "Enregistrer la règle" }),
    );
    expect(
      await screen.findByText(
        "Un emploi du temps qui dépasse les heures prévues ne peut pas être publié.",
      ),
    ).toBeInTheDocument();
    const envoi = appels.mock.calls
      .map(([appel]) => appel)
      .find((appel) => appel.methode === "PUT");
    expect(envoi?.corps).toEqual({ hours_policy: "block", version: 0 });
  });

  it("n'offre aucune écriture sans la permission", async () => {
    simulerApi({ "GET /timetable/slots": { corps: lundi } });
    rendreEcran(<EcranSalles />, {
      url: "/configuration/salles",
      session: { permissions: ["timetable.read"] },
    });
    const tableau = await screen.findByRole("table", { name: "Horaire commun" });
    expect(within(tableau).queryByRole("button")).not.toBeInTheDocument();
    expect(
      screen.queryByRole("button", { name: "Ajouter un créneau" }),
    ).not.toBeInTheDocument();
  });
});

describe("salles", () => {
  const liste: ListeSalles = {
    items: [
      {
        id: "s-1",
        code: "LABO1",
        name: "Laboratoire",
        campus: null,
        capacity: 24,
        room_type: "laboratory",
        active: true,
        planned_sessions: 6,
        version: 2,
      },
    ],
    campuses: [],
  };

  it("rattache une nouvelle salle au seul site de l'école", async () => {
    const user = userEvent.setup();
    const appels = simulerApi({
      "GET /timetable/rooms": {
        corps: { ...liste, campuses: [{ id: "k-1", name: "Campus de Lemba" }] },
      },
      "POST /timetable/rooms": { statut: 201, corps: liste.items[0] },
    });
    rendreEcran(<EcranSalles />, {
      url: "/configuration/salles?onglet=salles",
      session: GESTION,
    });
    await user.click(
      await screen.findByRole("button", { name: "Ajouter une salle" }),
    );
    const feuille = await screen.findByRole("dialog");
    await user.type(within(feuille).getByLabelText("Nom"), "Salle 9");
    await user.type(within(feuille).getByLabelText("Code"), "S9{Enter}");
    await waitFor(() =>
      expect(screen.queryByRole("dialog")).not.toBeInTheDocument(),
    );
    const envoi = appels.mock.calls
      .map(([appel]) => appel)
      .find((appel) => appel.methode === "POST");
    // Sans site, le même code serait accepté une seconde fois.
    expect(envoi?.corps).toMatchObject({ code: "S9", campus_id: "k-1" });
  });

  it("rend une salle indisponible à sa version", async () => {
    const user = userEvent.setup();
    const appels = simulerApi({
      "GET /timetable/rooms": { corps: liste },
      "PUT /timetable/rooms/s-1": { corps: { ...liste.items[0], active: false } },
    });
    rendreEcran(<EcranSalles />, {
      url: "/configuration/salles?onglet=salles",
      session: GESTION,
    });
    const tableau = await screen.findByRole("table", {
      name: "Salles de l'établissement",
    });
    expect(tableau).toHaveTextContent("Laboratoire");
    await user.click(
      within(tableau).getByRole("button", { name: "Actions pour Laboratoire" }),
    );
    await user.click(await screen.findByRole("menuitem", { name: "Modifier" }));
    const feuille = await screen.findByRole("dialog", { name: "Laboratoire" });
    await user.click(within(feuille).getByRole("switch", { name: "Salle disponible" }));
    await user.click(
      within(feuille).getByRole("button", { name: "Enregistrer la salle" }),
    );
    await waitFor(() =>
      expect(screen.queryByRole("dialog")).not.toBeInTheDocument(),
    );
    const envoi = appels.mock.calls
      .map(([appel]) => appel)
      .find((appel) => appel.methode === "PUT");
    expect(envoi?.corps).toEqual({
      code: "LABO1",
      name: "Laboratoire",
      room_type: "laboratory",
      campus_id: null,
      capacity: 24,
      active: false,
      version: 2,
    });
  });
});
