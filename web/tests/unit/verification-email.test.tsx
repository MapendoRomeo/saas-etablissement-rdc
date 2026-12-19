import * as React from "react";
import { render, screen } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { afterEach, describe, expect, it, vi } from "vitest";
import { VerificationEmail } from "@/features/auth/verification-email";
import { extraireJetonVerification } from "@/features/auth/invitation-token";

/**
 * Vérification d'adresse e-mail (US-02-03, UX-AUTH-06) : consommation unique
 * du jeton au chargement, états succès / lien invalide / lien expiré, renvoi
 * d'un nouvel e-mail avec réponse générique et reprise après panne. Aucune
 * donnée réelle ; jetons, identifiants et adresses synthétiques.
 */

const JETON = "b".repeat(64);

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

describe("Jeton de vérification dans l'URL", () => {
  it("extrait et nettoie le jeton du paramètre token", () => {
    expect(extraireJetonVerification({ token: `  ${JETON} ` })).toBe(JETON);
  });

  it("renvoie une chaîne vide si le jeton est absent ou multiple", () => {
    expect(extraireJetonVerification({})).toBe("");
    expect(extraireJetonVerification({ token: "" })).toBe("");
    expect(extraireJetonVerification({ token: [JETON, JETON] })).toBe("");
  });
});

describe("VerificationEmail — résultat de la vérification", () => {
  it("consomme le jeton une seule fois et annonce l'adresse vérifiée", async () => {
    const fetchMock = installerFetch(reponse(200, { verified: true }));

    render(<VerificationEmail token={JETON} />);

    expect(
      screen.getByText("Vérification de votre adresse e-mail…"),
    ).toBeInTheDocument();

    expect(
      await screen.findByText("Votre adresse e-mail est vérifiée."),
    ).toBeInTheDocument();
    const lien = screen.getByRole("link", { name: "Se connecter" });
    expect(lien).toHaveAttribute("href", "/connexion");

    expect(fetchMock).toHaveBeenCalledTimes(1);
    const [url, init] = fetchMock.mock.calls[0] as [string, RequestInit];
    expect(url).toBe("/api/auth/verify-email");
    expect(init.method).toBe("POST");
    expect(JSON.parse(String(init.body))).toEqual({ token: JETON });
    expect(String(init.cache)).toBe("no-store");
  });

  it("propose le renvoi quand le lien est expiré", async () => {
    installerFetch(erreurApi(410, "EMAIL_VERIFICATION_TOKEN_EXPIRED"));

    render(<VerificationEmail token={JETON} />);

    expect(
      await screen.findByText("Ce lien de vérification a expiré."),
    ).toBeInTheDocument();
    expect(
      screen.getByRole("button", { name: "Renvoyer l'e-mail" }),
    ).toBeInTheDocument();
    expect(screen.getByLabelText(/^Adresse e-mail/)).toBeInTheDocument();
    expect(screen.queryByText(/Message serveur brut/)).not.toBeInTheDocument();
  });

  it("propose le renvoi quand le lien est invalide", async () => {
    installerFetch(erreurApi(404, "EMAIL_VERIFICATION_TOKEN_INVALID"));

    render(<VerificationEmail token={JETON} />);

    expect(
      await screen.findByText("Ce lien de vérification n'est pas valide."),
    ).toBeInTheDocument();
    expect(
      screen.getByRole("button", { name: "Renvoyer l'e-mail" }),
    ).toBeInTheDocument();
  });

  it("n'appelle pas le BFF et propose le renvoi si le jeton est absent", async () => {
    const fetchMock = installerFetch();

    render(<VerificationEmail token="" />);

    expect(
      screen.getByText("Ce lien de vérification n'est pas valide."),
    ).toBeInTheDocument();
    expect(fetchMock).not.toHaveBeenCalled();
  });

  it("affiche une panne reprenable sans rejouer le jeton automatiquement", async () => {
    const fetchMock = installerFetch(
      erreurApi(503, "SERVICE_UNAVAILABLE", [], "req_42"),
      reponse(200, { verified: true }),
    );

    render(<VerificationEmail token={JETON} />);

    expect(
      await screen.findByText("L'action n'a pas pu aboutir."),
    ).toBeInTheDocument();
    expect(screen.getByText("req_42")).toBeInTheDocument();
    expect(fetchMock).toHaveBeenCalledTimes(1);

    const user = userEvent.setup();
    await user.click(screen.getByRole("button", { name: "Réessayer" }));

    expect(
      await screen.findByText("Votre adresse e-mail est vérifiée."),
    ).toBeInTheDocument();
    expect(fetchMock).toHaveBeenCalledTimes(2);
  });
});

describe("VerificationEmail — renvoi de l'e-mail", () => {
  it("valide l'adresse côté client avant tout appel", async () => {
    const fetchMock = installerFetch(
      erreurApi(404, "EMAIL_VERIFICATION_TOKEN_INVALID"),
    );
    const user = userEvent.setup();
    render(<VerificationEmail token={JETON} />);

    await screen.findByText("Ce lien de vérification n'est pas valide.");
    await user.type(screen.getByLabelText(/^Adresse e-mail/), "pas-un-email");
    await user.click(screen.getByRole("button", { name: "Renvoyer l'e-mail" }));

    expect(
      await screen.findByText("Le formulaire contient des erreurs."),
    ).toBeInTheDocument();
    expect(
      screen.getAllByText("L'adresse e-mail n'est pas valide.").length,
    ).toBeGreaterThan(0);
    expect(fetchMock).toHaveBeenCalledTimes(1);
  });

  it("envoie l'adresse normalisée et affiche une confirmation générique", async () => {
    const fetchMock = installerFetch(
      erreurApi(404, "EMAIL_VERIFICATION_TOKEN_INVALID"),
      reponse(202, {
        message:
          "Si un compte non vérifié correspond à cette adresse, un e-mail de vérification a été envoyé.",
      }),
    );
    const user = userEvent.setup();
    render(<VerificationEmail token={JETON} />);

    await screen.findByText("Ce lien de vérification n'est pas valide.");
    await user.type(
      screen.getByLabelText(/^Adresse e-mail/),
      "  NON-VERIFIE@Example.Rdc ",
    );
    await user.click(screen.getByRole("button", { name: "Renvoyer l'e-mail" }));

    expect(
      await screen.findByText("E-mail de vérification renvoyé."),
    ).toBeInTheDocument();

    expect(fetchMock).toHaveBeenCalledTimes(2);
    const [url, init] = fetchMock.mock.calls[1] as [string, RequestInit];
    expect(url).toBe("/api/auth/resend-verification");
    expect(init.method).toBe("POST");
    expect(JSON.parse(String(init.body))).toEqual({
      email: "non-verifie@example.rdc",
    });
  });

  it("signale une erreur de validation serveur dans le formulaire", async () => {
    installerFetch(
      erreurApi(404, "EMAIL_VERIFICATION_TOKEN_INVALID"),
      erreurApi(422, "VALIDATION_ERROR", ["L'adresse e-mail est invalide."]),
    );
    const user = userEvent.setup();
    render(<VerificationEmail token={JETON} />);

    await screen.findByText("Ce lien de vérification n'est pas valide.");
    await user.type(
      screen.getByLabelText(/^Adresse e-mail/),
      "enseignant@example.rdc",
    );
    await user.click(screen.getByRole("button", { name: "Renvoyer l'e-mail" }));

    expect(
      (await screen.findAllByText("L'adresse e-mail est invalide.")).length,
    ).toBeGreaterThan(0);
    expect(screen.queryByText(/Message serveur brut/)).not.toBeInTheDocument();
  });

  it("permet de réessayer le renvoi après une panne", async () => {
    const fetchMock = installerFetch(
      erreurApi(404, "EMAIL_VERIFICATION_TOKEN_INVALID"),
      new Error("ECONNREFUSED"),
      reponse(202, { message: "générique" }),
    );
    const user = userEvent.setup();
    render(<VerificationEmail token={JETON} />);

    await screen.findByText("Ce lien de vérification n'est pas valide.");
    await user.type(
      screen.getByLabelText(/^Adresse e-mail/),
      "enseignant@example.rdc",
    );
    await user.click(screen.getByRole("button", { name: "Renvoyer l'e-mail" }));

    const reessayer = await screen.findByRole("button", {
      name: "Réessayer",
    });
    await user.click(reessayer);

    expect(
      await screen.findByText("E-mail de vérification renvoyé."),
    ).toBeInTheDocument();
    expect(fetchMock).toHaveBeenCalledTimes(3);
  });
});
