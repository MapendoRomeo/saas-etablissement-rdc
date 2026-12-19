import * as React from "react";
import { render, screen } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { afterEach, describe, expect, it, vi } from "vitest";
import { MotDePasseOublieForm } from "@/features/auth/mot-de-passe-oublie";
import { ReinitialisationMotDePasse } from "@/features/auth/reinitialisation-mot-de-passe";
import { extraireJetonReinitialisation } from "@/features/auth/invitation-token";

/**
 * Réinitialisation de mot de passe (US-02-07, UX-AUTH-05) : demande avec
 * réponse générique sans énumération, définition du nouveau mot de passe avec
 * validation client miroir de la politique serveur, états succès / lien expiré
 * / lien invalide / jeton absent, et reprise après panne. Aucune donnée réelle ;
 * jetons, identifiants et adresses synthétiques.
 */

const JETON = "c".repeat(64);
const MOT_DE_PASSE = "MotDePasse2026!";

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

afterEach(() => {
  vi.unstubAllGlobals();
});

describe("Jeton de réinitialisation dans l'URL", () => {
  it("extrait et nettoie le jeton du paramètre token", () => {
    expect(extraireJetonReinitialisation({ token: `  ${JETON} ` })).toBe(JETON);
  });

  it("renvoie une chaîne vide si le jeton est absent ou multiple", () => {
    expect(extraireJetonReinitialisation({})).toBe("");
    expect(extraireJetonReinitialisation({ token: "" })).toBe("");
    expect(extraireJetonReinitialisation({ token: [JETON, JETON] })).toBe("");
  });
});

describe("MotDePasseOublieForm — demande de lien", () => {
  it("refuse une adresse invalide sans appeler le BFF", async () => {
    const fetchMock = installerFetch();
    const user = userEvent.setup();
    render(<MotDePasseOublieForm />);

    await user.type(screen.getByLabelText(/^Adresse e-mail/), "pas-un-email");
    await user.click(screen.getByRole("button", { name: "Envoyer le lien" }));

    expect(
      await screen.findByText("Le formulaire contient des erreurs."),
    ).toBeInTheDocument();
    expect(
      screen.getAllByText("L'adresse e-mail n'est pas valide.").length,
    ).toBeGreaterThan(0);
    expect(fetchMock).not.toHaveBeenCalled();
  });

  it("envoie l'adresse normalisée et affiche une confirmation générique", async () => {
    const fetchMock = installerFetch(
      reponse(202, {
        message:
          "Si un compte correspond à cette adresse, un e-mail de réinitialisation a été envoyé.",
      }),
    );
    const user = userEvent.setup();
    render(<MotDePasseOublieForm />);

    await user.type(
      screen.getByLabelText(/^Adresse e-mail/),
      "  NON-VERIFIE@Example.Rdc ",
    );
    await user.click(screen.getByRole("button", { name: "Envoyer le lien" }));

    expect(await screen.findByText("Demande envoyée.")).toBeInTheDocument();
    expect(
      screen.getByText(
        /Si un compte correspond à cette adresse, un e-mail de réinitialisation a été envoyé\./,
      ),
    ).toBeInTheDocument();
    const lien = screen.getByRole("link", { name: "Retour à la connexion" });
    expect(lien).toHaveAttribute("href", "/connexion");
    expect(screen.queryByText(/Message serveur brut/)).not.toBeInTheDocument();

    expect(fetchMock).toHaveBeenCalledTimes(1);
    const [url, init] = fetchMock.mock.calls[0] as [string, RequestInit];
    expect(url).toBe("/api/auth/request-password-reset");
    expect(init.method).toBe("POST");
    expect(JSON.parse(String(init.body))).toEqual({
      email: "non-verifie@example.rdc",
    });
    expect(String(init.cache)).toBe("no-store");
  });

  it("signale une erreur de validation serveur dans le champ", async () => {
    installerFetch(
      erreurApi(422, "VALIDATION_ERROR", [
        "L'adresse e-mail est invalide.",
      ]),
    );
    const user = userEvent.setup();
    render(<MotDePasseOublieForm />);

    await user.type(
      screen.getByLabelText(/^Adresse e-mail/),
      "enseignant@example.rdc",
    );
    await user.click(screen.getByRole("button", { name: "Envoyer le lien" }));

    expect(
      (await screen.findAllByText("L'adresse e-mail est invalide.")).length,
    ).toBeGreaterThan(0);
    expect(screen.queryByText(/Message serveur brut/)).not.toBeInTheDocument();
    expect(screen.getByLabelText(/^Adresse e-mail/)).toHaveValue(
      "enseignant@example.rdc",
    );
  });

  it("permet de réessayer après une panne sans perdre la saisie", async () => {
    const fetchMock = installerFetch(
      new Error("ECONNREFUSED"),
      reponse(202, { message: "générique" }),
    );
    const user = userEvent.setup();
    render(<MotDePasseOublieForm />);

    await user.type(
      screen.getByLabelText(/^Adresse e-mail/),
      "enseignant@example.rdc",
    );
    await user.click(screen.getByRole("button", { name: "Envoyer le lien" }));

    expect(
      await screen.findByText("L'action n'a pas pu aboutir."),
    ).toBeInTheDocument();
    expect(screen.getByLabelText(/^Adresse e-mail/)).toHaveValue(
      "enseignant@example.rdc",
    );

    await user.click(screen.getByRole("button", { name: "Réessayer" }));

    expect(await screen.findByText("Demande envoyée.")).toBeInTheDocument();
    expect(fetchMock).toHaveBeenCalledTimes(2);
  });
});

describe("ReinitialisationMotDePasse — jeton absent", () => {
  it("affiche le lien invalide sans appeler le BFF et propose un nouveau lien", () => {
    const fetchMock = installerFetch();

    render(<ReinitialisationMotDePasse token="" />);

    expect(
      screen.getByText("Ce lien de réinitialisation n'est pas valide."),
    ).toBeInTheDocument();
    expect(
      screen.getByRole("link", { name: "Demander un nouveau lien" }),
    ).toHaveAttribute("href", "/mot-de-passe-oublie");
    expect(
      screen.getByRole("link", { name: "Retour à la connexion" }),
    ).toHaveAttribute("href", "/connexion");
    expect(
      screen.queryByRole("button", { name: "Définir le mot de passe" }),
    ).not.toBeInTheDocument();
    expect(fetchMock).not.toHaveBeenCalled();
  });
});

describe("ReinitialisationMotDePasse — nouveau mot de passe", () => {
  it("valide la politique côté client avant tout appel", async () => {
    const fetchMock = installerFetch();
    const user = userEvent.setup();
    render(<ReinitialisationMotDePasse token={JETON} />);

    await user.type(
      screen.getByLabelText(/^Nouveau mot de passe/),
      "court",
    );
    await user.click(
      screen.getByRole("button", { name: "Définir le mot de passe" }),
    );

    expect(
      await screen.findByText("Le formulaire contient des erreurs."),
    ).toBeInTheDocument();
    expect(
      screen.getAllByText(
        /Le mot de passe doit contenir au moins 12 caractères\./,
      ).length,
    ).toBeGreaterThan(0);
    expect(
      screen.getAllByText(
        /Le mot de passe doit contenir au moins un chiffre\./,
      ).length,
    ).toBeGreaterThan(0);
    expect(fetchMock).not.toHaveBeenCalled();
  });

  it("bascule l'affichage et indique la force du mot de passe", async () => {
    installerFetch();
    const user = userEvent.setup();
    render(<ReinitialisationMotDePasse token={JETON} />);

    const champ = screen.getByLabelText(/^Nouveau mot de passe/);
    expect(champ).toHaveAttribute("type", "password");
    expect(champ).toHaveAttribute("autocomplete", "new-password");

    await user.type(champ, MOT_DE_PASSE);
    expect(screen.getByText(/Force du mot de passe/)).toBeInTheDocument();
    expect(screen.getByText("Moyenne")).toBeInTheDocument();

    const bouton = screen.getByRole("button", {
      name: "Afficher le mot de passe",
    });
    await user.click(bouton);
    expect(champ).toHaveAttribute("type", "text");
    expect(bouton).toHaveAttribute("aria-pressed", "true");
  });

  it("envoie le jeton et le mot de passe au BFF puis annonce le succès", async () => {
    const fetchMock = installerFetch(reponse(200, { reset: true }));
    const user = userEvent.setup();
    render(<ReinitialisationMotDePasse token={JETON} />);

    await user.type(
      screen.getByLabelText(/^Nouveau mot de passe/),
      MOT_DE_PASSE,
    );
    await user.click(
      screen.getByRole("button", { name: "Définir le mot de passe" }),
    );

    expect(
      await screen.findByText("Votre mot de passe est réinitialisé."),
    ).toBeInTheDocument();
    expect(screen.getByRole("link", { name: "Se connecter" })).toHaveAttribute(
      "href",
      "/connexion",
    );

    expect(fetchMock).toHaveBeenCalledTimes(1);
    const [url, init] = fetchMock.mock.calls[0] as [string, RequestInit];
    expect(url).toBe("/api/auth/reset-password");
    expect(init.method).toBe("POST");
    expect(JSON.parse(String(init.body))).toEqual({
      token: JETON,
      password: MOT_DE_PASSE,
    });
    expect(String(init.cache)).toBe("no-store");
  });

  it("affiche le lien expiré et propose d'en demander un nouveau", async () => {
    installerFetch(erreurApi(410, "PASSWORD_RESET_TOKEN_EXPIRED"));
    const user = userEvent.setup();
    render(<ReinitialisationMotDePasse token={JETON} />);

    await user.type(
      screen.getByLabelText(/^Nouveau mot de passe/),
      MOT_DE_PASSE,
    );
    await user.click(
      screen.getByRole("button", { name: "Définir le mot de passe" }),
    );

    expect(
      await screen.findByText("Ce lien de réinitialisation a expiré."),
    ).toBeInTheDocument();
    expect(
      screen.getByRole("link", { name: "Demander un nouveau lien" }),
    ).toHaveAttribute("href", "/mot-de-passe-oublie");
    expect(screen.queryByText(/Message serveur brut/)).not.toBeInTheDocument();
  });

  it("affiche le lien invalide ou déjà utilisé", async () => {
    installerFetch(erreurApi(404, "PASSWORD_RESET_TOKEN_INVALID"));
    const user = userEvent.setup();
    render(<ReinitialisationMotDePasse token={JETON} />);

    await user.type(
      screen.getByLabelText(/^Nouveau mot de passe/),
      MOT_DE_PASSE,
    );
    await user.click(
      screen.getByRole("button", { name: "Définir le mot de passe" }),
    );

    expect(
      await screen.findByText("Ce lien de réinitialisation n'est pas valide."),
    ).toBeInTheDocument();
    expect(
      screen.getByRole("link", { name: "Demander un nouveau lien" }),
    ).toHaveAttribute("href", "/mot-de-passe-oublie");
  });

  it("affiche les violations de politique renvoyées par le serveur et conserve la saisie", async () => {
    installerFetch(
      erreurApi(422, "PASSWORD_POLICY_VIOLATION", [
        "Le mot de passe doit contenir au moins un chiffre.",
      ]),
    );
    const user = userEvent.setup();
    render(<ReinitialisationMotDePasse token={JETON} />);

    await user.type(
      screen.getByLabelText(/^Nouveau mot de passe/),
      MOT_DE_PASSE,
    );
    await user.click(
      screen.getByRole("button", { name: "Définir le mot de passe" }),
    );

    expect(
      (await screen.findAllByText(
        "Le mot de passe doit contenir au moins un chiffre.",
      )).length,
    ).toBeGreaterThan(0);
    expect(screen.queryByText(/Message serveur brut/)).not.toBeInTheDocument();
    expect(
      screen.getByRole("button", { name: "Définir le mot de passe" }),
    ).toBeInTheDocument();
    expect(screen.getByLabelText(/^Nouveau mot de passe/)).toHaveValue(
      MOT_DE_PASSE,
    );
  });

  it("affiche une panne reprenable sans perdre la saisie", async () => {
    const fetchMock = installerFetch(
      erreurApi(503, "SERVICE_UNAVAILABLE", [], "req_42"),
      reponse(200, { reset: true }),
    );
    const user = userEvent.setup();
    render(<ReinitialisationMotDePasse token={JETON} />);

    await user.type(
      screen.getByLabelText(/^Nouveau mot de passe/),
      MOT_DE_PASSE,
    );
    await user.click(
      screen.getByRole("button", { name: "Définir le mot de passe" }),
    );

    expect(
      await screen.findByText("L'action n'a pas pu aboutir."),
    ).toBeInTheDocument();
    expect(screen.getByText("req_42")).toBeInTheDocument();
    expect(screen.getByLabelText(/^Nouveau mot de passe/)).toHaveValue(
      MOT_DE_PASSE,
    );

    await user.click(screen.getByRole("button", { name: "Réessayer" }));

    expect(
      await screen.findByText("Votre mot de passe est réinitialisé."),
    ).toBeInTheDocument();
    expect(fetchMock).toHaveBeenCalledTimes(2);
  });
});
