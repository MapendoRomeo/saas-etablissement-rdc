import { screen, waitFor, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { afterEach, describe, expect, it, vi } from "vitest";
import { ConfigurationMfa } from "@/features/auth/configuration-mfa";
import { LienRemplacement } from "@/features/auth/lien-remplacement";
import { VerificationMfa } from "@/features/auth/verification-mfa";
import { MonCompte } from "@/features/compte/mon-compte";
import { enregistrerDefiMfa } from "@/lib/auth/mfa";
import { rendreEcran, simulerApi, type ReponsesApi } from "../aide/ecran";

/**
 * Sécurité de son compte : changer son mot de passe (FR-AUTH-005), compter et
 * renouveler ses codes de secours, remplacer son second facteur depuis une session
 * ou par le lien du support (US-02-08). Données synthétiques.
 */

const { naviguerMock } = vi.hoisted(() => ({ naviguerMock: vi.fn() }));

vi.mock("@/lib/navigation", () => ({ naviguerVers: naviguerMock }));

const EMAIL = "direction@ecole.test";
const ANCIEN = "AncienFleuve2026";
const NOUVEAU = "NouveauFleuve2026";
const CODES = Array.from({ length: 10 }, (_, rang) => `AAAA${rang}-BBBB${rang}`);
const ECOLE = { membership_id: "m-1", tenant_id: "t-1", tenant_name: "Institut Lumière" };
const CLE = "JBSWY3DPEHPK3PXPJBSWY3DPEHPK3PXP";
const ENROLEMENT = {
  corps: {
    manual_key: CLE,
    otpauth_uri: `otpauth://totp/Saas:direction?secret=${CLE}`,
    issuer: "Saas Établissement",
    account_name: EMAIL,
  },
};
const TICKET = {
  corps: {
    mfa_enrollment_required: true,
    mfa_enrollment_ticket: "ticket-court",
    mfa_enrollment_expires_in: 600,
    user_id: "u-1",
    email: EMAIL,
  },
};
const CONFIRMEE = { corps: { verified: true, expires_in: 300 } };

const refus = (statut: number, code: string, entetes: Record<string, string> = {}) =>
  new Response(
    JSON.stringify({ code, message: "Message brut du serveur.", details: [] }),
    { status: statut, headers: { "Content-Type": "application/json", ...entetes } },
  );
const etatMfa = (restants: number, actif = true) => ({
  corps: { mfa_enabled: actif, mfa_required: false, recovery_codes_remaining: restants },
});

type Reponse = ReturnType<Extract<ReponsesApi[string], (...appel: never[]) => unknown>>;

/** La demande est partie, la réponse n'arrive pas : le serveur a peut-être tout fait. */
const reseauCoupe = (): Reponse => {
  throw new TypeError("Failed to fetch");
};

/** Réponses successives d'une même route ; la dernière se répète. */
function suite(...reponses: (() => Reponse)[]): () => Reponse {
  let rang = 0;
  return () => reponses[Math.min(rang++, reponses.length - 1)]!();
}

const MON_COMPTE: ReponsesApi = {
  "GET /api/auth/mfa": () => etatMfa(8),
  "GET /api/auth/session": () => ({
    corps: { user_id: "u-1", email: EMAIL, tenant: ECOLE, memberships: [ECOLE] },
  }),
  "GET /api/auth/sessions": () => ({ corps: { sessions: [] } }),
};

const corpsDe = (appels: ReturnType<typeof simulerApi>, chemin: string) =>
  appels.mock.calls
    .map(([appel]) => appel)
    .filter((appel) => appel.chemin === chemin)
    .map((appel) => appel.corps);

async function donnerUnCode(
  user: ReturnType<typeof userEvent.setup>,
  titre = "Confirmer votre identité",
) {
  const dialogue = await screen.findByRole("dialog", { name: titre });
  // Le mot de passe seul ne suffit pas : il n'est pas proposé.
  expect(
    within(dialogue).queryByRole("button", { name: "Utiliser mon mot de passe" }),
  ).not.toBeInTheDocument();
  await user.type(within(dialogue).getByLabelText(/^Code à 6 chiffres/), "123456");
  await user.click(within(dialogue).getByRole("button", { name: "Confirmer" }));
}

afterEach(() => {
  vi.unstubAllGlobals();
  naviguerMock.mockReset();
  window.sessionStorage.clear();
});

describe("adresse jamais vérifiée (UX-AUTH-06)", () => {
  it("propose le lien de vérification, et l'envoie", async () => {
    const appels = simulerApi({
      ...MON_COMPTE,
      "POST /api/auth/resend-verification": { corps: { sent: true } },
    });
    const user = userEvent.setup({ delay: null });
    rendreEcran(<MonCompte />, {
      session: { user: { id: "u-1", email: EMAIL, email_verified: false } },
    });
    expect(
      await screen.findByText("Votre adresse e-mail n'est pas encore vérifiée"),
    ).toBeInTheDocument();
    await user.click(
      screen.getByRole("button", { name: "Recevoir un lien de vérification" }),
    );
    expect(
      await screen.findByText("Lien de vérification demandé"),
    ).toBeInTheDocument();
    expect(corpsDe(appels, "/api/auth/resend-verification")).toEqual([
      { email: EMAIL },
    ]);
  });

  it.each([true, undefined])("n'en parle pas si elle l'est (%s)", async (verifiee) => {
    simulerApi(MON_COMPTE);
    rendreEcran(<MonCompte />, {
      session: { user: { id: "u-1", email: EMAIL, email_verified: verifiee } },
    });
    await screen.findByRole("button", { name: "Changer mon mot de passe" });
    expect(screen.queryByText(/n'est pas encore vérifiée/)).not.toBeInTheDocument();
  });
});

describe("changer son mot de passe", () => {
  async function ouvrir(user: ReturnType<typeof userEvent.setup>, reponses: ReponsesApi) {
    const appels = simulerApi({ ...MON_COMPTE, ...reponses });
    rendreEcran(<MonCompte />);
    await user.click(await screen.findByRole("button", { name: "Changer mon mot de passe" }));
    const panneau = await screen.findByRole("dialog", { name: "Changer mon mot de passe" });
    const saisir = async (actuel: string, nouveau: string) => {
      const champs = [
        [/^Mot de passe actuel/, actuel],
        [/^Nouveau mot de passe/, nouveau],
      ] as const;
      for (const [libelle, valeur] of champs) {
        const champ = within(panneau).getByLabelText(libelle);
        await user.clear(champ);
        await user.click(champ);
        await user.paste(valeur);
      }
      await user.click(
        within(panneau).getByRole("button", { name: "Changer mon mot de passe" }),
      );
    };
    return { appels, panneau, saisir };
  }

  it("déconnecte les autres appareils, le dit, et relit leur liste", async () => {
    const user = userEvent.setup({ delay: null });
    const { appels, panneau, saisir } = await ouvrir(user, {
      "POST /api/auth/change-password": { corps: { changed: true, sessions_revoked: 2 } },
    });
    expect(
      within(panneau).getByText(
        "Au moins 12 caractères, avec au moins une lettre et un chiffre.",
      ),
    ).toBeInTheDocument();
    await saisir(ANCIEN, NOUVEAU);

    expect(await screen.findByText("Votre mot de passe est changé.")).toBeInTheDocument();
    expect(screen.getByText("Vos 2 autres appareils sont déconnectés.")).toBeInTheDocument();
    await waitFor(() => expect(screen.queryByRole("dialog")).not.toBeInTheDocument());
    expect(corpsDe(appels, "/api/auth/change-password")).toEqual([
      { current_password: ANCIEN, new_password: NOUVEAU },
    ]);
    await waitFor(() => expect(corpsDe(appels, "/api/auth/sessions")).toHaveLength(2));
  });

  it("refuse sur place un mot de passe hors des règles ou inchangé", async () => {
    const user = userEvent.setup({ delay: null });
    const { appels, panneau, saisir } = await ouvrir(user, {});
    await saisir(ANCIEN, "court1");
    expect(
      await within(panneau).findByText("Le mot de passe doit contenir au moins 12 caractères."),
    ).toBeInTheDocument();
    await saisir(ANCIEN, ANCIEN);
    expect(
      await within(panneau).findByText("Choisissez un mot de passe différent de l'actuel."),
    ).toBeInTheDocument();
    expect(corpsDe(appels, "/api/auth/change-password")).toEqual([]);
  });

  it("demande aussi un code à un compte à second facteur, sans rien ressaisir", async () => {
    const user = userEvent.setup({ delay: null });
    const { appels, saisir } = await ouvrir(user, {
      "POST /api/auth/change-password": suite(
        () => refus(401, "STEP_UP_REQUIRED"),
        () => ({ corps: { changed: true, sessions_revoked: 0 } }),
      ),
      "POST /api/auth/step-up": CONFIRMEE,
    });
    await saisir(ANCIEN, NOUVEAU);
    await donnerUnCode(user);

    expect(await screen.findByText("Votre mot de passe est changé.")).toBeInTheDocument();
    expect(corpsDe(appels, "/api/auth/step-up")).toEqual([
      { code: "123456", action: "password.change" },
    ]);
    const envois = corpsDe(appels, "/api/auth/change-password");
    expect(envois).toHaveLength(2);
    expect(envois[1]).toEqual(envois[0]);
  });

  it("dit que le mot de passe a sans doute changé quand la réponse s'est perdue", async () => {
    const user = userEvent.setup({ delay: null });
    const { panneau, saisir } = await ouvrir(user, {
      "POST /api/auth/change-password": suite(reseauCoupe, () =>
        refus(422, "CURRENT_PASSWORD_INVALID"),
      ),
    });
    await saisir(ANCIEN, NOUVEAU);
    await user.click(await within(panneau).findByRole("button", { name: "Réessayer" }));
    expect(
      await within(panneau).findByText(
        "Il a sans doute déjà changé : reconnectez-vous avec le nouveau.",
      ),
    ).toBeInTheDocument();
  });

  it("dit que le mot de passe actuel est faux, puis combien de temps attendre", async () => {
    const user = userEvent.setup({ delay: null });
    const { panneau, saisir } = await ouvrir(user, {
      "POST /api/auth/change-password": suite(
        () => refus(422, "CURRENT_PASSWORD_INVALID"),
        () => refus(429, "TOO_MANY_ATTEMPTS", { "Retry-After": "30" }),
      ),
    });
    await saisir("PasLeBonFleuve2026", NOUVEAU);
    expect(
      await within(panneau).findByText("Ce n'est pas votre mot de passe actuel."),
    ).toBeInTheDocument();
    await saisir("PasLeBonFleuve2026", NOUVEAU);
    expect(await within(panneau).findByText("Trop d'essais.")).toBeInTheDocument();
    expect(within(panneau).getByText("Réessayez dans 30 secondes.")).toBeInTheDocument();
    expect(screen.queryByText("Message brut du serveur.")).not.toBeInTheDocument();
  });
});

describe("codes de secours", () => {
  it("se recomptent après un changement de mot de passe, qui a pu en coûter un", async () => {
    simulerApi({
      ...MON_COMPTE,
      "GET /api/auth/mfa": suite(() => etatMfa(3), () => etatMfa(2)),
      "POST /api/auth/change-password": { corps: { changed: true, sessions_revoked: 0 } },
    });
    const user = userEvent.setup({ delay: null });
    rendreEcran(<MonCompte />);
    expect(await screen.findByText("Il vous reste 3 codes de secours.")).toBeInTheDocument();
    await user.click(screen.getByRole("button", { name: "Changer mon mot de passe" }));
    const panneau = await screen.findByRole("dialog", { name: "Changer mon mot de passe" });
    await user.type(within(panneau).getByLabelText(/^Mot de passe actuel/), ANCIEN);
    await user.type(within(panneau).getByLabelText(/^Nouveau mot de passe/), NOUVEAU);
    await user.click(within(panneau).getByRole("button", { name: "Changer mon mot de passe" }));
    expect(await screen.findByText("Il vous reste 2 codes de secours.")).toBeInTheDocument();
  });

  it.each([
    [3, "Il vous reste 3 codes de secours.", false],
    [2, "Il vous reste 2 codes de secours.", true],
    [1, "Il vous reste 1 code de secours.", true],
    [0, "Il ne vous reste aucun code de secours.", true],
  ])("avec %i code(s) : « %s », avertissement %s", async (restants, phrase, avertit) => {
    simulerApi({ ...MON_COMPTE, "GET /api/auth/mfa": () => etatMfa(restants) });
    rendreEcran(<MonCompte />);
    expect(await screen.findByText(phrase)).toBeInTheDocument();
    const avis = screen.queryByText("Créez dix nouveaux codes de secours.");
    if (avertit) expect(avis).toBeInTheDocument();
    else expect(avis).not.toBeInTheDocument();
  });

  it("en crée dix nouveaux contre un code, montrés une seule fois", async () => {
    const appels = simulerApi({
      ...MON_COMPTE,
      "GET /api/auth/mfa": suite(() => etatMfa(1), () => etatMfa(10)),
      "POST /api/auth/step-up": CONFIRMEE,
      "POST /api/auth/mfa/recovery-codes": { corps: { recovery_codes: CODES } },
    });
    const user = userEvent.setup({ delay: null });
    rendreEcran(<MonCompte />);
    await user.click(await screen.findByRole("button", { name: "Créer dix nouveaux codes" }));
    await donnerUnCode(user, "Créer dix nouveaux codes");

    const dialogue = await screen.findByRole("dialog", {
      name: "Vos nouveaux codes de secours",
    });
    const liste = within(dialogue).getByRole("list", { name: "Codes de secours" });
    expect(within(liste).getAllByRole("listitem").map((code) => code.textContent)).toEqual(CODES);
    await user.keyboard("{Escape}");
    expect(dialogue).toBeInTheDocument();
    await user.click(within(dialogue).getByRole("button", { name: "J'ai enregistré mes codes" }));

    expect(await screen.findByText("Il vous reste 10 codes de secours.")).toBeInTheDocument();
    expect(screen.queryByText(CODES[0]!)).not.toBeInTheDocument();
    expect(corpsDe(appels, "/api/auth/step-up")).toEqual([
      { code: "123456", action: "mfa.recovery_codes" },
    ]);
  });

  it("n'affirme rien quand la réponse se perd, et recompte ce qui reste", async () => {
    simulerApi({
      ...MON_COMPTE,
      "GET /api/auth/mfa": suite(() => etatMfa(3), reseauCoupe, () => etatMfa(10)),
      "POST /api/auth/step-up": CONFIRMEE,
      "POST /api/auth/mfa/recovery-codes": reseauCoupe,
    });
    const user = userEvent.setup({ delay: null });
    rendreEcran(<MonCompte />);
    await user.click(await screen.findByRole("button", { name: "Créer dix nouveaux codes" }));
    await donnerUnCode(user, "Créer dix nouveaux codes");

    // Le réseau reste coupé : l'avis demeure, même si le compte ne se relit pas.
    const reessayer = await screen.findByRole("button", { name: "Réessayer" });
    expect(
      screen.getByText("Vos nouveaux codes n'ont pas pu s'afficher."),
    ).toBeInTheDocument();
    await user.click(reessayer);
    expect(await screen.findByText("Il vous reste 10 codes de secours.")).toBeInTheDocument();
    expect(
      screen.getByText("Vos nouveaux codes n'ont pas pu s'afficher."),
    ).toBeInTheDocument();
    expect(screen.getByText(/les anciens ne servent alors plus/)).toBeInTheDocument();
    expect(screen.queryByText(/les anciens servent toujours/)).not.toBeInTheDocument();
  });

  it("dit quoi faire à qui n'a plus ni téléphone ni code", async () => {
    enregistrerDefiMfa({
      mfa_ticket: "ticket-defi",
      mfa_expires_in: 300,
      user_id: "u-1",
      email: EMAIL,
    });
    const user = userEvent.setup({ delay: null });
    rendreEcran(<VerificationMfa />);
    await user.click(await screen.findByText("Je n'ai plus accès à mes codes"));
    expect(screen.getByText(/contactez le support de la plateforme/)).toBeVisible();
  });
});

describe("remplacer son second facteur", () => {
  async function confirmerLeNouveau(user: ReturnType<typeof userEvent.setup>) {
    await user.type(await screen.findByLabelText(/^Code à 6 chiffres/), "654321");
    await user.click(screen.getByRole("button", { name: "Remplacer mon second facteur" }));
    expect(await screen.findByText("Votre second facteur est remplacé.")).toBeInTheDocument();
    const liste = screen.getByRole("list", { name: "Codes de secours" });
    expect(within(liste).getAllByRole("listitem")).toHaveLength(10);
    await user.click(
      screen.getByRole("button", { name: "J'ai enregistré mes codes — continuer" }),
    );
  }

  it("se propose depuis « Mon compte »", async () => {
    simulerApi(MON_COMPTE);
    const user = userEvent.setup({ delay: null });
    rendreEcran(<MonCompte />);
    await user.click(
      await screen.findByRole("button", { name: "Remplacer mon second facteur" }),
    );
    expect(naviguerMock).toHaveBeenCalledWith("/mfa/remplacement");
  });

  it("demande d'abord un code, et garde l'ancien jusqu'à la confirmation du nouveau", async () => {
    const appels = simulerApi({
      "GET /api/auth/mfa": () => etatMfa(8),
      "POST /api/auth/mfa/enroll": suite(
        () => refus(401, "STEP_UP_REQUIRED"),
        () => ENROLEMENT,
      ),
      "POST /api/auth/step-up": CONFIRMEE,
      "POST /api/auth/mfa/confirm": { corps: { enabled: true, recovery_codes: CODES } },
    });
    const user = userEvent.setup({ delay: null });
    rendreEcran(<ConfigurationMfa remplacement />);
    const preparer = await screen.findByRole("button", {
      name: "Préparer le nouveau second facteur",
    });
    expect(
      screen.getByText(/Votre second facteur actuel sert tant que le nouveau n'est pas confirmé/),
    ).toBeInTheDocument();
    await user.click(preparer);
    await donnerUnCode(user);
    await confirmerLeNouveau(user);

    expect(corpsDe(appels, "/api/auth/mfa/enroll")).toEqual([{ replace: true }, { replace: true }]);
    expect(corpsDe(appels, "/api/auth/mfa/confirm")).toEqual([{ code: "654321", replace: true }]);
    expect(naviguerMock).toHaveBeenCalledWith("/compte");
  });

  async function perdreLaReponse(ensuite: [number, string], remplacement: boolean) {
    simulerApi({
      "GET /api/auth/mfa": () => etatMfa(8, remplacement),
      "POST /api/auth/mfa/enroll": ENROLEMENT,
      "POST /api/auth/mfa/confirm": suite(reseauCoupe, () => refus(...ensuite)),
    });
    const user = userEvent.setup({ delay: null });
    rendreEcran(<ConfigurationMfa remplacement={remplacement} />);
    await user.click(
      await screen.findByRole("button", {
        name: remplacement
          ? "Préparer le nouveau second facteur"
          : "Configurer l'authentification multifacteur",
      }),
    );
    await user.type(await screen.findByLabelText(/^Code à 6 chiffres/), "654321");
    await user.click(
      screen.getByRole("button", {
        name: remplacement
          ? "Remplacer mon second facteur"
          : "Activer l'authentification multifacteur",
      }),
    );
    await user.click(await screen.findByRole("button", { name: "Réessayer" }));
    return user;
  }

  it("ne dit pas que l'ancien sert encore quand la réponse s'est perdue", async () => {
    const user = await perdreLaReponse([404, "MFA_ENROLLMENT_NOT_FOUND"], true);
    expect(
      await screen.findByText("Votre nouveau second facteur sert sans doute déjà."),
    ).toBeInTheDocument();
    expect(screen.getByText(/créez dix nouveaux codes de secours/)).toBeInTheDocument();
    expect(screen.queryByText(/second facteur actuel sert toujours/)).not.toBeInTheDocument();
    await user.click(screen.getByRole("button", { name: "Se reconnecter" }));
    expect(naviguerMock).toHaveBeenCalledWith("/connexion");
  });

  it("dit aussi, après une activation, que les codes de secours n'ont pas été vus", async () => {
    await perdreLaReponse([409, "MFA_ALREADY_ENABLED"], false);
    expect(await screen.findByText("Votre second facteur est actif.")).toBeInTheDocument();
    expect(screen.getByText(/créez dix nouveaux codes de secours/)).toBeInTheDocument();
  });

  it("dit que l'ancien sert toujours quand le quart d'heure est passé", async () => {
    simulerApi({
      "GET /api/auth/mfa": () => etatMfa(8),
      "POST /api/auth/mfa/enroll": ENROLEMENT,
      "POST /api/auth/mfa/confirm": () => refus(404, "MFA_ENROLLMENT_NOT_FOUND"),
    });
    const user = userEvent.setup({ delay: null });
    rendreEcran(<ConfigurationMfa remplacement />);
    await user.click(
      await screen.findByRole("button", { name: "Préparer le nouveau second facteur" }),
    );
    await user.type(await screen.findByLabelText(/^Code à 6 chiffres/), "654321");
    await user.click(screen.getByRole("button", { name: "Remplacer mon second facteur" }));
    expect(
      await screen.findByText("Votre second facteur actuel sert toujours."),
    ).toBeInTheDocument();
  });

  it("n'a rien à remplacer sur un compte sans second facteur", async () => {
    simulerApi({ "GET /api/auth/mfa": () => etatMfa(0, false) });
    rendreEcran(<ConfigurationMfa remplacement />);
    expect(
      await screen.findByText("Aucun second facteur n'est actif sur ce compte."),
    ).toBeInTheDocument();
    expect(screen.getByRole("link", { name: "Activer un second facteur" })).toHaveAttribute(
      "href",
      "/mfa/configuration",
    );
  });

  it("par le lien du support : le mot de passe, puis le nouveau second facteur", async () => {
    const appels = simulerApi({
      "POST /api/auth/mfa/replacement": suite(
        () => refus(401, "INVALID_CREDENTIALS"),
        () => TICKET,
      ),
      "POST /api/auth/mfa/enroll": ENROLEMENT,
      "POST /api/auth/mfa/confirm": {
        corps: {
          enabled: true,
          recovery_codes: CODES,
          selection_required: false,
          user_id: "u-1",
          email: EMAIL,
          tenant: ECOLE,
          memberships: [ECOLE],
        },
      },
    });
    const user = userEvent.setup({ delay: null });
    rendreEcran(<LienRemplacement token="jeton-du-lien" />);
    const continuer = screen.getByRole("button", { name: "Continuer" });
    await user.type(screen.getByLabelText(/^Mot de passe/), "PasLeBonFleuve2026");
    await user.click(continuer);
    expect(await screen.findByText("Mot de passe incorrect.")).toBeInTheDocument();
    await user.clear(screen.getByLabelText(/^Mot de passe/));
    await user.type(screen.getByLabelText(/^Mot de passe/), ANCIEN);
    await user.click(continuer);

    await user.click(
      await screen.findByRole("button", { name: "Préparer le nouveau second facteur" }),
    );
    await confirmerLeNouveau(user);
    expect(corpsDe(appels, "/api/auth/mfa/replacement")[1]).toEqual({
      token: "jeton-du-lien",
      password: ANCIEN,
    });
    expect(corpsDe(appels, "/api/auth/mfa/enroll")).toEqual([
      { enrollment_ticket: "ticket-court" },
    ]);
    expect(corpsDe(appels, "/api/auth/mfa/confirm")).toEqual([
      { code: "654321", enrollment_ticket: "ticket-court" },
    ]);
    expect(naviguerMock).toHaveBeenCalledWith("/espace");
  });

  it.each([
    ["MFA_REPLACEMENT_LINK_EXPIRED", 410, "Ce lien a expiré."],
    ["MFA_REPLACEMENT_LINK_INVALID", 404, "Ce lien n'est plus valable."],
  ])("explique un lien refusé (%s)", async (code, statut, titre) => {
    simulerApi({ "POST /api/auth/mfa/replacement": () => refus(statut, code) });
    const user = userEvent.setup({ delay: null });
    rendreEcran(<LienRemplacement token="jeton-du-lien" />);
    await user.type(screen.getByLabelText(/^Mot de passe/), ANCIEN);
    await user.click(screen.getByRole("button", { name: "Continuer" }));
    expect(await screen.findByText(titre)).toBeInTheDocument();
    expect(screen.getByRole("link", { name: "Retour à la connexion" })).toBeInTheDocument();
  });
});
