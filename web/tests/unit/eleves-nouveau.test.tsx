import { screen, waitFor, within } from "@testing-library/react";
import userEvent, { type UserEvent } from "@testing-library/user-event";
import { afterEach, describe, expect, it, vi } from "vitest";
import { NouvelEleve } from "@/features/eleves/nouvel-eleve";
import { aujourdhui } from "@/lib/format";
import {
  rendreEcran,
  simulerApi,
  type AppelRecu,
  type ReponsesApi,
} from "../aide/ecran";
import {
  CLASSE_A,
  CLASSE_B,
  DIRECTION,
  ELEVE,
  TUTEUR,
  page,
  refus,
} from "./eleves-jeu";

afterEach(() => vi.unstubAllGlobals());

const LECTURES: ReponsesApi = {
  "GET /academics/classes": { corps: { items: [CLASSE_A, CLASSE_B] } },
  "GET /students/categories": { corps: { items: [] } },
  "GET /guardians": page([TUTEUR]),
};

async function choisir(user: UserEvent, champ: HTMLElement, option: RegExp) {
  await user.click(champ);
  await user.click(await screen.findByRole("option", { name: option }));
}

async function remplirEleve(user: UserEvent) {
  const section = await screen.findByRole("region", { name: "Élève" });
  await user.type(within(section).getByLabelText("Nom"), "Ilunga");
  await user.type(within(section).getByLabelText("Prénom"), "Élodie");
  await user.click(within(section).getByRole("radio", { name: "Féminin" }));
  await user.type(
    within(section).getByLabelText("Date de naissance"),
    "2012-03-14",
  );
}

async function remplirTuteur(user: UserEvent) {
  const section = screen.getByRole("region", { name: "Tuteurs" });
  await user.type(within(section).getByLabelText("Nom"), "Ilunga");
  await user.type(within(section).getByLabelText("Prénom"), "Rose");
  await user.type(
    within(section).getByLabelText(/^Téléphone/),
    "081 234 56 78",
  );
  await choisir(user, within(section).getByLabelText("Lien avec l'élève"), /Mère/);
}

const envoyer = (user: UserEvent) =>
  user.click(screen.getByRole("button", { name: "Inscrire l'élève" }));

const corpsEnvoyes = (appels: ReturnType<typeof simulerApi>) =>
  appels.mock.calls
    .map(([appel]) => appel)
    .filter((appel: AppelRecu) => appel.methode === "POST")
    .map((appel) => appel.corps as Record<string, unknown>);

describe("inscription d'un nouvel élève", () => {
  it("signale les champs manquants sans appeler l'API", async () => {
    const user = userEvent.setup();
    const appels = simulerApi(LECTURES);
    rendreEcran(<NouvelEleve />, { url: "/eleves/nouveau", session: DIRECTION });
    await screen.findByRole("region", { name: "Élève" });
    await envoyer(user);
    for (const message of [
      "Indiquez le nom de l'élève.",
      "Indiquez le sexe de l'élève.",
      "Indiquez la date de naissance.",
      "Indiquez le nom du tuteur.",
      "Indiquez le lien avec l'élève.",
      "Indiquez un téléphone ou une adresse e-mail pour joindre le tuteur principal.",
    ]) {
      expect((await screen.findAllByText(message)).length).toBeGreaterThan(0);
    }
    expect(corpsEnvoyes(appels)).toEqual([]);
  });

  it("enregistre élève, tuteur et classe en un seul envoi", async () => {
    const user = userEvent.setup();
    const appels = simulerApi({
      ...LECTURES,
      "POST /students": { statut: 201, corps: { ...ELEVE, id: "e-7" } },
    });
    rendreEcran(<NouvelEleve />, { url: "/eleves/nouveau", session: DIRECTION });
    await remplirEleve(user);
    await remplirTuteur(user);
    // L'effectif aide à choisir la classe.
    await choisir(user, screen.getByLabelText(/^Classe/), /28 sur 40/);
    await envoyer(user);
    await waitFor(() => expect(window.location.pathname).toBe("/eleves/e-7"));
    expect(corpsEnvoyes(appels)).toEqual([
      expect.objectContaining({
        last_name: "Ilunga",
        first_name: "Élodie",
        gender: "F",
        birth_date: "2012-03-14",
        matricule: null,
        class_id: "c-a",
        enrollment_date: aujourdhui(),
        confirm_duplicate: false,
        confirm_capacity: false,
        guardians: [
          {
            last_name: "Ilunga",
            middle_name: null,
            first_name: "Rose",
            phone: "081 234 56 78",
            email: null,
            occupation: null,
            relationship_type: "mother",
            is_primary: true,
            is_legal: false,
          },
        ],
      }),
    ]);
  });

  it("montre le doublon probable, puis crée la fiche après confirmation", async () => {
    const user = userEvent.setup();
    const appels = simulerApi({
      ...LECTURES,
      "POST /students": ({ corps }) =>
        (corps as { confirm_duplicate: boolean }).confirm_duplicate
          ? { statut: 201, corps: { ...ELEVE, id: "e-8" } }
          : refus("POSSIBLE_DUPLICATE", "Un élève portant ce nom existe.", {
              duplicates: [{ ...ELEVE, class: CLASSE_A, enrollment_id: "i-1" }],
              outside_scope_count: 0,
              guardian_duplicates: [],
            }),
    });
    rendreEcran(<NouvelEleve />, { url: "/eleves/nouveau", session: DIRECTION });
    await remplirEleve(user);
    await remplirTuteur(user);
    await envoyer(user);

    const dialogue = await screen.findByRole("dialog", {
      name: "Cet élève existe peut-être déjà",
    });
    expect(within(dialogue).getByText("Kabila Aline")).toBeInTheDocument();
    expect(
      within(dialogue).getByRole("link", { name: /Voir la fiche/ }),
    ).toHaveAttribute("href", "/eleves/e-1");
    await user.click(
      within(dialogue).getByRole("button", { name: "Revenir à la saisie" }),
    );
    // La saisie est intacte, et un nouvel envoi redemande confirmation.
    const section = screen.getByRole("region", { name: "Élève" });
    expect(within(section).getByLabelText("Nom")).toHaveValue("Ilunga");
    await envoyer(user);
    await user.click(
      await screen.findByRole("button", { name: "Créer une nouvelle fiche" }),
    );
    await waitFor(() => expect(window.location.pathname).toBe("/eleves/e-8"));
    expect(
      corpsEnvoyes(appels).map((corps) => corps.confirm_duplicate),
    ).toEqual([false, false, true]);
  });

  it("réutilise la fiche d'un tuteur déjà enregistré", async () => {
    const user = userEvent.setup();
    const appels = simulerApi({
      ...LECTURES,
      "POST /students": ({ corps }) =>
        "guardian_id" in
        (corps as { guardians: Record<string, unknown>[] }).guardians[0]!
          ? { statut: 201, corps: { ...ELEVE, id: "e-9" } }
          : refus("POSSIBLE_DUPLICATE", "Un tuteur portant ce nom existe.", {
              duplicates: [],
              guardian_duplicates: [{ index: 0, matches: [TUTEUR] }],
            }),
    });
    rendreEcran(<NouvelEleve />, { url: "/eleves/nouveau", session: DIRECTION });
    await remplirEleve(user);
    await remplirTuteur(user);
    await envoyer(user);
    const dialogue = await screen.findByRole("dialog", {
      name: "Ce tuteur existe peut-être déjà",
    });
    await user.click(
      within(dialogue).getByRole("button", { name: "Utiliser cette fiche" }),
    );
    await waitFor(() =>
      expect(screen.queryByRole("dialog")).not.toBeInTheDocument(),
    );
    const section = screen.getByRole("region", { name: "Tuteurs" });
    expect(within(section).getByRole("combobox", { name: /Tuteur déjà enregistré/ })).toHaveValue(
      "Kabila Irène",
    );
    expect(within(section).queryByLabelText("Nom")).not.toBeInTheDocument();
    await envoyer(user);
    await waitFor(() => expect(window.location.pathname).toBe("/eleves/e-9"));
    expect(corpsEnvoyes(appels).at(-1)!.guardians).toEqual([
      {
        guardian_id: "t-1",
        relationship_type: "mother",
        is_primary: true,
        is_legal: false,
      },
    ]);
  });

  it("demande une confirmation pour dépasser la capacité", async () => {
    const user = userEvent.setup();
    const appels = simulerApi({
      ...LECTURES,
      "POST /students": ({ corps }) =>
        (corps as { confirm_capacity: boolean }).confirm_capacity
          ? { statut: 201, corps: { ...ELEVE, id: "e-10" } }
          : refus("CLASS_FULL", "1re Électronique B compte 30 élèves pour 30 places."),
    });
    rendreEcran(<NouvelEleve />, { url: "/eleves/nouveau", session: DIRECTION });
    await remplirEleve(user);
    await remplirTuteur(user);
    await choisir(user, screen.getByLabelText(/^Classe/), /30 sur 30/);
    await envoyer(user);
    const alerte = await screen.findByRole("alertdialog");
    expect(alerte).toHaveTextContent("30 élèves pour 30 places");
    await user.click(
      within(alerte).getByRole("button", { name: "Inscrire quand même" }),
    );
    await waitFor(() => expect(window.location.pathname).toBe("/eleves/e-10"));
    expect(corpsEnvoyes(appels)).toHaveLength(2);
  });

  it("garde un seul tuteur principal quand on en ajoute et retire", async () => {
    const user = userEvent.setup();
    simulerApi(LECTURES);
    rendreEcran(<NouvelEleve />, { url: "/eleves/nouveau", session: DIRECTION });
    await user.click(
      await screen.findByRole("button", { name: "Ajouter un autre tuteur" }),
    );
    const radios = () => screen.getAllByRole("radio", { name: "Tuteur principal" });
    expect(radios().map((radio) => (radio as HTMLInputElement).checked)).toEqual([
      true,
      false,
    ]);
    await user.click(radios()[1]!);
    expect(radios().map((radio) => (radio as HTMLInputElement).checked)).toEqual([
      false,
      true,
    ]);
    await user.click(
      screen.getAllByRole("button", { name: "Retirer ce tuteur" })[1]!,
    );
    // Un seul tuteur restant : il est principal d'office, sans choix affiché.
    expect(
      screen.queryByRole("radio", { name: "Tuteur principal" }),
    ).not.toBeInTheDocument();
    await envoyer(user);
    expect(
      (
        await screen.findAllByText(
          "Indiquez un téléphone ou une adresse e-mail pour joindre le tuteur principal.",
        )
      ).length,
    ).toBeGreaterThan(0);
  });
});
