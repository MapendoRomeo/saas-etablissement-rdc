import { readFileSync } from "node:fs";
import path from "node:path";
import { act, render, screen, waitFor, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import { LoginForm } from "@/features/auth/login-form";
import {
  CONSERVATION_JOURS,
  NIVEAUX,
  PROVINCES,
  TAILLE_MESSAGE,
  type SuiviDemande,
} from "@/features/demandes/donnees";
import { FormulaireInscription } from "@/features/demandes/formulaire-inscription";
import { SuiviDemandeInscription } from "@/features/demandes/suivi-demande";
import { simulerApi } from "../aide/ecran";
import { allerA } from "../aide/navigation";

const DEPOT = "POST /api/school-applications";
const RENVOI = "POST /api/school-applications/resend";
const REFERENCE = "K7QM-2XRT";
const JETON = "a".repeat(64);

type Utilisateur = ReturnType<typeof userEvent.setup>;

const titre = (nom: string | RegExp) =>
  screen.findByRole("heading", { level: 1, name: nom });
const champ = (nom: string | RegExp) => screen.getByLabelText(nom);
const continuer = (user: Utilisateur) =>
  user.click(screen.getByRole("button", { name: "Continuer" }));

async function remplirEcole(user: Utilisateur) {
  await user.type(champ("Nom de l'école"), "École du Lac");
  await user.click(champ("Primaire"));
  await user.click(champ("Secondaire"));
  await user.type(champ("Nombre d'élèves"), "1 250");
}

async function remplirAdresse(user: Utilisateur) {
  await user.selectOptions(champ("Province"), "Sud-Kivu");
  await user.type(champ("Ville ou territoire"), "Bukavu");
  await user.type(champ("Adresse"), "12, avenue des Palmiers");
}

async function remplirResponsable(user: Utilisateur) {
  await user.type(champ("Votre nom complet"), "Aline Mapendo");
  await user.type(champ("Votre fonction"), "Directrice");
  await user.type(champ("Votre adresse e-mail"), "aline@ecole.example");
  await user.type(champ("Votre téléphone"), "0812 345 678");
  await user.type(champ(/^Un mot à ajouter/), "Agrément 114.");
  await user.click(champ(/^J'accepte/));
}

async function jusquALaFin(user: Utilisateur) {
  await remplirEcole(user);
  await continuer(user);
  await titre("Son adresse");
  await remplirAdresse(user);
  await continuer(user);
  await titre(/^Et vous/);
  await remplirResponsable(user);
}

const envoyer = (user: Utilisateur) =>
  user.click(screen.getByRole("button", { name: "Envoyer ma demande" }));

beforeEach(() => allerA("/inscription-ecole"));
afterEach(() => vi.unstubAllGlobals());

describe("inscrire son école", () => {
  it("s'ouvre depuis la connexion", () => {
    render(<LoginForm />);
    expect(screen.getByRole("link", { name: "Inscrire mon école" })).toHaveAttribute(
      "href",
      "/inscription-ecole",
    );
  });

  it("propose les niveaux, les provinces et le délai que connaît l'API", () => {
    const api = readFileSync(
      path.resolve(process.cwd(), "../backend/crates/socle/src/demandes.rs"),
      "utf8",
    );
    const liste = (nom: string) => {
      const corps = new RegExp(`const ${nom}: [^=]+= \\[([^\\]]+)\\]`).exec(api)?.[1];
      return [...(corps ?? "").matchAll(/"([^"]+)"/g)].map(([, valeur]) => valeur);
    };
    expect(PROVINCES).toEqual(liste("PROVINCES"));
    expect(PROVINCES).toHaveLength(26);
    expect(NIVEAUX.map(({ valeur }) => valeur)).toEqual(liste("NIVEAUX"));
    expect(api).toContain(`CONSERVATION_JOURS: i32 = ${CONSERVATION_JOURS};`);
    expect(api.replaceAll("_", "")).toContain(`TAILLEMESSAGEMAX: usize = ${TAILLE_MESSAGE};`);
  });

  it("pose trois courts groupes de questions, puis donne une référence", async () => {
    const user = userEvent.setup();
    const appels = simulerApi({
      [DEPOT]: { statut: 201, corps: { reference: REFERENCE } },
    });
    render(<FormulaireInscription />);
    expect(screen.getByText("Étape 1 sur 3")).toBeInTheDocument();
    await remplirEcole(user);
    await continuer(user);
    // L'étape s'annonce : le focus est à son début, la tabulation mène au premier champ.
    const suivante = await titre("Son adresse");
    expect(document.activeElement).toContainElement(suivante);
    await user.tab();
    expect(champ("Province")).toHaveFocus();
    await remplirAdresse(user);
    await user.keyboard("{Enter}");
    await titre(/^Et vous/);
    await remplirResponsable(user);
    expect(appels).not.toHaveBeenCalled();
    await envoyer(user);

    expect(await titre("Votre demande est envoyée.")).toBeInTheDocument();
    expect(screen.getByText(REFERENCE)).toBeInTheDocument();
    // Une longue adresse se coupe au lieu de sortir d'un téléphone étroit.
    expect(screen.getByText(/arrive à aline@ecole\.example/)).toHaveClass("break-words");
    expect(screen.getByText(/trois demandes par jour/)).toBeInTheDocument();
    expect(
      screen.getByRole("link", { name: "Redemander le lien de suivi" }),
    ).toHaveAttribute("href", "/inscription-ecole/suivi");
    expect(appels).toHaveBeenCalledOnce();
    expect(appels.mock.calls[0]![0].corps).toEqual({
      school_name: "École du Lac",
      levels: ["primaire", "secondaire"],
      student_estimate: 1250,
      province: "Sud-Kivu",
      city: "Bukavu",
      address: "12, avenue des Palmiers",
      contact_name: "Aline Mapendo",
      contact_role: "Directrice",
      contact_email: "aline@ecole.example",
      contact_phone: "0812 345 678",
      message: "Agrément 114.",
      consent: true,
      website: "",
    });
    // Des coordonnées ne restent pas sur un appareil partagé.
    expect(window.localStorage).toHaveLength(0);
    expect(window.sessionStorage).toHaveLength(0);
  });

  it("accepte un numéro copié d'un carnet d'adresses, entouré de signes invisibles", async () => {
    const user = userEvent.setup();
    const appels = simulerApi({
      [DEPOT]: { statut: 201, corps: { reference: REFERENCE } },
    });
    render(<FormulaireInscription />);
    await jusquALaFin(user);
    await user.clear(champ("Votre téléphone"));
    await user.click(champ("Votre téléphone"));
    await user.paste("\u202d+243 812 345 678\u202c");
    await envoyer(user);
    await titre("Votre demande est envoyée.");
    expect(appels).toHaveBeenCalledOnce();
  });

  it("laisse corriger une adresse fausse sans tout ressaisir", async () => {
    const user = userEvent.setup();
    const appels = simulerApi({
      [DEPOT]: { statut: 201, corps: { reference: REFERENCE } },
    });
    render(<FormulaireInscription />);
    await jusquALaFin(user);
    await envoyer(user);
    await titre("Votre demande est envoyée.");
    await user.click(
      screen.getByRole("button", { name: "Corriger l'adresse e-mail" }),
    );
    const etape = await titre(/^Et vous/);
    expect(document.activeElement).toContainElement(etape);
    expect(champ("Votre nom complet")).toHaveValue("Aline Mapendo");
    await user.clear(champ("Votre adresse e-mail"));
    await user.type(champ("Votre adresse e-mail"), "aline.mapendo@ecole.example");
    await envoyer(user);
    expect(
      await screen.findByText(/arrive à aline\.mapendo@ecole\.example/),
    ).toBeInTheDocument();
    const [premier, second] = appels.mock.calls.map(([appel]) => appel);
    expect(second!.corps).toMatchObject({
      school_name: "École du Lac",
      contact_email: "aline.mapendo@ecole.example",
      consent: true,
    });
    // Une autre saisie est une autre demande.
    expect(second!.entetes.get("Idempotency-Key")).not.toBe(
      premier!.entetes.get("Idempotency-Key"),
    );
  });

  it("garde l'étape tant qu'elle a un défaut, et mène à lui", async () => {
    const user = userEvent.setup();
    const appels = simulerApi({});
    render(<FormulaireInscription />);
    await user.type(champ("Nombre d'élèves"), "beaucoup");
    await continuer(user);
    const resume = screen
      .getByText("Le formulaire contient des erreurs.")
      .closest<HTMLElement>("[role=alert]")!;
    expect(resume).toHaveFocus();
    expect(within(resume).getAllByRole("link").map((lien) => lien.textContent)).toEqual([
      "Nom de l'école : Indiquez le nom de l'école.",
      "Niveaux enseignés : Choisissez au moins un niveau.",
      "Nombre d'élèves : Indiquez un nombre d'élèves, même approximatif.",
    ]);
    await user.click(within(resume).getByRole("link", { name: /^Niveaux/ }));
    expect(champ("Maternelle")).toHaveFocus();
    await user.keyboard(" ");
    expect(screen.queryByRole("link", { name: /^Niveaux/ })).toBeNull();
    expect(champ("Nom de l'école")).toHaveAccessibleDescription(
      "Indiquez le nom de l'école.",
    );
    expect(screen.getByText("Étape 1 sur 3")).toBeInTheDocument();
    expect(appels).not.toHaveBeenCalled();
  });

  it("revient d'une étape par le bouton du téléphone, sans rien perdre", async () => {
    const user = userEvent.setup();
    simulerApi({});
    render(<FormulaireInscription />);
    await remplirEcole(user);
    await continuer(user);
    await titre("Son adresse");
    await user.type(champ("Ville ou territoire"), "Goma");
    act(() => window.history.back());
    await titre("Votre école");
    expect(champ("Nom de l'école")).toHaveValue("École du Lac");
    expect(champ("Primaire")).toBeChecked();
    act(() => window.history.forward());
    await titre("Son adresse");
    expect(champ("Ville ou territoire")).toHaveValue("Goma");
    await user.click(screen.getByRole("button", { name: "Étape précédente" }));
    await titre("Votre école");
  });

  it("n'ouvre pas une étape dont les précédentes sont vides", async () => {
    allerA("/inscription-ecole?etape=3");
    render(<FormulaireInscription />);
    expect(screen.getByRole("heading", { level: 1 })).toHaveTextContent("Votre école");
    expect(window.location.search).toBe("");
    act(() => {
      window.history.replaceState(null, "", "?etape=3");
      window.dispatchEvent(new PopStateEvent("popstate"));
    });
    expect(screen.getByRole("heading", { level: 1 })).toHaveTextContent("Votre école");
  });

  it("montre un refus de l'API sur son champ, à son étape", async () => {
    const user = userEvent.setup();
    simulerApi({
      [DEPOT]: {
        statut: 422,
        corps: {
          code: "VALIDATION_ERROR",
          message: "La requête contient des champs invalides.",
          details: [
            "contact_phone : Numéro invalide.",
            "school_name : 200 caractères au maximum.",
          ],
        },
      },
    });
    render(<FormulaireInscription />);
    await jusquALaFin(user);
    await envoyer(user);
    await titre("Votre école");
    expect(champ("Nom de l'école")).toHaveAccessibleDescription(
      "200 caractères au maximum.",
    );
    expect(
      screen.getByRole("link", { name: "Nom de l'école : 200 caractères au maximum." }).closest(
        "[role=alert]",
      ),
    ).toHaveFocus();
  });

  it("garde la saisie quand l'envoi échoue, et le dit", async () => {
    const user = userEvent.setup();
    const reponses = [
      new Error("réseau coupé"),
      { statut: 429, corps: { code: "TOO_MANY_REQUESTS", message: "Trop.", details: [] } },
      { statut: 201, corps: { reference: REFERENCE } },
    ];
    const appels = simulerApi({
      [DEPOT]: () => {
        const reponse = reponses.shift()!;
        if (reponse instanceof Error) throw reponse;
        return reponse;
      },
    });
    render(<FormulaireInscription />);
    await jusquALaFin(user);
    await envoyer(user);
    expect(await screen.findByText("L'envoi n'a pas abouti.")).toBeInTheDocument();
    expect(champ("Votre nom complet")).toHaveValue("Aline Mapendo");
    await user.click(screen.getByRole("button", { name: "Réessayer" }));
    expect(
      await screen.findByText("Trop de demandes sont parties de cette connexion."),
    ).toBeInTheDocument();
    expect(screen.queryByText("L'envoi n'a pas abouti.")).toBeNull();
    await envoyer(user);
    await titre("Votre demande est envoyée.");
    // La réponse a pu se perdre : la même saisie garde sa clé, et l'API ne garde rien
    // deux fois.
    const cles = appels.mock.calls.map(([{ entetes }]) => entetes.get("Idempotency-Key"));
    expect(cles).toHaveLength(3);
    expect(new Set(cles).size).toBe(1);
    expect(cles[0]).toMatch(/^[\w-]{16,}$/);
  });

  it("tend un piège aux robots que ni le clavier ni un lecteur d'écran n'atteignent", async () => {
    const user = userEvent.setup();
    const appels = simulerApi({
      [DEPOT]: { statut: 201, corps: { reference: REFERENCE } },
    });
    const { container } = render(<FormulaireInscription />);
    await jusquALaFin(user);
    const piege = container.querySelector<HTMLInputElement>("input[name=website]")!;
    expect(piege).toHaveAttribute("tabindex", "-1");
    expect(piege.closest("[aria-hidden=true]")).not.toBeNull();
    expect(screen.queryByRole("textbox", { name: "Laissez ce champ vide" })).toBeNull();
    await user.type(piege, "https://spam.example");
    await envoyer(user);
    await waitFor(() => expect(appels).toHaveBeenCalledOnce());
    expect(appels.mock.calls[0]![0].corps).toMatchObject({
      website: "https://spam.example",
    });
  });
});

describe("suivre sa demande", () => {
  const SUIVI: SuiviDemande = {
    reference: REFERENCE,
    status: "received",
    submitted_at: "2026-12-20T09:00:00Z",
    decided_at: null,
    reason: null,
    erased_on: null,
  };
  const TRANCHEE = { decided_at: "2026-12-24T09:00:00Z", erased_on: "2027-03-24" };
  const ouvrir = (suivi: SuiviDemande) => {
    simulerApi({ [`GET /api/school-applications/${JETON}`]: { corps: suivi } });
    render(<SuiviDemandeInscription token={JETON} />);
  };

  it("dit qu'une demande est à l'étude", async () => {
    ouvrir(SUIVI);
    await titre("Votre demande est bien arrivée.");
    expect(screen.getByText(REFERENCE)).toBeInTheDocument();
    expect(screen.getByText("le 20 décembre 2026")).toBeInTheDocument();
    expect(screen.queryByText("Motif")).toBeNull();
    expect(screen.queryByRole("link")).toBeNull();
    expect(document.body.textContent).not.toContain(JETON);
  });

  const EN_ATTENTE: SuiviDemande = {
    ...SUIVI,
    status: "on_hold",
    decided_at: TRANCHEE.decided_at,
    reason: "Quel est votre numéro d'agrément ?",
    erased_on: TRANCHEE.erased_on,
  };
  const REPONSE = `POST /api/school-applications/${JETON}/reply`;
  const repondre = (user: Utilisateur) =>
    user.click(screen.getByRole("button", { name: "Envoyer ma réponse" }));

  it("laisse répondre à une mise en attente sans rien ressaisir", async () => {
    const user = userEvent.setup();
    const appels = simulerApi({
      [`GET /api/school-applications/${JETON}`]: { corps: EN_ATTENTE },
      [REPONSE]: { corps: SUIVI },
    });
    render(<SuiviDemandeInscription token={JETON} />);
    await titre("Votre demande est en attente.");
    expect(screen.getByText("Quel est votre numéro d'agrément ?")).toBeInTheDocument();
    // Sans réponse, elle s'efface : la personne sait quand.
    const effacement = screen.getByText("Sans réponse, effacement de vos informations");
    expect(effacement.nextElementSibling).toHaveTextContent("le 24 mars 2027");
    await repondre(user);
    expect(champ("Votre réponse")).toHaveAccessibleDescription("Écrivez votre réponse.");
    expect(champ("Votre réponse")).toHaveFocus();
    expect(appels).toHaveBeenCalledOnce();
    await user.type(champ("Votre réponse"), "Agrément 114.{Enter}De mai 2019.");
    await repondre(user);
    await titre("Votre réponse est envoyée.");
    expect(screen.queryByText("Motif")).toBeNull();
    expect(screen.queryByLabelText("Votre réponse")).toBeNull();
    expect(appels.mock.calls[1]![0].corps).toEqual({
      message: "Agrément 114.\nDe mai 2019.",
    });
  });

  it("garde la réponse quand l'envoi échoue, et relit l'état si elle est déjà partie", async () => {
    const user = userEvent.setup();
    let recue = false;
    const reponses = [
      new Error("réseau coupé"),
      {
        statut: 422,
        corps: {
          code: "VALIDATION_ERROR",
          message: "La requête contient des champs invalides.",
          details: ["message : Ce texte contient un signe illisible."],
        },
      },
      { statut: 409, corps: { code: "APPLICATION_NOT_ON_HOLD", message: "Non.", details: [] } },
    ];
    simulerApi({
      [`GET /api/school-applications/${JETON}`]: () => ({
        corps: recue ? SUIVI : EN_ATTENTE,
      }),
      [REPONSE]: () => {
        const reponse = reponses.shift()!;
        if (reponse instanceof Error) {
          recue = true;
          throw reponse;
        }
        return reponse;
      },
    });
    render(<SuiviDemandeInscription token={JETON} />);
    await titre("Votre demande est en attente.");
    await user.type(champ("Votre réponse"), "Agrément 114.");
    await repondre(user);
    expect(await screen.findByText("L'envoi n'a pas abouti.")).toBeInTheDocument();
    expect(champ("Votre réponse")).toHaveValue("Agrément 114.");
    await user.click(screen.getByRole("button", { name: "Réessayer" }));
    await waitFor(() =>
      expect(champ("Votre réponse")).toHaveAccessibleDescription(
        "Ce texte contient un signe illisible.",
      ),
    );
    // La première tentative était bien arrivée : la page le dit au lieu d'une erreur.
    await repondre(user);
    await titre("Votre demande est bien arrivée.");
  });

  it("donne le motif d'un refus et le jour de l'effacement", async () => {
    ouvrir({ ...SUIVI, ...TRANCHEE, status: "refused", reason: "Il manque :\n- l'agrément" });
    await titre("Votre demande est refusée.");
    // Un motif écrit sur plusieurs lignes se lit sur plusieurs lignes.
    expect(screen.getByText(/^Il manque/)).toHaveClass("whitespace-pre-line");
    expect(screen.getByText("Effacement de vos informations")).toBeInTheDocument();
    expect(screen.getByText("le 24 décembre 2026")).toBeInTheDocument();
    expect(screen.getByText("le 24 mars 2027")).toBeInTheDocument();
  });

  it("mène une école acceptée à la connexion", async () => {
    ouvrir({ ...SUIVI, ...TRANCHEE, status: "accepted" });
    await titre("Votre école est acceptée.");
    expect(screen.getByRole("link", { name: "Aller à la connexion" })).toHaveAttribute(
      "href",
      "/connexion",
    );
  });

  it("explique un lien qui ne vaut plus, et propose de le renvoyer", async () => {
    const user = userEvent.setup();
    simulerApi({
      [`GET /api/school-applications/${JETON}`]: {
        statut: 404,
        corps: { code: "APPLICATION_NOT_FOUND", message: "Introuvable.", details: [] },
      },
    });
    render(<SuiviDemandeInscription token={JETON} />);
    await titre("Ce lien de suivi n'est plus valable.");
    expect(
      screen.getByRole("link", { name: "Déposer une nouvelle demande" }),
    ).toBeInTheDocument();
    await user.click(screen.getByRole("button", { name: "Recevoir mon lien de suivi" }));
    // Le bouton a disparu : le focus va au titre, la tabulation au premier champ.
    expect(document.activeElement).toContainElement(await titre("Suivre ma demande"));
    await user.tab();
    expect(champ("Référence")).toHaveFocus();
  });

  it("s'atteint sans lien, depuis la première étape du formulaire", async () => {
    const appels = simulerApi({});
    const { unmount } = render(<FormulaireInscription />);
    expect(screen.getByRole("link", { name: "Suivre ma demande" })).toHaveAttribute(
      "href",
      "/inscription-ecole/suivi",
    );
    unmount();
    render(<SuiviDemandeInscription token="" />);
    await titre("Suivre ma demande");
    expect(champ("Référence")).toBeInTheDocument();
    expect(appels).not.toHaveBeenCalled();
  });

  it("se relit après une coupure", async () => {
    const user = userEvent.setup();
    let coupee = true;
    simulerApi({
      [`GET /api/school-applications/${JETON}`]: () => {
        if (coupee) throw new Error("réseau coupé");
        return { corps: SUIVI };
      },
    });
    render(<SuiviDemandeInscription token={JETON} />);
    await screen.findByText("L'état de la demande n'a pas pu être lu.");
    coupee = false;
    await user.click(screen.getByRole("button", { name: "Réessayer" }));
    await titre("Votre demande est bien arrivée.");
  });
});

describe("redemander le lien de suivi", () => {
  const demander = (user: Utilisateur) =>
    user.click(screen.getByRole("button", { name: "Recevoir mon lien" }));

  it("part avec la référence et l'adresse, sans dire si la demande existe", async () => {
    const user = userEvent.setup();
    const appels = simulerApi({ [RENVOI]: { statut: 202, corps: { message: "Si…" } } });
    render(<SuiviDemandeInscription token="" />);
    await user.type(champ("Référence"), "k7qm 2xrt");
    await user.type(champ("Adresse e-mail"), " Aline@Ecole.example{Enter}");
    await titre("Regardez vos e-mails.");
    expect(screen.getByText(/^Si une demande porte cette référence/)).toBeInTheDocument();
    expect(screen.getByText(/trois fois au plus/)).toBeInTheDocument();
    expect(appels).toHaveBeenCalledOnce();
    expect(appels.mock.calls[0]![0].corps).toEqual({
      reference: "k7qm 2xrt",
      email: "aline@ecole.example",
    });
    // Recommencer garde la saisie : souvent, une lettre seule est fausse.
    await user.click(screen.getByRole("button", { name: "Recommencer" }));
    expect(document.activeElement).toContainElement(await titre("Suivre ma demande"));
    expect(champ("Référence")).toHaveValue("k7qm 2xrt");
  });

  it("montre chaque défaut sur son champ, puis ceux que trouve l'API", async () => {
    const user = userEvent.setup();
    const appels = simulerApi({
      [RENVOI]: {
        statut: 422,
        corps: {
          code: "VALIDATION_ERROR",
          message: "La requête contient des champs invalides.",
          details: ["email : L'adresse e-mail n'est pas valide."],
        },
      },
    });
    render(<SuiviDemandeInscription token="" />);
    // Zéro et O, un et I ne figurent dans aucune référence.
    await user.type(champ("Référence"), "K7QM-2XR0");
    await demander(user);
    const resume = screen
      .getByText("Le formulaire contient des erreurs.")
      .closest<HTMLElement>("[role=alert]")!;
    expect(resume).toHaveFocus();
    expect(within(resume).getAllByRole("link").map((lien) => lien.textContent)).toEqual([
      "Référence : Référence invalide. Exemple : K7QM-2XRT.",
      "Adresse e-mail : L'adresse e-mail est obligatoire.",
    ]);
    expect(appels).not.toHaveBeenCalled();

    await user.clear(champ("Référence"));
    await user.type(champ("Référence"), REFERENCE);
    // Corriger un champ ne lui prend pas le focus, même s'il reste un défaut.
    expect(champ("Référence")).toHaveFocus();
    await user.type(champ("Adresse e-mail"), "aline@ecole.example");
    await demander(user);
    expect(
      await screen.findByRole("link", {
        name: "Adresse e-mail : L'adresse e-mail n'est pas valide.",
      }),
    ).toBeInTheDocument();
    expect(appels).toHaveBeenCalledOnce();
  });

  it("garde la saisie quand l'envoi échoue, et le dit", async () => {
    const user = userEvent.setup();
    const reponses = [
      new Error("réseau coupé"),
      { statut: 429, corps: { code: "TOO_MANY_REQUESTS", message: "Trop.", details: [] } },
    ];
    simulerApi({
      [RENVOI]: () => {
        const reponse = reponses.shift()!;
        if (reponse instanceof Error) throw reponse;
        return reponse;
      },
    });
    render(<SuiviDemandeInscription token="" />);
    await user.type(champ("Référence"), REFERENCE);
    await user.type(champ("Adresse e-mail"), "aline@ecole.example");
    await demander(user);
    expect(await screen.findByText("L'envoi n'a pas abouti.")).toBeInTheDocument();
    await user.click(screen.getByRole("button", { name: "Réessayer" }));
    expect(
      await screen.findByText("Trop de demandes sont parties de cette connexion."),
    ).toBeInTheDocument();
    expect(champ("Référence")).toHaveValue(REFERENCE);
  });
});
