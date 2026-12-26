import * as React from "react";
import { render, screen } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { afterEach, describe, expect, it, vi } from "vitest";
import { FormulaireProvisionnement } from "@/features/plateforme/formulaire-provisionnement";

/**
 * Écran de provisionnement d'un établissement et de son administrateur initial
 * (US-05-01, FR-SAAS-001..003, UX-PLAT-01) : validation de la saisie (nom,
 * type, pays, domaine, e-mail administrateur), succès avec ou sans e-mail,
 * jeton jamais affiché, conflit de domaine traduit sans message brut serveur,
 * accès refusé et session expirée. Aucune donnée réelle.
 */

const { naviguerMock } = vi.hoisted(() => ({ naviguerMock: vi.fn() }));

vi.mock("@/lib/navigation", () => ({
  naviguerVers: naviguerMock,
}));

const TENANT = {
  id: "0195f000-0000-7000-8000-000000000100",
  code: "ecole-horizons-123456789abc",
  name: "École Les Horizons",
  status: "configuration",
  establishment_type: "mixte",
  country: "CD",
  domain: "ecole-horizons.cd",
};

const INVITATION = {
  id: "0195f000-0000-7000-8000-000000000110",
  tenant_id: TENANT.id,
  email: "direction@ecole-horizons.cd",
  role_code: "PROMOTEUR",
  expires_at: "2026-12-27T10:00:00Z",
  status: "pending",
  is_initial_admin: true,
};

function reponse(status: number, corps: unknown): Response {
  return {
    ok: status >= 200 && status < 300,
    status,
    headers: new Headers(),
    json: async () => corps,
  } as Response;
}

function erreurApi(
  status: number,
  code: string,
  requestId?: string,
): Response {
  return reponse(status, {
    code,
    message: "Message serveur brut (ne doit jamais être affiché).",
    details: [],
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

async function remplirFormulaire(
  user: ReturnType<typeof userEvent.setup>,
  options: { domaine?: string; emailAdmin?: string } = {},
) {
  await user.type(
    screen.getByLabelText(/^Nom de l'établissement/),
    "École Les Horizons",
  );
  await user.click(
    screen.getByRole("combobox", { name: /^Type d'établissement/ }),
  );
  await user.click(await screen.findByRole("option", { name: "Mixte" }));
  await user.type(screen.getByLabelText(/^Pays/), "cd");
  await user.type(
    screen.getByLabelText(/^Domaine/),
    options.domaine ?? " Ecole-Horizons.CD. ",
  );
  await user.type(
    screen.getByLabelText(/^Adresse e-mail de l'administrateur initial/),
    options.emailAdmin ?? " Direction@Ecole-Horizons.CD ",
  );
}

afterEach(() => {
  vi.unstubAllGlobals();
  naviguerMock.mockReset();
});

describe("FormulaireProvisionnement", () => {
  it("valide la saisie, transmet la requête et n'affiche jamais le jeton", async () => {
    const fetchMock = installerFetch(
      reponse(201, {
        tenant: TENANT,
        invitation: INVITATION,
        invitation_token: "jeton-brut-tres-secret",
        invitation_email_sent: true,
      }),
    );
    const user = userEvent.setup();
    render(<FormulaireProvisionnement />);

    await remplirFormulaire(user);

    // Aperçu avant envoi.
    expect(
      screen.getByRole("heading", { name: "Aperçu du provisionnement" }),
    ).toBeInTheDocument();
    expect(screen.getAllByText("Mixte").length).toBeGreaterThan(0);
    expect(screen.getAllByText("72 heures (3 jours)").length).toBeGreaterThan(0);

    await user.click(
      screen.getByRole("button", {
        name: "Créer l'établissement et inviter l'administrateur",
      }),
    );

    expect(
      await screen.findByRole("heading", { name: `${TENANT.name} est créé.` }),
    ).toHaveFocus();
    expect(screen.getByText(/L'invitation est partie à/)).toBeInTheDocument();
    expect(screen.getByText("Il reste à l'ouvrir.")).toBeInTheDocument();
    expect(
      screen.queryByText(/jeton-brut-tres-secret/),
    ).not.toBeInTheDocument();

    expect(fetchMock).toHaveBeenCalledTimes(1);
    const [url, init] = fetchMock.mock.calls[0] as [string, RequestInit];
    expect(url).toBe("/api/platform/tenants");
    expect(init.method).toBe("POST");
    expect(JSON.parse(String(init.body))).toEqual({
      name: "École Les Horizons",
      establishment_type: "mixte",
      country: "CD",
      domain: "ecole-horizons.cd",
      initial_admin_email: "direction@ecole-horizons.cd",
      expires_in_hours: 72,
    });

    // Réinitialisation pour créer un autre établissement.
    await user.click(
      screen.getByRole("button", { name: "Créer un autre établissement" }),
    );
    expect(
      await screen.findByLabelText(/^Nom de l'établissement/),
    ).toHaveValue("");
  });

  it("signale une création sans envoi d'e-mail", async () => {
    installerFetch(
      reponse(201, {
        tenant: TENANT,
        invitation: INVITATION,
        invitation_email_sent: false,
      }),
    );
    const user = userEvent.setup();
    render(<FormulaireProvisionnement />);

    await remplirFormulaire(user);
    await user.click(
      screen.getByRole("button", {
        name: "Créer l'établissement et inviter l'administrateur",
      }),
    );

    const alerte = await screen.findByText(/L'invitation n'a pas pu partir à/);
    expect(alerte.closest("[role='alert']")).not.toBeNull();
    // Le remède est là, avec l'adresse à corriger au besoin.
    expect(screen.getByLabelText(/^Adresse du premier administrateur/)).toHaveValue(
      INVITATION.email,
    );
    expect(
      screen.getByRole("button", {
        name: "Renvoyer l'invitation pour École Les Horizons",
      }),
    ).toBeEnabled();
  });

  it("ouvre l'établissement juste après sa création, et dit pourquoi", async () => {
    const fetchMock = installerFetch(
      reponse(201, {
        tenant: TENANT,
        invitation: INVITATION,
        invitation_email_sent: true,
      }),
      erreurApi(503, "SERVICE_UNAVAILABLE"),
      reponse(200, {
        tenant: {
          ...TENANT,
          status: "active",
          created_at: "2026-12-25T10:00:00Z",
          updated_at: "2026-12-25T10:05:00Z",
          activated_at: "2026-12-25T10:05:00Z",
          suspended_at: null,
          archived_at: null,
        },
        previous_status: "configuration",
        sessions_revoked: 0,
      }),
    );
    const user = userEvent.setup();
    render(<FormulaireProvisionnement />);
    await remplirFormulaire(user);
    await user.click(
      screen.getByRole("button", {
        name: "Créer l'établissement et inviter l'administrateur",
      }),
    );

    expect(await screen.findByText(/mais pas se connecter/)).toBeInTheDocument();
    const ouvrir = screen.getByRole("button", { name: "Ouvrir l'établissement" });
    await user.click(ouvrir);
    expect(await screen.findByRole("alert")).toHaveTextContent(/momentanément indisponible/);
    await user.click(ouvrir);
    expect(await screen.findByText("L'établissement est ouvert.")).toBeInTheDocument();
    expect(screen.queryByRole("button", { name: "Ouvrir l'établissement" })).toBeNull();
    const [url, init] = fetchMock.mock.calls[2] as [string, RequestInit];
    expect(url).toBe(`/api/platform/tenants/${TENANT.id}/activate`);
    expect(JSON.parse(String(init.body))).toEqual({
      reason: "Ouverture à la création de l'établissement.",
    });
  });

  it("bloque l'envoi sur une saisie invalide sans appeler l'API", async () => {
    const fetchMock = installerFetch();
    const user = userEvent.setup();
    render(<FormulaireProvisionnement />);

    await user.click(
      screen.getByRole("button", {
        name: "Créer l'établissement et inviter l'administrateur",
      }),
    );
    expect(
      await screen.findByText("Le nom de l'établissement est obligatoire."),
    ).toBeInTheDocument();
    expect(
      screen.getByText("Choisissez le type d'établissement."),
    ).toBeInTheDocument();
    expect(screen.getByText("Le pays est obligatoire.")).toBeInTheDocument();
    expect(screen.getByText("Le domaine est obligatoire.")).toBeInTheDocument();
    expect(
      screen.getByText(
        "L'adresse e-mail de l'administrateur initial est obligatoire.",
      ),
    ).toBeInTheDocument();

    await user.type(screen.getByLabelText(/^Nom de l'établissement/), "A");
    await user.type(screen.getByLabelText(/^Pays/), "C");
    await user.type(screen.getByLabelText(/^Domaine/), "pas-un-domaine");
    await user.type(
      screen.getByLabelText(/^Adresse e-mail de l'administrateur initial/),
      "pas-une-adresse",
    );
    await user.click(
      screen.getByRole("button", {
        name: "Créer l'établissement et inviter l'administrateur",
      }),
    );

    expect(
      await screen.findByText(
        "Le nom de l'établissement doit contenir entre 2 et 200 caractères.",
      ),
    ).toBeInTheDocument();
    expect(
      screen.getByText(
        "Saisissez un code pays ISO à deux lettres (par exemple CD).",
      ),
    ).toBeInTheDocument();
    expect(
      screen.getByText(
        "Saisissez un domaine valide et unique (par exemple ecole-exemple.cd).",
      ),
    ).toBeInTheDocument();
    expect(
      screen.getByText("Saisissez une adresse e-mail valide."),
    ).toBeInTheDocument();
    expect(fetchMock).not.toHaveBeenCalled();
  });

  it("traduit un domaine déjà utilisé sans afficher le message brut serveur", async () => {
    installerFetch(erreurApi(409, "DOMAIN_ALREADY_USED"));
    const user = userEvent.setup();
    render(<FormulaireProvisionnement />);

    await remplirFormulaire(user);
    await user.click(
      screen.getByRole("button", {
        name: "Créer l'établissement et inviter l'administrateur",
      }),
    );

    expect(
      await screen.findByText(
        "Ce domaine est déjà utilisé par un autre établissement. Choisissez un domaine distinct.",
      ),
    ).toBeInTheDocument();
    expect(screen.queryByText(/Message serveur brut/)).not.toBeInTheDocument();
  });

  it("affiche l'accès refusé sans permission de plateforme", async () => {
    installerFetch(erreurApi(403, "FORBIDDEN"));
    const user = userEvent.setup();
    render(<FormulaireProvisionnement />);

    await remplirFormulaire(user);
    await user.click(
      screen.getByRole("button", {
        name: "Créer l'établissement et inviter l'administrateur",
      }),
    );

    expect(
      await screen.findByText("Accès non autorisé"),
    ).toBeInTheDocument();
    expect(
      screen.getByText(
        /Vous n'avez pas la permission de plateforme requise pour créer un établissement./,
      ),
    ).toBeInTheDocument();
  });

  it("ramène à la connexion quand la session n'est plus valide", async () => {
    installerFetch(erreurApi(401, "SESSION_INVALID"));
    const user = userEvent.setup();
    render(<FormulaireProvisionnement />);

    await remplirFormulaire(user);
    await user.click(
      screen.getByRole("button", {
        name: "Créer l'établissement et inviter l'administrateur",
      }),
    );

    expect(
      await screen.findByText("Votre session n'est pas valide."),
    ).toBeInTheDocument();
    await user.click(screen.getByRole("button", { name: "Se connecter" }));
    expect(naviguerMock).toHaveBeenCalledWith("/connexion");
  });
});
