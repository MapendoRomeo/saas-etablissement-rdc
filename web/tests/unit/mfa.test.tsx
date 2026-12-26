import * as React from "react";
import { render, screen, waitFor, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { afterEach, describe, expect, it, vi } from "vitest";
import { ConfigurationMfa } from "@/features/auth/configuration-mfa";
import { LoginForm } from "@/features/auth/login-form";
import { StepUpDialog } from "@/features/auth/step-up-dialog";
import { VerificationMfa } from "@/features/auth/verification-mfa";
import {
  CLE_DEFI_MFA,
  CLE_ENROLEMENT_MFA,
  effacerDefiMfa,
  effacerEnrolementMfa,
  enregistrerDefiMfa,
  enregistrerEnrolementMfa,
  lireDefiMfa,
  lireEnrolementMfa,
} from "@/lib/auth/mfa";
import { lireSelection } from "@/lib/auth/selection";

/**
 * MFA TOTP et step-up côté navigateur (US-02-08, UX-AUTH-03/04/09,
 * FR-AUTH-006) : stockage des tickets courts en `sessionStorage`, vérification
 * du second facteur, configuration (code QR, clé manuelle, codes de secours
 * affichés une seule fois), dialogue de réauthentification, et orientation du
 * formulaire de connexion vers les écrans MFA. Aucune donnée réelle ;
 * identifiants, clés et codes synthétiques.
 */

const { naviguerMock } = vi.hoisted(() => ({ naviguerMock: vi.fn() }));

vi.mock("@/lib/navigation", () => ({
  naviguerVers: naviguerMock,
}));

const EMAIL = "directeur@ecole.rdc";

const ALPHA = {
  membership_id: "m-1",
  tenant_id: "t-1",
  tenant_name: "École Alpha",
};

const BETA = {
  membership_id: "m-2",
  tenant_id: "t-2",
  tenant_name: "École Bêta",
};

const CLE_MANUELLE = "JBSWY3DPEHPK3PXPJBSWY3DPEHPK3PXP";
const URI_OTPAUTH = `otpauth://totp/Saas:${encodeURIComponent(EMAIL)}?secret=${CLE_MANUELLE}&issuer=Saas%20%C3%89tablissement`;

const CODES_SECOURS = [
  "AAAAA-BBBBB",
  "CCCCC-DDDDD",
  "EEEEE-FFFFF",
  "GGGGG-HHHHH",
  "IIIII-JJJJJ",
  "KKKKK-LLLLL",
  "MMMMM-NNNNN",
  "OOOOO-PPPPP",
  "QQQQQ-RRRRR",
  "SSSSS-TTTTT",
];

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

function corpsAppel(fetchMock: ReturnType<typeof vi.fn>, index: number) {
  const init = fetchMock.mock.calls[index]?.[1] as RequestInit | undefined;
  return JSON.parse(String(init?.body ?? "null"));
}

function preparerDefi(ticket = "ticket-defi-court") {
  enregistrerDefiMfa({
    mfa_ticket: ticket,
    mfa_expires_in: 300,
    user_id: "u-1",
    email: EMAIL,
  });
}

afterEach(() => {
  vi.unstubAllGlobals();
  naviguerMock.mockReset();
  window.localStorage.clear();
  window.sessionStorage.clear();
});

describe("Tickets MFA en sessionStorage", () => {
  it("conserve et relit un défi valide, puis l'efface", () => {
    preparerDefi("ticket-defi-court");
    const defi = lireDefiMfa();
    expect(defi?.mfa_ticket).toBe("ticket-defi-court");
    expect(defi?.email).toBe(EMAIL);
    expect(defi?.user_id).toBe("u-1");
    expect(defi?.expire_le).toBeGreaterThan(Date.now());

    effacerDefiMfa();
    expect(lireDefiMfa()).toBeNull();
    expect(window.sessionStorage.getItem(CLE_DEFI_MFA)).toBeNull();
  });

  it("ignore et efface un défi expiré, illisible ou incomplet", () => {
    window.sessionStorage.setItem(
      CLE_DEFI_MFA,
      JSON.stringify({
        mfa_ticket: "ticket-expire",
        expire_le: Date.now() - 1000,
        user_id: "u-1",
        email: EMAIL,
      }),
    );
    expect(lireDefiMfa()).toBeNull();
    expect(window.sessionStorage.getItem(CLE_DEFI_MFA)).toBeNull();

    window.sessionStorage.setItem(CLE_DEFI_MFA, "{ pas du json");
    expect(lireDefiMfa()).toBeNull();
    expect(window.sessionStorage.getItem(CLE_DEFI_MFA)).toBeNull();

    window.sessionStorage.setItem(
      CLE_DEFI_MFA,
      JSON.stringify({
        mfa_ticket: " ",
        expire_le: Date.now() + 10_000,
        user_id: "u-1",
        email: EMAIL,
      }),
    );
    expect(lireDefiMfa()).toBeNull();
    expect(window.sessionStorage.getItem(CLE_DEFI_MFA)).toBeNull();
  });

  it("conserve un ticket d'enrôlement valide et ignore un ticket expiré", () => {
    enregistrerEnrolementMfa({
      mfa_enrollment_ticket: "ticket-enrolement-court",
      mfa_enrollment_expires_in: 600,
      user_id: "u-1",
      email: EMAIL,
    });
    expect(lireEnrolementMfa()?.mfa_enrollment_ticket).toBe(
      "ticket-enrolement-court",
    );
    expect(lireEnrolementMfa()?.email).toBe(EMAIL);

    effacerEnrolementMfa();
    expect(lireEnrolementMfa()).toBeNull();

    window.sessionStorage.setItem(
      CLE_ENROLEMENT_MFA,
      JSON.stringify({
        mfa_enrollment_ticket: "ticket-enrolement-expire",
        expire_le: Date.now() - 1,
        user_id: "u-1",
        email: EMAIL,
      }),
    );
    expect(lireEnrolementMfa()).toBeNull();
    expect(window.sessionStorage.getItem(CLE_ENROLEMENT_MFA)).toBeNull();
  });
});

describe("VerificationMfa", () => {
  it("affiche l'expiration quand aucun défi n'est en attente", async () => {
    const fetchMock = installerFetch();
    const user = userEvent.setup();
    render(<VerificationMfa />);

    expect(
      await screen.findByText("Votre vérification a expiré."),
    ).toBeInTheDocument();
    expect(fetchMock).not.toHaveBeenCalled();

    await user.click(screen.getByRole("button", { name: "Se reconnecter" }));
    expect(naviguerMock).toHaveBeenCalledWith("/connexion");
  });

  it("refuse un code vide ou non numérique sans appeler le BFF", async () => {
    preparerDefi();
    const fetchMock = installerFetch();
    const user = userEvent.setup();
    render(<VerificationMfa />);

    const champ = await screen.findByLabelText(/^Code à 6 chiffres/);
    expect(screen.getByText(EMAIL)).toBeInTheDocument();

    await user.click(screen.getByRole("button", { name: "Vérifier" }));
    expect(
      await screen.findByText("Le code de vérification est obligatoire."),
    ).toBeInTheDocument();

    await user.type(champ, "12ab");
    await user.click(screen.getByRole("button", { name: "Vérifier" }));
    expect(
      await screen.findByText(
        "Le code de vérification doit comporter 6 chiffres.",
      ),
    ).toBeInTheDocument();
    expect(fetchMock).not.toHaveBeenCalled();
  });

  it("vérifie un code à 6 chiffres, purge les caches locaux et ouvre l'espace", async () => {
    preparerDefi("ticket-defi-court");
    window.sessionStorage.setItem("saas.brouillon", "ancien");
    const fetchMock = installerFetch(
      reponse(200, {
        selection_required: false,
        user_id: "u-1",
        email: EMAIL,
        tenant: ALPHA,
        memberships: [ALPHA],
      }),
    );
    const user = userEvent.setup();
    render(<VerificationMfa />);

    await user.type(await screen.findByLabelText(/^Code à 6 chiffres/), "123456");
    await user.click(screen.getByRole("button", { name: "Vérifier" }));

    await waitFor(() =>
      expect(naviguerMock).toHaveBeenCalledWith("/espace"),
    );
    expect(fetchMock).toHaveBeenCalledTimes(1);
    expect(fetchMock.mock.calls[0]?.[0]).toBe("/api/auth/mfa/verify");
    expect((fetchMock.mock.calls[0]?.[1] as RequestInit).method).toBe("POST");
    expect(corpsAppel(fetchMock, 0)).toEqual({
      mfa_ticket: "ticket-defi-court",
      code: "123456",
    });
    expect(window.sessionStorage.getItem(CLE_DEFI_MFA)).toBeNull();
    expect(window.sessionStorage.getItem("saas.brouillon")).toBeNull();
  });

  it("oriente vers le choix d'établissement quand plusieurs appartenances existent", async () => {
    preparerDefi();
    const fetchMock = installerFetch(
      reponse(200, {
        selection_required: true,
        selection_ticket: "ticket-selection-mfa",
        selection_expires_in: 300,
        user_id: "u-1",
        email: EMAIL,
        memberships: [ALPHA, BETA],
      }),
    );
    const user = userEvent.setup();
    render(<VerificationMfa />);

    await user.type(await screen.findByLabelText(/^Code à 6 chiffres/), "123456");
    await user.click(screen.getByRole("button", { name: "Vérifier" }));

    await waitFor(() =>
      expect(naviguerMock).toHaveBeenCalledWith("/connexion/etablissement"),
    );
    expect(fetchMock).toHaveBeenCalledTimes(1);
    expect(lireSelection()?.selection_ticket).toBe("ticket-selection-mfa");
    expect(lireSelection()?.memberships).toEqual([ALPHA, BETA]);
  });

  it("accepte un code de secours après bascule de mode", async () => {
    preparerDefi();
    const fetchMock = installerFetch(
      reponse(200, {
        selection_required: false,
        user_id: "u-1",
        email: EMAIL,
        tenant: ALPHA,
        memberships: [ALPHA],
      }),
    );
    const user = userEvent.setup();
    render(<VerificationMfa />);

    await screen.findByLabelText(/^Code à 6 chiffres/);
    await user.click(
      screen.getByRole("button", { name: "Utiliser un code de secours" }),
    );
    const champ = screen.getByLabelText(/^Code de secours/);
    await user.type(champ, "AAAAA-BBBBB");
    await user.click(screen.getByRole("button", { name: "Vérifier" }));

    await waitFor(() =>
      expect(naviguerMock).toHaveBeenCalledWith("/espace"),
    );
    expect(corpsAppel(fetchMock, 0)).toEqual({
      mfa_ticket: "ticket-defi-court",
      recovery_code: "AAAAA-BBBBB",
    });
  });

  it("affiche un message générique pour un code invalide sans quitter l'écran", async () => {
    preparerDefi();
    const fetchMock = installerFetch(erreurApi(401, "MFA_CODE_INVALID"));
    const user = userEvent.setup();
    render(<VerificationMfa />);

    await user.type(await screen.findByLabelText(/^Code à 6 chiffres/), "000000");
    await user.click(screen.getByRole("button", { name: "Vérifier" }));

    expect(
      await screen.findByText("Code de vérification invalide ou expiré."),
    ).toBeInTheDocument();
    expect(screen.queryByText(/Message serveur brut/)).not.toBeInTheDocument();
    expect(screen.getByLabelText(/^Code à 6 chiffres/)).toBeInTheDocument();
    expect(fetchMock).toHaveBeenCalledTimes(1);
    expect(naviguerMock).not.toHaveBeenCalled();
  });

  it("ramène à l'expiration quand le défi n'est plus valide côté serveur", async () => {
    preparerDefi();
    installerFetch(erreurApi(401, "MFA_TICKET_INVALID"));
    const user = userEvent.setup();
    render(<VerificationMfa />);

    await user.type(await screen.findByLabelText(/^Code à 6 chiffres/), "123456");
    await user.click(screen.getByRole("button", { name: "Vérifier" }));

    expect(
      await screen.findByText("Votre vérification a expiré."),
    ).toBeInTheDocument();
    expect(window.sessionStorage.getItem(CLE_DEFI_MFA)).toBeNull();
  });

  it("mène le propriétaire d'une école fermée à ses données, pas à l'application", async () => {
    preparerDefi();
    installerFetch(erreurApi(403, "SCHOOL_CLOSED_OWNER"));
    const user = userEvent.setup();
    render(<VerificationMfa />);

    await user.type(await screen.findByLabelText(/^Code à 6 chiffres/), "123456");
    await user.click(screen.getByRole("button", { name: "Vérifier" }));

    await waitFor(() =>
      expect(naviguerMock).toHaveBeenCalledWith("/donnees-ecole"),
    );
    expect(naviguerMock).toHaveBeenCalledTimes(1);
    expect(window.sessionStorage.getItem(CLE_DEFI_MFA)).toBeNull();
  });

  it("affiche le délai Retry-After en cas de trop nombreuses tentatives", async () => {
    preparerDefi();
    installerFetch(
      erreurApi(429, "TOO_MANY_ATTEMPTS", [], undefined, {
        "Retry-After": "7",
      }),
    );
    const user = userEvent.setup();
    render(<VerificationMfa />);

    await user.type(await screen.findByLabelText(/^Code à 6 chiffres/), "123456");
    await user.click(screen.getByRole("button", { name: "Vérifier" }));

    expect(
      await screen.findByText(
        "Trop de tentatives de vérification. Réessayez dans quelques instants.",
      ),
    ).toBeInTheDocument();
    expect(
      screen.getByText(
        "Délai conseillé avant une nouvelle tentative : 7 secondes.",
      ),
    ).toBeInTheDocument();
  });

  it("propose de réessayer après une panne de service", async () => {
    preparerDefi();
    const fetchMock = installerFetch(
      erreurApi(503, "SERVICE_UNAVAILABLE", [], "req_mfa_panne"),
      reponse(200, {
        selection_required: false,
        user_id: "u-1",
        email: EMAIL,
        tenant: ALPHA,
        memberships: [ALPHA],
      }),
    );
    const user = userEvent.setup();
    render(<VerificationMfa />);

    await user.type(await screen.findByLabelText(/^Code à 6 chiffres/), "123456");
    await user.click(screen.getByRole("button", { name: "Vérifier" }));

    expect(await screen.findByText("req_mfa_panne")).toBeInTheDocument();
    await user.click(screen.getByRole("button", { name: "Réessayer" }));
    await waitFor(() =>
      expect(naviguerMock).toHaveBeenCalledWith("/espace"),
    );
    expect(fetchMock).toHaveBeenCalledTimes(2);
  });

  it("annule en effaçant le défi et en revenant à la connexion", async () => {
    preparerDefi();
    const fetchMock = installerFetch();
    const user = userEvent.setup();
    render(<VerificationMfa />);

    await screen.findByLabelText(/^Code à 6 chiffres/);
    await user.click(
      screen.getByRole("button", {
        name: "Annuler et revenir à la connexion",
      }),
    );

    expect(naviguerMock).toHaveBeenCalledWith("/connexion");
    expect(window.sessionStorage.getItem(CLE_DEFI_MFA)).toBeNull();
    expect(fetchMock).not.toHaveBeenCalled();
  });
});

describe("ConfigurationMfa", () => {
  const ENROLEMENT = {
    manual_key: CLE_MANUELLE,
    otpauth_uri: URI_OTPAUTH,
    issuer: "Saas Établissement",
    account_name: EMAIL,
  };

  it("enrôle un compte connecté : QR code, clé manuelle, codes de secours une seule fois, puis espace", async () => {
    const fetchMock = installerFetch(
      reponse(200, {
        mfa_enabled: false,
        mfa_required: false,
        recovery_codes_remaining: 0,
      }),
      reponse(200, ENROLEMENT),
      reponse(200, { enabled: true, recovery_codes: CODES_SECOURS }),
    );
    const user = userEvent.setup();
    render(<ConfigurationMfa />);

    await user.click(
      await screen.findByRole("button", {
        name: "Configurer l'authentification multifacteur",
      }),
    );

    const qr = await screen.findByRole("img", {
      name: `Code QR d'enrôlement pour ${EMAIL}`,
    });
    expect(qr.querySelector("svg")).not.toBeNull();
    expect(screen.getByText("1. Scannez le code QR")).toBeInTheDocument();
    expect(screen.getByText(CLE_MANUELLE)).toBeInTheDocument();
    expect(fetchMock.mock.calls[0]?.[0]).toBe("/api/auth/mfa");
    expect(fetchMock.mock.calls[1]?.[0]).toBe("/api/auth/mfa/enroll");
    expect(corpsAppel(fetchMock, 1)).toEqual({});

    await user.type(screen.getByLabelText(/^Code à 6 chiffres/), "12");
    await user.click(
      screen.getByRole("button", {
        name: "Activer l'authentification multifacteur",
      }),
    );
    expect(
      await screen.findByText(
        "Le code de vérification doit comporter 6 chiffres.",
      ),
    ).toBeInTheDocument();
    expect(fetchMock).toHaveBeenCalledTimes(2);

    await user.clear(screen.getByLabelText(/^Code à 6 chiffres/));
    await user.type(screen.getByLabelText(/^Code à 6 chiffres/), "123456");
    await user.click(
      screen.getByRole("button", {
        name: "Activer l'authentification multifacteur",
      }),
    );

    expect(
      await screen.findByText("Authentification multifacteur activée."),
    ).toBeInTheDocument();
    expect(
      screen.getByText(
        /Ces codes ne seront plus affichés après avoir quitté cet écran\./,
      ),
    ).toBeInTheDocument();
    const liste = screen.getByRole("list", { name: "Codes de secours" });
    expect(within(liste).getAllByRole("listitem")).toHaveLength(10);
    for (const code of CODES_SECOURS) {
      expect(within(liste).getByText(code)).toBeInTheDocument();
    }
    expect(fetchMock.mock.calls[2]?.[0]).toBe("/api/auth/mfa/confirm");
    expect(corpsAppel(fetchMock, 2)).toEqual({ code: "123456" });

    await user.click(
      screen.getByRole("button", {
        name: "J'ai enregistré mes codes — continuer",
      }),
    );
    expect(naviguerMock).toHaveBeenCalledWith("/espace");
  });

  it("indique que le MFA est déjà actif sur le compte connecté", async () => {
    installerFetch(
      reponse(200, {
        mfa_enabled: true,
        mfa_required: false,
        recovery_codes_remaining: 10,
      }),
    );
    const user = userEvent.setup();
    render(<ConfigurationMfa />);

    expect(
      await screen.findByText(
        "L'authentification multifacteur est déjà active sur ce compte.",
      ),
    ).toBeInTheDocument();
    await user.click(
      screen.getByRole("button", { name: "Retour à l'espace" }),
    );
    expect(naviguerMock).toHaveBeenCalledWith("/espace");
  });

  it("ramène à la connexion quand la session n'est pas valide", async () => {
    const fetchMock = installerFetch(erreurApi(401, "SESSION_INVALID"));
    const user = userEvent.setup();
    render(<ConfigurationMfa />);

    expect(
      await screen.findByText("Votre session n'est pas valide."),
    ).toBeInTheDocument();
    expect(fetchMock).toHaveBeenCalledTimes(1);
    await user.click(screen.getByRole("button", { name: "Se reconnecter" }));
    expect(naviguerMock).toHaveBeenCalledWith("/connexion");
  });

  it("enrôle un rôle sensible depuis le ticket de connexion et enchaîne sur le choix d'établissement", async () => {
    enregistrerEnrolementMfa({
      mfa_enrollment_ticket: "ticket-enrolement-court",
      mfa_enrollment_expires_in: 600,
      user_id: "u-1",
      email: EMAIL,
    });
    const fetchMock = installerFetch(
      reponse(200, ENROLEMENT),
      reponse(200, {
        enabled: true,
        recovery_codes: CODES_SECOURS,
        selection_required: true,
        selection_ticket: "ticket-selection-post-mfa",
        selection_expires_in: 300,
        user_id: "u-1",
        email: EMAIL,
        memberships: [ALPHA, BETA],
      }),
    );
    const user = userEvent.setup();
    render(<ConfigurationMfa />);

    expect(await screen.findByText(EMAIL)).toBeInTheDocument();
    await user.click(
      screen.getByRole("button", {
        name: "Configurer l'authentification multifacteur",
      }),
    );

    expect(
      await screen.findByRole("img", {
        name: `Code QR d'enrôlement pour ${EMAIL}`,
      }),
    ).toBeInTheDocument();
    expect(fetchMock.mock.calls[0]?.[0]).toBe("/api/auth/mfa/enroll");
    expect(corpsAppel(fetchMock, 0)).toEqual({
      enrollment_ticket: "ticket-enrolement-court",
    });

    await user.type(screen.getByLabelText(/^Code à 6 chiffres/), "123456");
    await user.click(
      screen.getByRole("button", {
        name: "Activer l'authentification multifacteur",
      }),
    );

    await screen.findByText("Authentification multifacteur activée.");
    expect(fetchMock.mock.calls[1]?.[0]).toBe("/api/auth/mfa/confirm");
    expect(corpsAppel(fetchMock, 1)).toEqual({
      enrollment_ticket: "ticket-enrolement-court",
      code: "123456",
    });
    expect(window.sessionStorage.getItem(CLE_ENROLEMENT_MFA)).toBeNull();

    await user.click(
      screen.getByRole("button", {
        name: "J'ai enregistré mes codes — continuer",
      }),
    );
    expect(naviguerMock).toHaveBeenCalledWith("/connexion/etablissement");
    expect(lireSelection()?.selection_ticket).toBe("ticket-selection-post-mfa");
    expect(lireSelection()?.memberships).toEqual([ALPHA, BETA]);
  });

  it("enrôle un rôle sensible mono-établissement et ouvre directement l'espace", async () => {
    enregistrerEnrolementMfa({
      mfa_enrollment_ticket: "ticket-enrolement-court",
      mfa_enrollment_expires_in: 600,
      user_id: "u-1",
      email: EMAIL,
    });
    const fetchMock = installerFetch(
      reponse(200, ENROLEMENT),
      reponse(200, {
        enabled: true,
        recovery_codes: CODES_SECOURS,
        selection_required: false,
        user_id: "u-1",
        email: EMAIL,
        tenant: ALPHA,
        memberships: [ALPHA],
      }),
    );
    const user = userEvent.setup();
    render(<ConfigurationMfa />);

    await user.click(
      await screen.findByRole("button", {
        name: "Configurer l'authentification multifacteur",
      }),
    );
    await screen.findByRole("img", {
      name: `Code QR d'enrôlement pour ${EMAIL}`,
    });
    await user.type(screen.getByLabelText(/^Code à 6 chiffres/), "123456");
    await user.click(
      screen.getByRole("button", {
        name: "Activer l'authentification multifacteur",
      }),
    );
    await screen.findByText("Authentification multifacteur activée.");
    expect(fetchMock).toHaveBeenCalledTimes(2);

    await user.click(
      screen.getByRole("button", {
        name: "J'ai enregistré mes codes — continuer",
      }),
    );
    expect(naviguerMock).toHaveBeenCalledWith("/espace");
  });

  it("renvoie à la connexion le propriétaire d'une école fermée, ses codes de secours lus", async () => {
    enregistrerEnrolementMfa({
      mfa_enrollment_ticket: "ticket-enrolement-court",
      mfa_enrollment_expires_in: 600,
      user_id: "u-1",
      email: EMAIL,
    });
    // Aucune session ne s'ouvre : la réponse n'a que les codes.
    installerFetch(
      reponse(200, ENROLEMENT),
      reponse(200, { enabled: true, recovery_codes: CODES_SECOURS }),
    );
    const user = userEvent.setup();
    render(<ConfigurationMfa />);

    await user.click(
      await screen.findByRole("button", {
        name: "Configurer l'authentification multifacteur",
      }),
    );
    await user.type(await screen.findByLabelText(/^Code à 6 chiffres/), "123456");
    await user.click(
      screen.getByRole("button", { name: "Activer l'authentification multifacteur" }),
    );
    expect(await screen.findByText(CODES_SECOURS[0]!)).toBeInTheDocument();
    await user.click(
      screen.getByRole("button", {
        name: "J'ai enregistré mes codes — continuer",
      }),
    );
    expect(naviguerMock).toHaveBeenCalledTimes(1);
    expect(naviguerMock).toHaveBeenCalledWith("/connexion");
  });

  it("affiche une erreur de champ pour un code invalide et un délai pour une limitation", async () => {
    const fetchMock = installerFetch(
      reponse(200, {
        mfa_enabled: false,
        mfa_required: false,
        recovery_codes_remaining: 0,
      }),
      reponse(200, ENROLEMENT),
      erreurApi(401, "MFA_CODE_INVALID"),
      erreurApi(429, "TOO_MANY_ATTEMPTS", [], undefined, {
        "Retry-After": "5",
      }),
    );
    const user = userEvent.setup();
    render(<ConfigurationMfa />);

    await user.click(
      await screen.findByRole("button", {
        name: "Configurer l'authentification multifacteur",
      }),
    );
    await screen.findByRole("img", {
      name: `Code QR d'enrôlement pour ${EMAIL}`,
    });

    await user.type(screen.getByLabelText(/^Code à 6 chiffres/), "000000");
    await user.click(
      screen.getByRole("button", {
        name: "Activer l'authentification multifacteur",
      }),
    );
    expect(
      await screen.findByText("Code de vérification invalide ou expiré."),
    ).toBeInTheDocument();
    expect(screen.queryByText(/Message serveur brut/)).not.toBeInTheDocument();

    await user.clear(screen.getByLabelText(/^Code à 6 chiffres/));
    await user.type(screen.getByLabelText(/^Code à 6 chiffres/), "000000");
    await user.click(
      screen.getByRole("button", {
        name: "Activer l'authentification multifacteur",
      }),
    );
    expect(
      await screen.findByText(
        "Trop de tentatives de vérification. Réessayez dans quelques instants.",
      ),
    ).toBeInTheDocument();
    expect(
      screen.getByText(
        "Délai conseillé avant une nouvelle tentative : 5 secondes.",
      ),
    ).toBeInTheDocument();
    expect(fetchMock).toHaveBeenCalledTimes(4);
    expect(
      screen.queryByText("Authentification multifacteur activée."),
    ).not.toBeInTheDocument();
  });

  const ETAT_SANS_MFA = {
    mfa_enabled: false,
    mfa_required: false,
    recovery_codes_remaining: 0,
  };

  async function ouvrirConfiguration(
    user: ReturnType<typeof userEvent.setup>,
  ) {
    render(<ConfigurationMfa />);
    await user.click(
      await screen.findByRole("button", {
        name: "Configurer l'authentification multifacteur",
      }),
    );
  }

  async function confirmerIdentite(user: ReturnType<typeof userEvent.setup>) {
    const dialogue = await screen.findByRole("dialog", {
      name: "Confirmer votre identité",
    });
    await user.type(
      within(dialogue).getByLabelText(/^Mot de passe/),
      "MotDePasse2026!",
    );
    await user.click(within(dialogue).getByRole("button", { name: "Confirmer" }));
  }

  it("fait confirmer l'identité avant de préparer le second facteur, puis reprend", async () => {
    const fetchMock = installerFetch(
      reponse(200, ETAT_SANS_MFA),
      erreurApi(401, "STEP_UP_REQUIRED"),
      reponse(200, { verified: true, expires_in: 300 }),
      reponse(200, ENROLEMENT),
    );
    const user = userEvent.setup();
    await ouvrirConfiguration(user);

    // Sans second facteur actif, seul le mot de passe peut confirmer.
    const dialogue = await screen.findByRole("dialog", {
      name: "Confirmer votre identité",
    });
    expect(
      within(dialogue).queryByRole("button", {
        name: "Utiliser un code d'authentification",
      }),
    ).not.toBeInTheDocument();
    await confirmerIdentite(user);

    expect(
      await screen.findByRole("img", {
        name: `Code QR d'enrôlement pour ${EMAIL}`,
      }),
    ).toBeInTheDocument();
    expect(fetchMock.mock.calls.map(([url]) => url)).toEqual([
      "/api/auth/mfa",
      "/api/auth/mfa/enroll",
      "/api/auth/step-up",
      "/api/auth/mfa/enroll",
    ]);
    expect(corpsAppel(fetchMock, 2)).toEqual({
      password: "MotDePasse2026!",
      action: "mfa.enroll",
    });
    expect(screen.queryByRole("dialog")).not.toBeInTheDocument();
  });

  it("redemande la confirmation si elle a expiré au moment d'activer, avec le même code", async () => {
    const fetchMock = installerFetch(
      reponse(200, ETAT_SANS_MFA),
      reponse(200, ENROLEMENT),
      erreurApi(401, "STEP_UP_REQUIRED"),
      reponse(200, { verified: true, expires_in: 300 }),
      reponse(200, { enabled: true, recovery_codes: CODES_SECOURS }),
    );
    const user = userEvent.setup();
    await ouvrirConfiguration(user);
    await user.type(await screen.findByLabelText(/^Code à 6 chiffres/), "123456");
    await user.click(
      screen.getByRole("button", {
        name: "Activer l'authentification multifacteur",
      }),
    );
    await confirmerIdentite(user);

    expect(
      await screen.findByText("Authentification multifacteur activée."),
    ).toBeInTheDocument();
    expect(fetchMock.mock.calls[4]?.[0]).toBe("/api/auth/mfa/confirm");
    expect(corpsAppel(fetchMock, 4)).toEqual({ code: "123456" });
  });

  it("ne prépare rien si l'identité n'est pas confirmée", async () => {
    const fetchMock = installerFetch(
      reponse(200, ETAT_SANS_MFA),
      erreurApi(401, "STEP_UP_REQUIRED"),
    );
    const user = userEvent.setup();
    await ouvrirConfiguration(user);

    await user.click(await screen.findByRole("button", { name: "Annuler" }));

    await waitFor(() =>
      expect(screen.queryByRole("dialog")).not.toBeInTheDocument(),
    );
    expect(
      screen.getByRole("button", {
        name: "Configurer l'authentification multifacteur",
      }),
    ).toBeEnabled();
    expect(fetchMock).toHaveBeenCalledTimes(2);
    expect(naviguerMock).not.toHaveBeenCalled();
  });

  it("signale l'expiration du ticket d'enrôlement et efface le ticket", async () => {
    enregistrerEnrolementMfa({
      mfa_enrollment_ticket: "ticket-enrolement-expire",
      mfa_enrollment_expires_in: 600,
      user_id: "u-1",
      email: EMAIL,
    });
    installerFetch(erreurApi(401, "MFA_ENROLLMENT_TICKET_INVALID"));
    const user = userEvent.setup();
    render(<ConfigurationMfa />);

    await user.click(
      await screen.findByRole("button", {
        name: "Configurer l'authentification multifacteur",
      }),
    );

    expect(
      await screen.findByText("Votre session d'enrôlement a expiré."),
    ).toBeInTheDocument();
    expect(window.sessionStorage.getItem(CLE_ENROLEMENT_MFA)).toBeNull();
    await user.click(screen.getByRole("button", { name: "Se reconnecter" }));
    expect(naviguerMock).toHaveBeenCalledWith("/connexion");
  });

  it("propose de réessayer quand la confirmation échoue pour une panne", async () => {
    const fetchMock = installerFetch(
      reponse(200, {
        mfa_enabled: false,
        mfa_required: false,
        recovery_codes_remaining: 0,
      }),
      reponse(200, ENROLEMENT),
      new Error("ECONNRESET"),
      reponse(200, { enabled: true, recovery_codes: CODES_SECOURS }),
    );
    const user = userEvent.setup();
    render(<ConfigurationMfa />);

    await user.click(
      await screen.findByRole("button", {
        name: "Configurer l'authentification multifacteur",
      }),
    );
    await screen.findByRole("img", {
      name: `Code QR d'enrôlement pour ${EMAIL}`,
    });
    await user.type(screen.getByLabelText(/^Code à 6 chiffres/), "123456");
    await user.click(
      screen.getByRole("button", {
        name: "Activer l'authentification multifacteur",
      }),
    );

    await user.click(await screen.findByRole("button", { name: "Réessayer" }));
    expect(
      await screen.findByText("Authentification multifacteur activée."),
    ).toBeInTheDocument();
    expect(fetchMock).toHaveBeenCalledTimes(4);
  });
});

describe("StepUpDialog", () => {
  function Harnais({ onVerified }: { onVerified: () => void }) {
    const [open, setOpen] = React.useState(true);
    return (
      <>
        <button type="button" onClick={() => setOpen(true)}>
          Rouvrir
        </button>
        <StepUpDialog
          open={open}
          onOpenChange={setOpen}
          action="factures.annuler"
          onVerified={onVerified}
        />
      </>
    );
  }

  it("affiche le titre et la description par défaut, refuse un mot de passe vide", async () => {
    const fetchMock = installerFetch();
    const onVerified = vi.fn();
    const user = userEvent.setup();
    render(<Harnais onVerified={onVerified} />);

    const dialogue = await screen.findByRole("dialog", {
      name: "Confirmer votre identité",
    });
    expect(
      within(dialogue).getByText(
        "Pour votre sécurité, confirmez à nouveau votre identité avant de poursuivre cette action sensible.",
      ),
    ).toBeInTheDocument();

    await user.click(screen.getByRole("button", { name: "Confirmer" }));
    expect(
      await screen.findByText("Le mot de passe est obligatoire."),
    ).toBeInTheDocument();
    expect(fetchMock).not.toHaveBeenCalled();
    expect(onVerified).not.toHaveBeenCalled();
  });

  it("réauthentifie par mot de passe, transmet l'action et appelle onVerified en fermant le dialogue", async () => {
    const fetchMock = installerFetch(reponse(200, { verified: true, expires_in: 300 }));
    const onVerified = vi.fn();
    const user = userEvent.setup();
    render(<Harnais onVerified={onVerified} />);

    await screen.findByRole("dialog", { name: "Confirmer votre identité" });
    await user.type(
      screen.getByLabelText(/^Mot de passe/),
      "MotDePasse2026!",
    );
    await user.click(screen.getByRole("button", { name: "Confirmer" }));

    await waitFor(() => expect(onVerified).toHaveBeenCalledTimes(1));
    expect(fetchMock).toHaveBeenCalledTimes(1);
    expect(fetchMock.mock.calls[0]?.[0]).toBe("/api/auth/step-up");
    expect((fetchMock.mock.calls[0]?.[1] as RequestInit).method).toBe("POST");
    expect(corpsAppel(fetchMock, 0)).toEqual({
      password: "MotDePasse2026!",
      action: "factures.annuler",
    });
    await waitFor(() =>
      expect(screen.queryByRole("dialog")).not.toBeInTheDocument(),
    );
  });

  it("bascule vers le code TOTP puis le code de secours", async () => {
    const fetchMock = installerFetch(
      reponse(200, { verified: true, expires_in: 300 }),
      reponse(200, { verified: true, expires_in: 300 }),
    );
    const onVerified = vi.fn();
    const user = userEvent.setup();
    render(<Harnais onVerified={onVerified} />);

    await screen.findByRole("dialog", { name: "Confirmer votre identité" });
    await user.click(
      screen.getByRole("button", {
        name: "Utiliser un code d'authentification",
      }),
    );
    const champCode = screen.getByLabelText(/^Code à 6 chiffres/);
    await user.type(champCode, "12");
    await user.click(screen.getByRole("button", { name: "Confirmer" }));
    expect(
      await screen.findByText("Le code de vérification doit comporter 6 chiffres."),
    ).toBeInTheDocument();
    expect(fetchMock).not.toHaveBeenCalled();

    await user.clear(champCode);
    await user.type(champCode, "123456");
    await user.click(screen.getByRole("button", { name: "Confirmer" }));
    await waitFor(() => expect(onVerified).toHaveBeenCalledTimes(1));
    expect(corpsAppel(fetchMock, 0)).toEqual({
      code: "123456",
      action: "factures.annuler",
    });

    // Le dialogue se rouvre réinitialisé au mot de passe : on rebascule en
    // code puis en code de secours.
    await waitFor(() =>
      expect(screen.queryByRole("dialog")).not.toBeInTheDocument(),
    );
    await user.click(screen.getByRole("button", { name: "Rouvrir" }));
    await screen.findByRole("dialog", { name: "Confirmer votre identité" });
    await user.click(
      screen.getByRole("button", {
        name: "Utiliser un code d'authentification",
      }),
    );
    await user.click(
      screen.getByRole("button", { name: "Utiliser un code de secours" }),
    );
    await user.type(screen.getByLabelText(/^Code de secours/), "AAAAA-BBBBB");
    await user.click(screen.getByRole("button", { name: "Confirmer" }));
    await waitFor(() => expect(onVerified).toHaveBeenCalledTimes(2));
    expect(corpsAppel(fetchMock, 1)).toEqual({
      recovery_code: "AAAAA-BBBBB",
      action: "factures.annuler",
    });
  });

  it("affiche un refus générique, bascule au mot de passe si le MFA n'est pas actif et relaie le Retry-After", async () => {
    const fetchMock = installerFetch(
      erreurApi(401, "STEP_UP_FAILED"),
      erreurApi(409, "MFA_NOT_ENABLED"),
      erreurApi(429, "TOO_MANY_ATTEMPTS", [], undefined, {
        "Retry-After": "30",
      }),
      new Error("ECONNREFUSED"),
    );
    const onVerified = vi.fn();
    const user = userEvent.setup();
    render(<Harnais onVerified={onVerified} />);

    await screen.findByRole("dialog", { name: "Confirmer votre identité" });
    await user.type(screen.getByLabelText(/^Mot de passe/), "MauvaisMotDePasse");
    await user.click(screen.getByRole("button", { name: "Confirmer" }));

    expect(
      await screen.findByText("Réauthentification refusée."),
    ).toBeInTheDocument();
    expect(
      screen.getByText("Vérifiez les informations saisies et réessayez."),
    ).toBeInTheDocument();
    expect(screen.queryByText(/Message serveur brut/)).not.toBeInTheDocument();
    expect(onVerified).not.toHaveBeenCalled();

    await user.click(
      screen.getByRole("button", {
        name: "Utiliser un code d'authentification",
      }),
    );
    await user.type(screen.getByLabelText(/^Code à 6 chiffres/), "123456");
    await user.click(screen.getByRole("button", { name: "Confirmer" }));

    expect(
      await screen.findByText(
        "L'authentification multifacteur n'est pas active sur ce compte.",
      ),
    ).toBeInTheDocument();
    expect(
      screen.getByText("Confirmez avec votre mot de passe."),
    ).toBeInTheDocument();
    expect(screen.getByLabelText(/^Mot de passe/)).toBeInTheDocument();

    await user.type(screen.getByLabelText(/^Mot de passe/), "MotDePasse2026!");
    await user.click(screen.getByRole("button", { name: "Confirmer" }));
    expect(
      await screen.findByText(
        "Trop de tentatives de vérification. Réessayez dans quelques instants.",
      ),
    ).toBeInTheDocument();
    expect(
      screen.getByText(
        "Délai conseillé avant une nouvelle tentative : 30 secondes.",
      ),
    ).toBeInTheDocument();

    await user.clear(screen.getByLabelText(/^Mot de passe/));
    await user.type(screen.getByLabelText(/^Mot de passe/), "MotDePasse2026!");
    await user.click(screen.getByRole("button", { name: "Confirmer" }));
    expect(await screen.findByRole("button", { name: "Réessayer" })).toBeInTheDocument();
    expect(fetchMock).toHaveBeenCalledTimes(4);
    expect(onVerified).not.toHaveBeenCalled();
  });
});

describe("StepUpDialog — application d'authentification tout juste ajoutée", () => {
  it("demande le mot de passe tant qu'elle n'a pas servi à se connecter", async () => {
    const fetchMock = installerFetch(
      erreurApi(409, "MFA_FIRST_LOGIN_REQUIRED"),
      reponse(200, { verified: true, expires_in: 300 }),
    );
    const onVerified = vi.fn();
    const user = userEvent.setup();
    render(<StepUpDialog open onOpenChange={vi.fn()} onVerified={onVerified} />);

    await user.click(
      await screen.findByRole("button", {
        name: "Utiliser un code d'authentification",
      }),
    );
    await user.type(screen.getByLabelText(/^Code à 6 chiffres/), "123456");
    await user.click(screen.getByRole("button", { name: "Confirmer" }));

    expect(
      await screen.findByText(
        "Le code d'authentification servira ici après votre prochaine connexion.",
      ),
    ).toBeInTheDocument();
    expect(
      screen.getByText("Confirmez avec votre mot de passe."),
    ).toBeInTheDocument();
    await user.type(screen.getByLabelText(/^Mot de passe/), "MotDePasse2026!");
    await user.click(screen.getByRole("button", { name: "Confirmer" }));
    await waitFor(() => expect(onVerified).toHaveBeenCalledTimes(1));
    expect(corpsAppel(fetchMock, 1)).toEqual({ password: "MotDePasse2026!" });
  });
});

describe("LoginForm — orientation MFA", () => {
  async function seConnecter(
    user: ReturnType<typeof userEvent.setup>,
    motDePasse = "MotDePasse2026!",
  ) {
    await user.type(screen.getByLabelText(/^Adresse e-mail/), EMAIL);
    await user.type(screen.getByLabelText(/^Mot de passe/), motDePasse);
    await user.click(screen.getByRole("button", { name: "Se connecter" }));
  }

  it("conserve le défi MFA en sessionStorage et ouvre la vérification", async () => {
    window.localStorage.setItem("saas.ancien", "valeur");
    installerFetch(
      reponse(200, {
        mfa_required: true,
        mfa_ticket: "ticket-defi-court",
        mfa_expires_in: 300,
        user_id: "u-1",
        email: EMAIL,
      }),
    );
    const user = userEvent.setup();
    render(<LoginForm />);

    await seConnecter(user);

    await waitFor(() =>
      expect(naviguerMock).toHaveBeenCalledWith("/connexion/mfa"),
    );
    expect(lireDefiMfa()?.mfa_ticket).toBe("ticket-defi-court");
    expect(lireDefiMfa()?.email).toBe(EMAIL);
    expect(window.localStorage.getItem("saas.ancien")).toBeNull();
  });

  it("conserve le ticket d'enrôlement et ouvre la configuration pour un rôle sensible", async () => {
    installerFetch(
      reponse(200, {
        mfa_enrollment_required: true,
        mfa_enrollment_ticket: "ticket-enrolement-court",
        mfa_enrollment_expires_in: 600,
        user_id: "u-1",
        email: EMAIL,
      }),
    );
    const user = userEvent.setup();
    render(<LoginForm />);

    await seConnecter(user);

    await waitFor(() =>
      expect(naviguerMock).toHaveBeenCalledWith("/mfa/configuration"),
    );
    expect(lireEnrolementMfa()?.mfa_enrollment_ticket).toBe(
      "ticket-enrolement-court",
    );
    expect(window.sessionStorage.getItem(CLE_DEFI_MFA)).toBeNull();
  });
});
