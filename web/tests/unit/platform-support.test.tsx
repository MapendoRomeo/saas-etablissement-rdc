import { screen, waitFor, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { afterEach, describe, expect, it, vi } from "vitest";
import { AbonnementEtablissement } from "@/features/abonnements/abonnement-etablissement";
import {
  DiagnosticSupport,
  EcranSupport,
  dureesAdmises,
} from "@/features/abonnements/support";
import type { AccesSupport } from "@/features/abonnements/types";
import { rendreEcran, simulerApi } from "../aide/ecran";

const DEMANDE: AccesSupport = {
  id: "s-1",
  tenant: { id: "t-9", name: "Institut Lumière" },
  agent: { user_id: "u-9", label: "agent@plateforme.test" },
  ticket: "TCK-1042",
  reason: "Bulletins introuvables après publication",
  duration_minutes: 60,
  status: "requested",
  requested_at: "2026-12-24T08:00:00Z",
  request_expires_at: "2026-12-31T08:00:00Z",
  decided_by: null,
  decided_at: null,
  decision_note: null,
  starts_at: null,
  expires_at: null,
  revoked_at: null,
  revoked_by_platform: false,
  revocation_reason: null,
  use_count: 0,
  last_used_at: null,
};
const EN_COURS: AccesSupport = {
  ...DEMANDE,
  id: "s-2",
  ticket: "TCK-1050",
  status: "active",
  starts_at: "2026-12-24T09:00:00Z",
  expires_at: "2026-12-24T10:00:00Z",
  use_count: 2,
};
const page = (items: AccesSupport[]) => ({
  corps: { items, page: 1, page_size: 25, total: items.length },
});
const AGENT = { platform_permissions: ["saas.support.access"] };

afterEach(() => vi.unstubAllGlobals());

describe("accès support, côté plateforme", () => {
  it("ne propose que les durées admises par les paramètres", () => {
    expect(dureesAdmises(480)).toEqual([30, 60, 120, 240, 480]);
    expect(dureesAdmises(120)).toEqual([30, 60, 120]);
    // Sous la demi-heure, il reste la durée réglée.
    expect(dureesAdmises(20)).toEqual([20]);
  });

  it("demande un accès motivé et borné", async () => {
    const user = userEvent.setup();
    const appels = simulerApi({
      "GET /platform/support": page([]),
      // Seule la recherche atteint le cent unième établissement ; le serveur
      // écarte ceux qui ne sont pas ouverts.
      "GET /platform/tenants": ({ recherche }) => ({
        corps: {
          items:
            recherche.get("q") === "lumière"
              ? [{ id: "t-9", code: "lumiere", name: "Institut Lumière", status: "active" }]
              : Array.from({ length: 20 }, (_, rang) => ({
                  id: `t-1${rang}`,
                  code: `autre-${rang}`,
                  name: `Autre école ${rang + 1}`,
                  status: "active",
                })),
          page: 1,
          page_size: 20,
          total: recherche.get("q") ? 1 : 101,
        },
      }),
      "POST /platform/support": { statut: 201, corps: DEMANDE },
    });
    rendreEcran(<EcranSupport />, { url: "/plateforme/support", session: AGENT });
    await user.click(await screen.findByRole("button", { name: "Demander un accès" }));
    const panneau = await screen.findByRole("dialog", {
      name: "Demander un accès support",
    });
    await user.click(within(panneau).getByLabelText("Établissement"));
    expect(
      await screen.findByText("20 premiers sur 101 : précisez votre recherche."),
    ).toBeVisible();
    await user.type(within(panneau).getByLabelText("Établissement"), "lumière");
    await user.click(await screen.findByRole("option", { name: /Institut Lumière/ }));
    const choix = appels.mock.calls
      .map(([appel]) => appel)
      .filter(({ chemin }) => chemin === "/platform/tenants");
    expect(choix.every(({ recherche }) => recherche.get("status") === "active")).toBe(true);
    await user.type(within(panneau).getByLabelText("Ticket"), "TCK-1042");
    await user.type(
      within(panneau).getByLabelText("Motif"),
      "Bulletins introuvables après publication",
    );
    await user.click(within(panneau).getByRole("radio", { name: "1 h" }));
    await user.click(within(panneau).getByRole("button", { name: "Envoyer la demande" }));
    await waitFor(() =>
      expect(screen.queryByRole("dialog")).not.toBeInTheDocument(),
    );
    const envoi = appels.mock.calls.find(([appel]) => appel.methode === "POST")![0];
    expect(envoi.corps).toEqual({
      tenant_id: "t-9",
      ticket: "TCK-1042",
      reason: "Bulletins introuvables après publication",
      duration_minutes: 60,
    });
  });

  it("débloque un compte par un lien, son identité vérifiée autrement que par e-mail", async () => {
    const user = userEvent.setup({ delay: null });
    let confirme = false;
    const appels = simulerApi({
      "GET /platform/support": page([]),
      "POST /platform/accounts/mfa-replacement": () =>
        confirme
          ? { statut: 201, corps: { email_sent: true, expires_at: "2026-12-25T21:00:00Z" } }
          : {
              statut: 401,
              corps: { code: "STEP_UP_REQUIRED", message: "À confirmer.", details: [] },
            },
      "POST /api/auth/step-up": () => {
        confirme = true;
        return { corps: { verified: true, expires_in: 300 } };
      },
    });
    rendreEcran(<EcranSupport />, { url: "/plateforme/support", session: AGENT });
    await user.click(await screen.findByRole("button", { name: "Débloquer un compte" }));
    const panneau = await screen.findByRole("dialog", { name: "Débloquer un compte" });
    expect(within(panneau).getByText("Vérifiez d'abord son identité.")).toBeVisible();
    await user.type(
      within(panneau).getByLabelText("Adresse exacte du compte"),
      "comptable@ecole.test",
    );
    await user.type(within(panneau).getByLabelText("Motif"), "Téléphone volé");
    await user.click(within(panneau).getByRole("button", { name: "Envoyer le lien" }));
    const identite = await screen.findByRole("dialog", { name: "Confirmer votre identité" });
    await user.type(within(identite).getByLabelText(/Mot de passe/), "secret-de-test");
    await user.click(within(identite).getByRole("button", { name: "Confirmer" }));

    expect(
      await screen.findByText("Lien envoyé à comptable@ecole.test."),
    ).toBeInTheDocument();
    expect(screen.getByText(/L'ancien second facteur reste en place/)).toBeInTheDocument();
    const envois = appels.mock.calls
      .map(([appel]) => appel)
      .filter(({ chemin }) => chemin === "/platform/accounts/mfa-replacement");
    expect(envois).toHaveLength(2);
    expect(envois[1]!.corps).toEqual({
      email: "comptable@ecole.test",
      reason: "Téléphone volé",
    });
  });

  it("n'ouvre le diagnostic que sur son propre accès en cours", async () => {
    simulerApi({
      "GET /platform/support": page([
        { ...EN_COURS, mine: true },
        { ...EN_COURS, id: "s-3", mine: false },
        { ...DEMANDE, mine: true },
      ]),
    });
    rendreEcran(<EcranSupport />, { url: "/plateforme/support", session: AGENT });
    const tableau = await screen.findByRole("table", { name: "Accès support" });
    const liens = within(tableau).getAllByRole("link", { name: "Ouvrir le diagnostic" });
    expect(liens).toHaveLength(1);
    expect(liens[0]).toHaveAttribute("href", "/plateforme/support/s-2");
    expect(within(tableau).getAllByRole("button", { name: "Retirer" })).toHaveLength(1);
  });

  it("dit qu'une consultation est tracée et n'en relance aucune seule", async () => {
    const appels = simulerApi({
      "GET /platform/support/s-2/diagnostic": {
        corps: {
          access: EN_COURS,
          diagnostic: {
            establishment: {
              name: "Institut Lumière",
              status: "active",
              base_currency: "USD",
              timezone: "Africa/Kinshasa",
            },
            active_year: null,
            periods: [],
            counts: {
              classes: 4,
              students: 120,
              enrollments: 118,
              teachers: 9,
              subjects: 14,
              fees: 3,
              members: 15,
              pending_invitations: 0,
            },
            signals: {
              expired_invitations: 2,
              failed_exports: 0,
              quarantined_documents: 0,
            },
            recent_activity: [
              {
                action: "reportcard.published",
                resource_type: "report_card",
                request_id: "req_1",
                created_at: "2026-12-24T08:30:00Z",
              },
            ],
          },
        },
      },
    });
    rendreEcran(<DiagnosticSupport id="s-2" />, {
      url: "/plateforme/support/s-2",
      session: AGENT,
    });
    expect(
      await screen.findByText(/Mode support, jusqu'à 11:00/),
    ).toBeInTheDocument();
    expect(screen.getByText(/Consultation n° 2, inscrite dans le journal/)).toBeInTheDocument();
    expect(screen.getAllByText("reportcard.published").length).toBeGreaterThan(0);
    expect(appels).toHaveBeenCalledTimes(1);
  });

  it("explique un accès refusé ou révoqué", async () => {
    simulerApi({
      "GET /platform/support/s-2/diagnostic": {
        statut: 403,
        corps: {
          code: "SUPPORT_ACCESS_INACTIVE",
          message: "Aucun accès en cours : l'établissement l'a révoqué.",
          details: [],
          request_id: "req_9",
        },
      },
    });
    rendreEcran(<DiagnosticSupport id="s-2" />, {
      url: "/plateforme/support/s-2",
      session: AGENT,
    });
    expect(
      await screen.findByText("Aucun accès en cours : l'établissement l'a révoqué."),
    ).toBeInTheDocument();
    expect(screen.queryByText(/Mode support/)).not.toBeInTheDocument();
  });
});

describe("abonnement vu par l'établissement", () => {
  const sansAbonnement = {
    "GET /subscriptions/current": { corps: { subscription: null } },
    "GET /subscriptions/invoices": {
      corps: { items: [], page: 1, page_size: 25, total: 0 },
    },
  };

  it("autorise une demande après avoir dit ce qui sera visible et confirmé l'identité", async () => {
    const user = userEvent.setup();
    let acces: AccesSupport[] = [DEMANDE];
    let confirme = false;
    const appels = simulerApi({
      ...sansAbonnement,
      "GET /subscriptions/support": () => ({ corps: { items: acces, limit: 100 } }),
      "POST /subscriptions/support/s-1/approve": () => {
        if (!confirme) {
          return {
            statut: 401,
            corps: { code: "STEP_UP_REQUIRED", message: "Confirmez.", details: [], request_id: "r" },
          };
        }
        acces = [{ ...EN_COURS, id: "s-1" }];
        return { corps: acces[0] };
      },
      "POST /api/auth/step-up": () => {
        confirme = true;
        return { corps: { verified: true, expires_in: 300 } };
      },
    });
    rendreEcran(<AbonnementEtablissement />, {
      url: "/configuration/abonnement",
      session: { permissions: ["tenant.subscription.read", "tenant.settings.update"] },
    });
    expect(
      await screen.findByText("Aucun abonnement n'est enregistré pour votre établissement."),
    ).toBeInTheDocument();
    expect(await screen.findByText(DEMANDE.reason)).toBeInTheDocument();
    await user.click(screen.getByRole("button", { name: "Autoriser" }));
    const dialogue = await screen.findByRole("alertdialog");
    expect(dialogue).toHaveTextContent("pendant 1 heure, en lecture seule");
    expect(dialogue).toHaveTextContent("sans nom d'élève, note ni montant");
    await user.click(within(dialogue).getByRole("button", { name: "Autoriser l'accès" }));
    const identite = await screen.findByRole("dialog", { name: "Confirmer votre identité" });
    expect(screen.queryByText("Confirmez.")).toBeNull();
    await user.type(
      within(identite).getByLabelText(/Mot de passe/),
      "mot-de-passe-de-test{Enter}",
    );
    expect((await screen.findAllByText("En cours")).length).toBeGreaterThan(0);
    expect(
      appels.mock.calls.filter(([appel]) => appel.chemin.endsWith("/s-1/approve")),
    ).toHaveLength(2);
  });

  it("révoque un accès en cours avec un motif", async () => {
    const user = userEvent.setup();
    const appels = simulerApi({
      ...sansAbonnement,
      "GET /subscriptions/support": { corps: { items: [EN_COURS], limit: 100 } },
      "POST /subscriptions/support/s-2/revoke": {
        corps: { ...EN_COURS, status: "revoked" },
      },
    });
    rendreEcran(<AbonnementEtablissement />, {
      url: "/configuration/abonnement",
      session: { permissions: ["tenant.subscription.read", "tenant.settings.update"] },
    });
    await user.click((await screen.findAllByRole("button", { name: "Révoquer" }))[0]!);
    const panneau = await screen.findByRole("dialog", { name: "Révoquer l'accès" });
    await user.type(within(panneau).getByLabelText("Motif"), "Incident résolu");
    await user.click(within(panneau).getByRole("button", { name: "Révoquer l'accès" }));
    await waitFor(() =>
      expect(screen.queryByRole("dialog")).not.toBeInTheDocument(),
    );
    const envoi = appels.mock.calls.find(([appel]) => appel.methode === "POST")![0];
    expect(envoi.corps).toEqual({ note: "Incident résolu" });
  });

  it("ne laisse décider que la direction", async () => {
    simulerApi({
      ...sansAbonnement,
      "GET /subscriptions/support": {
        corps: { items: [DEMANDE, EN_COURS], limit: 100 },
      },
    });
    rendreEcran(<AbonnementEtablissement />, {
      url: "/configuration/abonnement",
      session: { permissions: ["tenant.subscription.read"] },
    });
    expect(await screen.findByText(/Seule la direction peut décider/)).toBeInTheDocument();
    for (const nom of ["Autoriser", "Refuser", "Révoquer"]) {
      expect(screen.queryByRole("button", { name: nom })).not.toBeInTheDocument();
    }
    expect(screen.queryByText(/dernières demandes/)).not.toBeInTheDocument();
  });

  it("dit que la liste s'arrête aux dernières demandes", async () => {
    simulerApi({
      ...sansAbonnement,
      "GET /subscriptions/support": {
        corps: {
          items: Array.from({ length: 100 }, (_, rang) => ({
            ...EN_COURS,
            id: `s-${rang}`,
            status: "expired",
          })),
          limit: 100,
        },
      },
    });
    rendreEcran(<AbonnementEtablissement />, {
      url: "/configuration/abonnement",
      session: { permissions: ["tenant.subscription.read"] },
    });
    expect(
      await screen.findByText(
        "Seules les 100 dernières demandes sont affichées. Votre journal d'audit les garde toutes.",
      ),
    ).toBeInTheDocument();
  });
});
