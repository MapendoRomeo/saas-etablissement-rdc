import * as React from "react";
import { render, screen, waitFor } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { afterEach, describe, expect, it, vi } from "vitest";
import { ActivationForm } from "@/features/auth/activation-form";
import { extraireJetonInvitation } from "@/features/auth/invitation-token";

/**
 * Activation d'invitation (US-02-01, UX-AUTH-07) : validation client miroir de
 * la politique, appel du BFF same-origin, états terminaux et pannes de
 * service. Aucune donnée réelle ; jetons et identifiants synthétiques.
 */

const JETON = "11111111-1111-1111-1111-111111111111." + "a".repeat(64);
const MOT_DE_PASSE = "NouveauMotDePasse2026!";

const BASE = {
  user_id: "u-1",
  tenant_id: "t-1",
  membership_id: "m-1",
  role_code: "ENSEIGNANT",
};

function reponse(status: number, corps: unknown): Response {
  return {
    ok: status >= 200 && status < 300,
    status,
    json: async () => corps,
  } as Response;
}

function erreurApi(
  status: number,
  code: string,
  details: string[] = [],
  requestId?: string,
): Response {
  return reponse(status, {
    code,
    message: "Message serveur brut (ne doit jamais être affiché).",
    details,
    request_id: requestId ?? null,
    trace_id: "trace-test",
  });
}

function installerFetch(...reponses: Array<Response | Error>) {
  const fetchMock = vi.fn();
  for (const element of reponses) {
    if (element instanceof Error) {
      fetchMock.mockRejectedValueOnce(element);
    } else {
      fetchMock.mockResolvedValueOnce(element);
    }
  }
  vi.stubGlobal("fetch", fetchMock);
  return fetchMock;
}

function soumettreMotDePasse(user: ReturnType<typeof userEvent.setup>, valeur: string) {
  return user
    .type(screen.getByLabelText(/^Mot de passe/), valeur)
    .then(() =>
      user.click(screen.getByRole("button", { name: "Activer mon compte" })),
    );
}

afterEach(() => {
  vi.unstubAllGlobals();
});

describe("Jeton d'invitation dans l'URL", () => {
  it("extrait et nettoie le jeton du paramètre token", () => {
    expect(extraireJetonInvitation({ token: `  ${JETON} ` })).toBe(JETON);
  });

  it("renvoie une chaîne vide si le jeton est absent ou multiple", () => {
    expect(extraireJetonInvitation({})).toBe("");
    expect(extraireJetonInvitation({ token: "" })).toBe("");
    expect(extraireJetonInvitation({ token: [JETON, JETON] })).toBe("");
  });
});

describe("ActivationForm — validation client", () => {
  it("refuse un mot de passe non conforme sans appeler le BFF", async () => {
    const fetchMock = installerFetch();
    const user = userEvent.setup();
    render(<ActivationForm token={JETON} />);

    await soumettreMotDePasse(user, "court1");

    expect(
      await screen.findByText("Le formulaire contient des erreurs."),
    ).toBeInTheDocument();
    expect(
      screen.getAllByText("Le mot de passe doit contenir au moins 12 caractères.")
        .length,
    ).toBeGreaterThan(0);
    expect(screen.getByLabelText(/^Mot de passe/)).toHaveAttribute(
      "aria-invalid",
      "true",
    );
    expect(fetchMock).not.toHaveBeenCalled();
  });

  it("affiche les règles en aide et la force pendant la saisie", async () => {
    installerFetch();
    const user = userEvent.setup();
    render(<ActivationForm token={JETON} />);

    expect(
      screen.getByText(
        "Au moins 12 caractères, avec au moins une lettre et un chiffre.",
      ),
    ).toBeInTheDocument();

    await user.type(screen.getByLabelText(/^Mot de passe/), "court1");
    expect(screen.getByText("Faible")).toBeInTheDocument();

    await user.clear(screen.getByLabelText(/^Mot de passe/));
    await user.type(screen.getByLabelText(/^Mot de passe/), MOT_DE_PASSE);
    expect(screen.getByText("Forte")).toBeInTheDocument();
  });

  it("bascule l'affichage du mot de passe", async () => {
    installerFetch();
    const user = userEvent.setup();
    render(<ActivationForm token={JETON} />);

    const champ = screen.getByLabelText(/^Mot de passe/);
    expect(champ).toHaveAttribute("type", "password");

    const bouton = screen.getByRole("button", {
      name: "Afficher le mot de passe",
    });
    await user.click(bouton);
    expect(champ).toHaveAttribute("type", "text");
    expect(bouton).toHaveAttribute("aria-pressed", "true");

    await user.click(
      screen.getByRole("button", { name: "Masquer le mot de passe" }),
    );
    expect(champ).toHaveAttribute("type", "password");
  });
});

describe("ActivationForm — succès", () => {
  it("envoie le jeton et le mot de passe au BFF et annonce un nouveau compte", async () => {
    const fetchMock = installerFetch(
      reponse(200, { ...BASE, account_created: true, password_set: true, tenant_active: true }),
    );
    const user = userEvent.setup();
    render(<ActivationForm token={JETON} />);

    await soumettreMotDePasse(user, MOT_DE_PASSE);

    expect(
      await screen.findByText("Votre compte est activé."),
    ).toBeInTheDocument();
    expect(
      screen.getByText(/le mot de passe que vous venez de définir/),
    ).toBeInTheDocument();
    expect(screen.queryByLabelText(/^Mot de passe/)).not.toBeInTheDocument();

    expect(fetchMock).toHaveBeenCalledTimes(1);
    const [url, init] = fetchMock.mock.calls[0] as [string, RequestInit];
    expect(url).toBe("/api/invitations/accept");
    expect(init.method).toBe("POST");
    expect(JSON.parse(String(init.body))).toEqual({
      token: JETON,
      password: MOT_DE_PASSE,
    });
    expect(String(init.cache)).toBe("no-store");
  });

  it("précise que le mot de passe existant reste inchangé pour un compte déjà existant", async () => {
    installerFetch(
      reponse(200, { ...BASE, account_created: false, password_set: false, tenant_active: true }),
    );
    const user = userEvent.setup();
    render(<ActivationForm token={JETON} />);

    await soumettreMotDePasse(user, MOT_DE_PASSE);

    expect(
      await screen.findByText("Votre accès à cet établissement est activé."),
    ).toBeInTheDocument();
    expect(
      screen.getByText(
        /Vous avez déjà un compte : connectez-vous avec votre mot de passe actuel\./,
      ),
    ).toBeInTheDocument();
    expect(
      screen.queryByText(/le mot de passe que vous venez de définir/),
    ).not.toBeInTheDocument();
  });

  it("retient le mot de passe choisi pour un compte existant jamais vérifié", async () => {
    installerFetch(
      reponse(200, { ...BASE, account_created: false, password_set: true, tenant_active: true }),
    );
    const user = userEvent.setup();
    render(<ActivationForm token={JETON} />);

    await soumettreMotDePasse(user, MOT_DE_PASSE);

    expect(
      await screen.findByText("Votre compte est activé."),
    ).toBeInTheDocument();
    expect(
      screen.getByText(/le mot de passe que vous venez de définir/),
    ).toBeInTheDocument();
  });

  it("dit que l'établissement n'est pas encore ouvert au lieu de proposer la connexion", async () => {
    installerFetch(
      reponse(200, { ...BASE, account_created: true, password_set: true, tenant_active: false }),
    );
    const user = userEvent.setup();
    render(<ActivationForm token={JETON} />);

    await soumettreMotDePasse(user, MOT_DE_PASSE);

    expect(await screen.findByText("Votre compte est prêt.")).toBeInTheDocument();
    expect(screen.getByText(/Votre établissement n'est pas encore ouvert/)).toBeInTheDocument();
    expect(screen.queryByRole("link", { name: "Se connecter" })).toBeNull();
    expect(screen.getByRole("link", { name: "Retour à la connexion" })).toBeInTheDocument();
  });

  it("empêche toute double soumission pendant l'envoi", async () => {
    let resoudre!: (valeur: Response) => void;
    const attente = new Promise<Response>((resolve) => {
      resoudre = resolve;
    });
    const fetchMock = vi.fn().mockReturnValue(attente);
    vi.stubGlobal("fetch", fetchMock);

    const user = userEvent.setup();
    render(<ActivationForm token={JETON} />);

    await user.type(screen.getByLabelText(/^Mot de passe/), MOT_DE_PASSE);
    await user.click(screen.getByRole("button", { name: "Activer mon compte" }));

    const boutonChargement = await screen.findByRole("button", {
      name: /Activation en cours/,
    });
    expect(boutonChargement).toBeDisabled();
    expect(boutonChargement).toHaveAttribute("aria-busy", "true");
    expect(screen.getByLabelText(/^Mot de passe/)).toBeDisabled();

    await user.click(boutonChargement);
    expect(fetchMock).toHaveBeenCalledTimes(1);

    resoudre(reponse(200, { ...BASE, account_created: true, password_set: true, tenant_active: true }));
    expect(
      await screen.findByText("Votre compte est activé."),
    ).toBeInTheDocument();
    expect(fetchMock).toHaveBeenCalledTimes(1);
  });
});

describe("ActivationForm — erreurs métier", () => {
  it("affiche un message générique sans relancer pour une invitation invalide", async () => {
    installerFetch(erreurApi(404, "INVITATION_INVALID"));
    const user = userEvent.setup();
    render(<ActivationForm token={JETON} />);

    await soumettreMotDePasse(user, MOT_DE_PASSE);

    expect(
      await screen.findByText("Cette invitation n'est pas valide."),
    ).toBeInTheDocument();
    expect(
      screen.getByText(/Demandez une nouvelle invitation à votre établissement/),
    ).toBeInTheDocument();
    expect(screen.queryByLabelText(/^Mot de passe/)).not.toBeInTheDocument();
    expect(screen.queryByText(/Message serveur brut/)).not.toBeInTheDocument();
  });

  it("refuse un compte désactivé et un établissement inactif", async () => {
    installerFetch(erreurApi(403, "ACCOUNT_DISABLED"));
    const user = userEvent.setup();
    const { unmount } = render(<ActivationForm token={JETON} />);
    await soumettreMotDePasse(user, MOT_DE_PASSE);
    expect(
      await screen.findByText("Ce compte est désactivé."),
    ).toBeInTheDocument();
    unmount();

    installerFetch(erreurApi(403, "TENANT_INACTIVE"));
    render(<ActivationForm token={JETON} />);
    await soumettreMotDePasse(user, MOT_DE_PASSE);
    expect(
      await screen.findByText("Cet établissement n'est pas actif."),
    ).toBeInTheDocument();
  });

  it("informe qu'une appartenance est déjà active", async () => {
    installerFetch(erreurApi(409, "MEMBERSHIP_ALREADY_ACTIVE"));
    const user = userEvent.setup();
    render(<ActivationForm token={JETON} />);

    await soumettreMotDePasse(user, MOT_DE_PASSE);

    expect(
      await screen.findByText(
        "Vous êtes déjà membre actif de cet établissement.",
      ),
    ).toBeInTheDocument();
  });

  it("affiche les violations de politique renvoyées par le serveur et conserve le formulaire", async () => {
    installerFetch(
      erreurApi(422, "PASSWORD_POLICY_VIOLATION", [
        "Le mot de passe doit contenir au moins un chiffre.",
      ]),
    );
    const user = userEvent.setup();
    render(<ActivationForm token={JETON} />);

    await soumettreMotDePasse(user, MOT_DE_PASSE);

    expect(
      await screen.findByText("Le formulaire contient des erreurs."),
    ).toBeInTheDocument();
    expect(
      screen.getAllByText(
        "Le mot de passe doit contenir au moins un chiffre.",
      ).length,
    ).toBeGreaterThan(0);
    expect(screen.getByLabelText(/^Mot de passe/)).toHaveAttribute(
      "aria-invalid",
      "true",
    );
    // La saisie est conservée pour correction.
    expect(screen.getByLabelText(/^Mot de passe/)).toHaveValue(MOT_DE_PASSE);
  });
});

describe("ActivationForm — pannes de service", () => {
  it("propose de réessayer après une erreur réseau puis réussit", async () => {
    const fetchMock = installerFetch(
      new Error("hors ligne"),
      reponse(200, { ...BASE, account_created: true, password_set: true, tenant_active: true }),
    );
    const user = userEvent.setup();
    render(<ActivationForm token={JETON} />);

    await soumettreMotDePasse(user, MOT_DE_PASSE);

    expect(
      await screen.findByText("L'action n'a pas pu aboutir."),
    ).toBeInTheDocument();
    // La saisie est conservée pendant la panne.
    expect(screen.getByLabelText(/^Mot de passe/)).toHaveValue(MOT_DE_PASSE);

    await user.click(screen.getByRole("button", { name: "Réessayer" }));

    expect(
      await screen.findByText("Votre compte est activé."),
    ).toBeInTheDocument();
    expect(fetchMock).toHaveBeenCalledTimes(2);
  });

  it("affiche la référence copiable fournie par le serveur", async () => {
    installerFetch(
      erreurApi(503, "SERVICE_UNAVAILABLE", [], "req_test_123"),
    );
    const user = userEvent.setup();
    render(<ActivationForm token={JETON} />);

    await soumettreMotDePasse(user, MOT_DE_PASSE);

    expect(await screen.findByText("req_test_123")).toBeInTheDocument();
    await waitFor(() =>
      expect(
        screen.getByRole("button", { name: "Réessayer" }),
      ).toBeInTheDocument(),
    );
  });
});
