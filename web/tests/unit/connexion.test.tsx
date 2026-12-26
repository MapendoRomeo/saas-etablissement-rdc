import * as React from "react";
import { render, screen, waitFor } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { afterEach, describe, expect, it, vi } from "vitest";
import { LoginForm } from "@/features/auth/login-form";

/**
 * Connexion e-mail + mot de passe (US-02-02, US-02-04, UX-AUTH-01) :
 * validation client, appel du BFF same-origin, messages génériques sans
 * énumération, limitation progressive (429 + Retry-After), comptes
 * désactivés/établissements inactifs, pannes de service, puis orientation
 * vers l'espace (une appartenance) ou l'écran de choix (plusieurs
 * appartenances) avec purge des caches locaux. Aucune donnée réelle ;
 * identifiants synthétiques.
 */

const { naviguerMock } = vi.hoisted(() => ({ naviguerMock: vi.fn() }));

vi.mock("@/lib/navigation", () => ({
  naviguerVers: naviguerMock,
}));

const EMAIL = "eleve@ecole.rdc";
const MOT_DE_PASSE = "MotDePasse2026!";

const APPARTENANCE_ALPHA = {
  membership_id: "m-1",
  tenant_id: "t-1",
  tenant_name: "École Alpha",
};

const APPARTENANCE_BETA = {
  membership_id: "m-2",
  tenant_id: "t-2",
  tenant_name: "École Bêta",
};

const SUCCES_SESSION_UNIQUE = {
  selection_required: false,
  user_id: "u-1",
  email: EMAIL,
  tenant: APPARTENANCE_ALPHA,
  memberships: [APPARTENANCE_ALPHA],
};

const SUCCES_CHOIX = {
  selection_required: true,
  selection_ticket: "ticket-selection-test",
  selection_expires_in: 300,
  user_id: "u-1",
  email: EMAIL,
  memberships: [APPARTENANCE_ALPHA, APPARTENANCE_BETA],
};

function reponse(
  status: number,
  corps: unknown,
  entetes: Record<string, string> = {},
): Response {
  return {
    ok: status >= 200 && status < 300,
    status,
    headers: new Headers(entetes),
    json: async () => corps,
  } as Response;
}

function erreurApi(
  status: number,
  code: string,
  details: string[] = [],
  requestId?: string,
  entetes: Record<string, string> = {},
): Response {
  return reponse(
    status,
    {
      code,
      message: "Message serveur brut (ne doit jamais être affiché).",
      details,
      request_id: requestId ?? null,
      trace_id: "trace-test",
    },
    entetes,
  );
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

async function saisirEtSoumettre(
  user: ReturnType<typeof userEvent.setup>,
  email = EMAIL,
  motDePasse = MOT_DE_PASSE,
) {
  if (email !== "") {
    await user.type(screen.getByLabelText(/^Adresse e-mail/), email);
  }
  if (motDePasse !== "") {
    await user.type(screen.getByLabelText(/^Mot de passe/), motDePasse);
  }
  await user.click(screen.getByRole("button", { name: "Se connecter" }));
}

afterEach(() => {
  vi.unstubAllGlobals();
  naviguerMock.mockReset();
  window.localStorage.clear();
  window.sessionStorage.clear();
});

describe("LoginForm — validation client", () => {
  it("refuse une adresse invalide et un mot de passe vide sans appeler le BFF", async () => {
    const fetchMock = installerFetch();
    const user = userEvent.setup();
    render(<LoginForm />);

    await saisirEtSoumettre(user, "pas-un-email", "");

    expect(
      await screen.findByText("Le formulaire contient des erreurs."),
    ).toBeInTheDocument();
    expect(
      screen.getAllByText("L'adresse e-mail n'est pas valide.").length,
    ).toBeGreaterThan(0);
    expect(
      screen.getAllByText("Le mot de passe est obligatoire.").length,
    ).toBeGreaterThan(0);
    expect(screen.getByLabelText(/^Adresse e-mail/)).toHaveAttribute(
      "aria-invalid",
      "true",
    );
    expect(screen.getByLabelText(/^Mot de passe/)).toHaveAttribute(
      "aria-invalid",
      "true",
    );
    expect(fetchMock).not.toHaveBeenCalled();
  });

  it("propose le lien vers le parcours Mot de passe oublié", () => {
    installerFetch();
    render(<LoginForm />);

    expect(
      screen.getByRole("link", { name: "Mot de passe oublié ?" }),
    ).toHaveAttribute("href", "/mot-de-passe-oublie");
  });

  it("bascule l'affichage du mot de passe", async () => {
    installerFetch();
    const user = userEvent.setup();
    render(<LoginForm />);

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

describe("LoginForm — succès", () => {
  it("envoie normalisé au BFF et ouvre directement l'espace pour une seule appartenance", async () => {
    window.localStorage.setItem("saas.brouillon", "ancien");
    window.localStorage.setItem("tenant:caches", "ancien-tenant");
    window.localStorage.setItem("autre.outil", "conserve");
    window.sessionStorage.setItem(
      "saas.selection",
      JSON.stringify({ ancien: true }),
    );
    const fetchMock = installerFetch(reponse(200, SUCCES_SESSION_UNIQUE));
    const user = userEvent.setup();
    render(<LoginForm />);

    await saisirEtSoumettre(user, `  ${EMAIL}  `, MOT_DE_PASSE);

    await waitFor(() =>
      expect(naviguerMock).toHaveBeenCalledWith("/espace"),
    );
    expect(naviguerMock).toHaveBeenCalledTimes(1);
    expect(fetchMock).toHaveBeenCalledTimes(1);
    const [url, init] = fetchMock.mock.calls[0] as [string, RequestInit];
    expect(url).toBe("/api/auth/login");
    expect(init.method).toBe("POST");
    expect(JSON.parse(String(init.body))).toEqual({
      email: EMAIL,
      password: MOT_DE_PASSE,
    });
    expect(String(init.cache)).toBe("no-store");

    // Purge des caches applicatifs locaux avant la navigation.
    expect(window.localStorage.getItem("saas.brouillon")).toBeNull();
    expect(window.localStorage.getItem("tenant:caches")).toBeNull();
    expect(window.localStorage.getItem("autre.outil")).toBe("conserve");
    expect(window.sessionStorage.getItem("saas.selection")).toBeNull();
  });

  it("conserve un ticket de sélection court et ouvre l'écran de choix pour plusieurs appartenances", async () => {
    const fetchMock = installerFetch(reponse(200, SUCCES_CHOIX));
    const user = userEvent.setup();
    render(<LoginForm />);

    await saisirEtSoumettre(user);

    await waitFor(() =>
      expect(naviguerMock).toHaveBeenCalledWith("/connexion/etablissement"),
    );
    expect(naviguerMock).toHaveBeenCalledTimes(1);
    expect(fetchMock).toHaveBeenCalledTimes(1);

    const brut = window.sessionStorage.getItem("saas.selection");
    expect(brut).not.toBeNull();
    const selection = JSON.parse(brut ?? "{}");
    expect(selection.selection_ticket).toBe("ticket-selection-test");
    expect(selection.user_id).toBe("u-1");
    expect(selection.email).toBe(EMAIL);
    expect(selection.memberships).toEqual([
      APPARTENANCE_ALPHA,
      APPARTENANCE_BETA,
    ]);
    expect(typeof selection.expire_le).toBe("number");
    expect(selection.expire_le).toBeGreaterThan(Date.now());
  });

  it("empêche toute double soumission pendant l'envoi", async () => {
    let resoudre!: (valeur: Response) => void;
    const attente = new Promise<Response>((resolve) => {
      resoudre = resolve;
    });
    const fetchMock = vi.fn().mockReturnValue(attente);
    vi.stubGlobal("fetch", fetchMock);

    const user = userEvent.setup();
    render(<LoginForm />);

    await user.type(screen.getByLabelText(/^Adresse e-mail/), EMAIL);
    await user.type(screen.getByLabelText(/^Mot de passe/), MOT_DE_PASSE);
    await user.click(screen.getByRole("button", { name: "Se connecter" }));

    const boutonChargement = await screen.findByRole("button", {
      name: /Connexion en cours/,
    });
    expect(boutonChargement).toBeDisabled();
    expect(boutonChargement).toHaveAttribute("aria-busy", "true");
    expect(screen.getByLabelText(/^Mot de passe/)).toBeDisabled();

    await user.click(boutonChargement);
    expect(fetchMock).toHaveBeenCalledTimes(1);

    resoudre(reponse(200, SUCCES_SESSION_UNIQUE));
    await waitFor(() =>
      expect(naviguerMock).toHaveBeenCalledWith("/espace"),
    );
    expect(fetchMock).toHaveBeenCalledTimes(1);
  });
});

describe("LoginForm — erreurs métier", () => {
  it("affiche un message générique pour des identifiants incorrects sans afficher le message serveur", async () => {
    installerFetch(erreurApi(401, "INVALID_CREDENTIALS"));
    const user = userEvent.setup();
    render(<LoginForm />);

    await saisirEtSoumettre(user);

    const alerte = await screen.findByRole("alert");
    expect(alerte).toHaveTextContent(
      "Adresse e-mail ou mot de passe incorrect.",
    );
    expect(screen.queryByText(/Message serveur brut/)).not.toBeInTheDocument();
    // Le formulaire et l'adresse saisie sont conservés.
    expect(screen.getByLabelText(/^Adresse e-mail/)).toHaveValue(EMAIL);
  });

  it("annonce la limitation de tentatives avec le délai Retry-After", async () => {
    installerFetch(
      erreurApi(429, "TOO_MANY_ATTEMPTS", [], undefined, {
        "Retry-After": "10",
      }),
    );
    const user = userEvent.setup();
    render(<LoginForm />);

    await saisirEtSoumettre(user);

    expect(
      await screen.findByText(
        "Trop de tentatives de connexion. Réessayez dans quelques instants.",
      ),
    ).toBeInTheDocument();
    expect(
      screen.getByText(
        "Délai conseillé avant une nouvelle tentative : 10 secondes.",
      ),
    ).toBeInTheDocument();
    expect(screen.getByLabelText(/^Adresse e-mail/)).toHaveValue(EMAIL);
  });

  it("mène le propriétaire d'une école fermée à ses données, pas à l'application", async () => {
    installerFetch(erreurApi(403, "SCHOOL_CLOSED_OWNER"));
    const user = userEvent.setup();
    render(<LoginForm />);

    await saisirEtSoumettre(user);

    await waitFor(() => expect(naviguerMock).toHaveBeenCalledWith("/donnees-ecole"));
    expect(naviguerMock).toHaveBeenCalledTimes(1);
    expect(screen.queryByText(/n'est pas actif/)).not.toBeInTheDocument();
  });

  it("refuse un compte désactivé et permet de revenir au formulaire", async () => {
    installerFetch(erreurApi(403, "ACCOUNT_DISABLED"));
    const user = userEvent.setup();
    render(<LoginForm />);

    await saisirEtSoumettre(user);

    expect(
      await screen.findByText("Ce compte est désactivé."),
    ).toBeInTheDocument();
    expect(screen.queryByLabelText(/^Mot de passe/)).not.toBeInTheDocument();
    expect(screen.queryByText(/Message serveur brut/)).not.toBeInTheDocument();

    await user.click(
      screen.getByRole("button", { name: "Revenir au formulaire" }),
    );
    expect(screen.getByLabelText(/^Adresse e-mail/)).toHaveValue(EMAIL);
    expect(screen.getByLabelText(/^Mot de passe/)).toHaveValue("");
  });

  it("refuse un établissement inactif et l'absence d'établissement actif", async () => {
    installerFetch(erreurApi(403, "TENANT_INACTIVE"));
    const user = userEvent.setup();
    const { unmount } = render(<LoginForm />);
    await saisirEtSoumettre(user);
    expect(
      await screen.findByText("Cet établissement n'est pas actif."),
    ).toBeInTheDocument();
    unmount();

    installerFetch(erreurApi(403, "NO_ACTIVE_MEMBERSHIP"));
    render(<LoginForm />);
    await saisirEtSoumettre(user);
    expect(
      await screen.findByText(
        "Aucun établissement actif n'est associé à ce compte.",
      ),
    ).toBeInTheDocument();
  });

  it("affiche les erreurs de validation serveur par champ et conserve la saisie", async () => {
    installerFetch(
      erreurApi(422, "VALIDATION_ERROR", [
        "email : L'adresse e-mail est trop longue (254 caractères maximum).",
      ]),
    );
    const user = userEvent.setup();
    render(<LoginForm />);

    await saisirEtSoumettre(user);

    expect(
      await screen.findByText("Le formulaire contient des erreurs."),
    ).toBeInTheDocument();
    expect(
      screen.getAllByText(
        "L'adresse e-mail est trop longue (254 caractères maximum).",
      ).length,
    ).toBeGreaterThan(0);
    expect(screen.getByLabelText(/^Adresse e-mail/)).toHaveAttribute(
      "aria-invalid",
      "true",
    );
    expect(screen.getByLabelText(/^Adresse e-mail/)).toHaveValue(EMAIL);
  });
});

describe("LoginForm — pannes de service", () => {
  it("propose de réessayer après une erreur réseau puis réussit", async () => {
    const fetchMock = installerFetch(
      new Error("hors ligne"),
      reponse(200, SUCCES_SESSION_UNIQUE),
    );
    const user = userEvent.setup();
    render(<LoginForm />);

    await saisirEtSoumettre(user);

    expect(
      await screen.findByText("L'action n'a pas pu aboutir."),
    ).toBeInTheDocument();
    expect(screen.getByLabelText(/^Mot de passe/)).toHaveValue(MOT_DE_PASSE);

    await user.click(screen.getByRole("button", { name: "Réessayer" }));

    await waitFor(() =>
      expect(naviguerMock).toHaveBeenCalledWith("/espace"),
    );
    expect(fetchMock).toHaveBeenCalledTimes(2);
  });

  it("affiche la référence copiable fournie par le serveur", async () => {
    installerFetch(
      erreurApi(503, "SERVICE_UNAVAILABLE", [], "req_test_123"),
    );
    const user = userEvent.setup();
    render(<LoginForm />);

    await saisirEtSoumettre(user);

    expect(await screen.findByText("req_test_123")).toBeInTheDocument();
    await waitFor(() =>
      expect(
        screen.getByRole("button", { name: "Réessayer" }),
      ).toBeInTheDocument(),
    );
  });
});
