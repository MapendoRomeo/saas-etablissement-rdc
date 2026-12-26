import { fireEvent, screen, waitFor, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { afterEach, describe, expect, it, vi } from "vitest";
import { FicheEleve } from "@/features/eleves/fiche-eleve";
import { ModifierEleve } from "@/features/eleves/modifier-eleve";
import { recadrer } from "@/features/eleves/recadrage";
import type { Eleve, LienTuteur, Sante } from "@/features/eleves/types";
import { rendreEcran, simulerApi, type ReponsesApi } from "../aide/ecran";
import {
  CLASSE_A,
  CLASSE_B,
  DIRECTION,
  ELEVE,
  INSCRIPTION,
  LIEN,
  refus,
} from "./eleves-jeu";

// Le navigateur de test ne dessine pas.
vi.mock("@/features/eleves/recadrage", () => ({ recadrer: vi.fn() }));

afterEach(() => vi.unstubAllGlobals());

const lectures = (eleve: Eleve = ELEVE): ReponsesApi => ({
  "GET /students/e-1": { corps: eleve },
  "GET /enrollments/i-1/fees": { corps: { items: [] } },
  "GET /academics/classes": { corps: { items: [CLASSE_A, CLASSE_B] } },
});
const afficher = (session = DIRECTION as object) =>
  rendreEcran(<FicheEleve id="e-1" />, { url: "/eleves/e-1", session });
const envois = (appels: ReturnType<typeof simulerApi>) =>
  appels.mock.calls
    .map(([appel]) => appel)
    .filter(({ methode }) => methode !== "GET");

describe("photo d'un élève", () => {
  const ouvrir = async (user: ReturnType<typeof userEvent.setup>, nom: string) => {
    await user.click(
      await screen.findByRole("button", {
        name: "Autres actions pour Kabila Aline",
      }),
    );
    await user.click(await screen.findByRole("menuitem", { name: nom }));
    return screen.findByRole("dialog", { name: "Photo de Kabila Aline" });
  };
  const photo = () => document.querySelector('img[src*="/photo"]');

  it("se choisit, se cadre au carré et s'enregistre", async () => {
    vi.mocked(recadrer).mockImplementation(
      async (_, position) => `data:image/jpeg;base64,photo-${position}`,
    );
    const user = userEvent.setup();
    let fiche: Eleve = ELEVE;
    const appels = simulerApi({
      ...lectures(),
      "GET /students/e-1": () => ({ corps: fiche }),
      "PUT /students/e-1/photo": () => {
        fiche = { ...ELEVE, photo_version: "abc" };
        return { corps: { photo_version: "abc" } };
      },
    });
    afficher();
    await screen.findByRole("heading", { level: 1, name: "Kabila Aline" });
    expect(photo(), "sans photo, ses initiales").toBeNull();
    const fenetre = await ouvrir(user, "Ajouter une photo");
    const enregistrer = within(fenetre).getByRole("button", {
      name: "Enregistrer la photo",
    });
    expect(enregistrer).toBeDisabled();
    expect(
      within(fenetre).queryByRole("button", { name: "Retirer la photo" }),
    ).not.toBeInTheDocument();
    await user.upload(
      within(fenetre).getByLabelText("Choisir une photo"),
      new File(["image"], "visage.jpg", { type: "image/jpeg" }),
    );
    expect(
      await within(fenetre).findByAltText("Aperçu de la nouvelle photo"),
    ).toHaveAttribute("src", "data:image/jpeg;base64,photo-0.35");
    fireEvent.change(within(fenetre).getByRole("slider", { name: "Cadrage" }), {
      target: { value: "10" },
    });
    await waitFor(() =>
      expect(
        within(fenetre).getByAltText("Aperçu de la nouvelle photo"),
      ).toHaveAttribute("src", "data:image/jpeg;base64,photo-0.1"),
    );
    await user.click(enregistrer);
    await waitFor(() =>
      expect(photo()?.getAttribute("src")).toBe(
        "/api/v1/students/e-1/photo?v=abc",
      ),
    );
    expect(screen.queryByRole("dialog")).not.toBeInTheDocument();
    expect(envois(appels)).toMatchObject([
      { methode: "PUT", corps: { content_base64: "photo-0.1" } },
    ]);
  });

  it("se retire, et revient aux initiales si elle ne s'ouvre pas", async () => {
    const user = userEvent.setup();
    let fiche: Eleve = { ...ELEVE, photo_version: "abc" };
    const appels = simulerApi({
      ...lectures(),
      "GET /students/e-1": () => ({ corps: fiche }),
      "DELETE /students/e-1/photo": () => {
        fiche = { ...ELEVE, photo_version: null };
        return { statut: 204 };
      },
    });
    const { unmount } = afficher();
    await waitFor(() => expect(photo()).not.toBeNull());
    fireEvent.error(photo()!);
    expect(photo()).toBeNull();
    unmount();

    afficher();
    await waitFor(() => expect(photo()).not.toBeNull());
    const fenetre = await ouvrir(user, "Changer la photo");
    await user.click(
      within(fenetre).getByRole("button", { name: "Retirer la photo" }),
    );
    await waitFor(() => expect(photo()).toBeNull());
    expect(envois(appels)).toMatchObject([
      { methode: "DELETE", chemin: "/students/e-1/photo" },
    ]);
  });

  it("dit qu'une image ne s'ouvre pas, et ne se propose pas sans le droit", async () => {
    vi.mocked(recadrer).mockRejectedValue(new Error("illisible"));
    const user = userEvent.setup();
    simulerApi(lectures());
    const { unmount } = afficher();
    const fenetre = await ouvrir(user, "Ajouter une photo");
    await user.upload(
      within(fenetre).getByLabelText("Choisir une photo"),
      new File(["?"], "photo.png", { type: "image/png" }),
    );
    expect(
      await within(fenetre).findByText("Cette image ne s'ouvre pas."),
    ).toBeInTheDocument();
    expect(
      within(fenetre).getByRole("button", { name: "Enregistrer la photo" }),
    ).toBeDisabled();
    unmount();

    simulerApi(lectures());
    afficher({ permissions: ["student.read", "enrollment.transfer"] });
    await user.click(
      await screen.findByRole("button", {
        name: "Autres actions pour Kabila Aline",
      }),
    );
    expect(
      await screen.findByRole("menuitem", { name: "Changer de classe" }),
    ).toBeInTheDocument();
    expect(
      screen.queryByRole("menuitem", { name: "Ajouter une photo" }),
    ).not.toBeInTheDocument();
  });
});

describe("fiche élève", () => {
  it("réunit identité, inscription et tuteurs", async () => {
    simulerApi(lectures());
    afficher();
    expect(
      await screen.findByRole("heading", { level: 1, name: "Kabila Aline" }),
    ).toBeInTheDocument();
    expect(screen.getByText("ELV-2026-00001")).toBeInTheDocument();
    const inscriptions = screen.getByRole("region", { name: "Inscriptions" });
    expect(inscriptions).toHaveTextContent("2026-2027 · 1re Électronique A");
    const tuteurs = screen.getByRole("region", { name: "Tuteurs" });
    expect(
      within(tuteurs).getByRole("link", { name: /\+243/ }),
    ).toHaveAttribute("href", "tel:+243812345678");
    expect(within(tuteurs).getByText("Lien à vérifier")).toBeInTheDocument();
    // Les frais arrivent par leur propre lecture, après la fiche.
    expect(
      await screen.findByText(
        "La grille des frais ne prévoit rien pour cette classe.",
      ),
    ).toBeInTheDocument();
  });

  it("n'affiche ni tuteurs, ni santé, ni actions à un enseignant", async () => {
    simulerApi(
      lectures({ ...ELEVE, guardians: [], guardians_visible: false }),
    );
    afficher({ permissions: ["student.read", "academic.class.read"] });
    await screen.findByRole("heading", { level: 1, name: "Kabila Aline" });
    expect(
      screen.queryByRole("region", { name: "Tuteurs" }),
    ).not.toBeInTheDocument();
    expect(screen.queryByRole("tab", { name: "Santé" })).not.toBeInTheDocument();
    expect(
      screen.queryByRole("link", { name: "Modifier" }),
    ).not.toBeInTheDocument();
    expect(
      screen.queryByRole("button", { name: /Autres actions/ }),
    ).not.toBeInTheDocument();
  });

  it("vérifie le lien avant de pouvoir inviter le tuteur", async () => {
    const user = userEvent.setup();
    let lien: LienTuteur = LIEN;
    const appels = simulerApi({
      ...lectures(),
      "GET /students/e-1": () => ({ corps: { ...ELEVE, guardians: [lien] } }),
      "POST /guardians/links/l-1/verify": () => {
        lien = { ...LIEN, verified: true };
        return { corps: lien };
      },
      "POST /guardians/t-1/account": {
        statut: 201,
        corps: {
          status: "invited",
          email: "irene@exemple.cd",
          expires_at: "2026-12-27T10:00:00Z",
          email_sent: true,
        },
      },
    });
    afficher();
    await user.click(
      await screen.findByRole("button", { name: "Vérifier le lien" }),
    );
    expect(
      screen.queryByRole("button", { name: "Inviter" }),
    ).not.toBeInTheDocument();
    await user.click(
      await screen.findByRole("button", { name: "Confirmer le lien" }),
    );
    await user.click(await screen.findByRole("button", { name: "Inviter" }));
    const dialogue = await screen.findByRole("dialog", {
      name: "Inviter Kabila Irène",
    });
    expect(
      within(dialogue).getByLabelText("Adresse e-mail personnelle"),
    ).toHaveValue("irene@exemple.cd");
    await user.click(
      within(dialogue).getByRole("button", { name: "Envoyer l'invitation" }),
    );
    await waitFor(() =>
      expect(screen.queryByRole("dialog")).not.toBeInTheDocument(),
    );
    expect(envois(appels).at(-1)).toMatchObject({
      chemin: "/guardians/t-1/account",
      corps: { email: "irene@exemple.cd", confirm_existing: false },
    });
  });

  it("fait confirmer qu'un membre connu est bien le tuteur", async () => {
    const user = userEvent.setup();
    const appels = simulerApi({
      ...lectures({ ...ELEVE, guardians: [{ ...LIEN, verified: true }] }),
      "POST /guardians/t-1/account": ({ corps }) =>
        (corps as { confirm_existing: boolean }).confirm_existing
          ? { corps: { status: "linked" } }
          : refus(
              "ACCOUNT_IS_MEMBER",
              "Cette adresse est celle du compte de Kalala Grâce.",
            ),
    });
    afficher();
    await user.click(await screen.findByRole("button", { name: "Inviter" }));
    await user.click(
      await screen.findByRole("button", { name: "Envoyer l'invitation" }),
    );
    expect(await screen.findByText(/Kalala Grâce/)).toBeInTheDocument();
    await user.click(
      screen.getByRole("button", { name: "C'est la même personne" }),
    );
    await waitFor(() =>
      expect(screen.queryByRole("dialog")).not.toBeInTheDocument(),
    );
    expect(envois(appels)).toHaveLength(2);
  });

  it("change de classe avec date et motif, en confirmant une classe pleine", async () => {
    const user = userEvent.setup();
    const appels = simulerApi({
      ...lectures(),
      "POST /enrollments/i-1/change-class": ({ corps }) =>
        (corps as { confirm_capacity: boolean }).confirm_capacity
          ? { corps: { ...INSCRIPTION, class: CLASSE_B } }
          : refus("CLASS_FULL", "1re Électronique B compte 30 élèves pour 30 places."),
    });
    afficher();
    await user.click(
      await screen.findByRole("button", { name: /Autres actions/ }),
    );
    await user.click(
      await screen.findByRole("menuitem", { name: "Changer de classe" }),
    );
    const dialogue = await screen.findByRole("dialog", {
      name: "Changer Kabila Aline de classe",
    });
    await user.click(within(dialogue).getByLabelText("Nouvelle classe"));
    // La classe actuelle n'est pas proposée.
    expect(
      screen.queryByRole("option", { name: /Électronique A/ }),
    ).not.toBeInTheDocument();
    await user.click(
      await screen.findByRole("option", { name: /Électronique B/ }),
    );
    await user.type(within(dialogue).getByLabelText("Motif"), "Orientation");
    await user.click(
      within(dialogue).getByRole("button", { name: "Changer de classe" }),
    );
    expect(
      await within(dialogue).findByText(/30 élèves pour 30 places/),
    ).toBeInTheDocument();
    await user.click(
      within(dialogue).getByRole("button", { name: "Changer quand même" }),
    );
    await waitFor(() =>
      expect(screen.queryByRole("dialog")).not.toBeInTheDocument(),
    );
    expect(envois(appels).at(-1)!.corps).toMatchObject({
      class_id: "c-b",
      reason: "Orientation",
      version: 3,
      confirm_capacity: true,
    });
  });

  it("archive avec un motif et explique un refus", async () => {
    const user = userEvent.setup();
    simulerApi({
      ...lectures(),
      "POST /students/e-1/archive": refus(
        "ACTIVE_ENROLLMENT",
        "Cet élève a une inscription en cours.",
      ),
    });
    afficher();
    await user.click(
      await screen.findByRole("button", { name: /Autres actions/ }),
    );
    await user.click(
      await screen.findByRole("menuitem", { name: "Archiver l'élève" }),
    );
    const dialogue = await screen.findByRole("dialog");
    const valider = within(dialogue).getByRole("button", {
      name: "Archiver l'élève",
    });
    await user.click(valider);
    expect(
      await within(dialogue).findAllByText("Indiquez le motif de l'archivage."),
    ).not.toHaveLength(0);
    await user.type(within(dialogue).getByLabelText("Motif"), "Départ");
    await user.click(valider);
    expect(
      await within(dialogue).findByText("Cet élève a une inscription en cours."),
    ).toBeInTheDocument();
  });

  it("ne lit les données de santé qu'à la demande", async () => {
    const user = userEvent.setup();
    const sante: Sante = {
      student_id: "e-1",
      blood_type: "O+",
      allergies: "Arachides",
      conditions: null,
      emergency_contact_name: null,
      emergency_contact_phone: null,
      consent_at: null,
      updated_at: null,
      updated_by: null,
      version: 1,
    };
    const appels = simulerApi({
      ...lectures(),
      "GET /students/e-1/medical": { corps: sante },
      "PUT /students/e-1/medical": {
        corps: { ...sante, allergies: "Aucune", version: 2 },
      },
    });
    afficher();
    const consultations = () =>
      appels.mock.calls.filter(
        ([a]) => a.methode === "GET" && a.chemin === "/students/e-1/medical",
      ).length;
    await user.click(await screen.findByRole("tab", { name: "Santé" }));
    expect(
      await screen.findByText("Les données de santé sont masquées."),
    ).toBeInTheDocument();
    expect(consultations()).toBe(0);
    await user.click(
      screen.getByRole("button", { name: "Afficher les données de santé" }),
    );
    expect(await screen.findByText("Arachides")).toBeInTheDocument();
    expect(consultations()).toBe(1);

    await user.click(screen.getByRole("button", { name: "Modifier" }));
    const champ = await screen.findByLabelText(/^Allergies/);
    await user.clear(champ);
    await user.type(champ, "Aucune");
    await user.click(screen.getByRole("button", { name: "Enregistrer" }));
    expect(await screen.findByText("Aucune")).toBeInTheDocument();
    // L'enregistrement rend la version à jour : pas de seconde consultation.
    expect(consultations()).toBe(1);
    expect(envois(appels).at(-1)!.corps).toMatchObject({
      allergies: "Aucune",
      version: 1,
    });

    // Quitter l'onglet efface les données ; y revenir est une nouvelle lecture.
    await user.click(screen.getByRole("tab", { name: "Dossier" }));
    await user.click(screen.getByRole("tab", { name: "Santé" }));
    await user.click(
      await screen.findByRole("button", {
        name: "Afficher les données de santé",
      }),
    );
    await screen.findByText("Arachides");
    expect(consultations()).toBe(2);
  });

  it("propose la restauration d'une fiche archivée, sans autre action", async () => {
    simulerApi(
      lectures({
        ...ELEVE,
        status: "archived",
        archived_at: "2026-11-02T08:00:00Z",
        archive_reason: "Départ à l'étranger",
        current_enrollment: null,
      }),
    );
    afficher();
    expect(
      await screen.findByText(/Départ à l'étranger/),
    ).toBeInTheDocument();
    expect(screen.getByRole("button", { name: "Restaurer" })).toBeInTheDocument();
    expect(
      screen.queryByRole("link", { name: "Modifier" }),
    ).not.toBeInTheDocument();
    expect(
      screen.queryByRole("button", { name: "Ajouter un tuteur" }),
    ).not.toBeInTheDocument();
  });
});

describe("modification d'un élève", () => {
  it("renvoie la version lue et propose de recharger une fiche périmée", async () => {
    const user = userEvent.setup();
    let version = 2;
    const appels = simulerApi({
      "GET /students/e-1": () => ({ corps: { ...ELEVE, version } }),
      "GET /students/categories": { corps: { items: [] } },
      "PUT /students/e-1": ({ corps }) =>
        (corps as { version: number }).version === 3
          ? { corps: { ...ELEVE, version: 4 } }
          : refus("VERSION_CONFLICT", "Cet élément a été modifié entre-temps."),
    });
    rendreEcran(<ModifierEleve id="e-1" />, {
      url: "/eleves/e-1/modifier",
      session: DIRECTION,
    });
    const prenom = await screen.findByLabelText("Prénom");
    expect(prenom).toHaveValue("Aline");
    const enregistrer = () =>
      user.click(screen.getByRole("button", { name: "Enregistrer la fiche" }));
    version = 3;
    await enregistrer();
    await user.click(
      await screen.findByRole("button", { name: "Recharger la version à jour" }),
    );
    await waitFor(() =>
      expect(
        screen.queryByRole("button", { name: "Recharger la version à jour" }),
      ).not.toBeInTheDocument(),
    );
    await enregistrer();
    await waitFor(() => expect(window.location.pathname).toBe("/eleves/e-1"));
    expect(envois(appels).map(({ corps }) => corps)).toEqual([
      expect.objectContaining({ version: 2, matricule: "ELV-2026-00001" }),
      expect.objectContaining({ version: 3 }),
    ]);
  });
});
