import * as React from "react";
import {
  fireEvent,
  screen,
  waitFor,
  within,
} from "@testing-library/react";
import userEvent, { type UserEvent } from "@testing-library/user-event";
import { afterEach, describe, expect, it, vi } from "vitest";
import { JournalAudit } from "@/features/audit/journal-audit";
import { rendreEcran } from "../aide/ecran";

/**
 * Écran du journal d'audit (US-03-07, US-18-03, FR-AUD-001..004, UX-IAM-07) :
 * `DataTable` en lecture seule (append-only) avec acteur, résultat, cible,
 * rôle/portée et `request_id`, filtres période, acteur choisi par son nom,
 * action, ressource, résultat et dates (plage inversée refusée), filtres de
 * cible (`?cible=`) et d'élément (`?ressource=`) retirables, panneau de détail avec
 * valeurs avant/après autorisées, IP, appareil et métadonnées JSON, pagination
 * serveur, export CSV journalisé (succès et refus `EXPORT_TOO_LARGE` /
 * `FORBIDDEN`), session expirée, accès refusé et panne. Aucune donnée réelle ;
 * identifiants synthétiques.
 */

const { naviguerMock } = vi.hoisted(() => ({ naviguerMock: vi.fn() }));

vi.mock("@/lib/navigation", () => ({
  naviguerVers: naviguerMock,
}));

const EVENEMENT_ID_1 = "0195f000-0000-7000-8000-000000000100";
const EVENEMENT_ID_2 = "0195f000-0000-7000-8000-000000000101";
const EVENEMENT_ID_3 = "0195f000-0000-7000-8000-000000000102";
const ACTOR_ID = "0195f000-0000-7000-8000-000000000010";
const TARGET_ID = "0195f000-0000-7000-8000-000000000020";
const MEMBERSHIP_ID = "0195f000-0000-7000-8000-000000000030";

const ENTETE_CSV =
  "﻿date,acteur,action,resultat,type_ressource,ressource_id,cible,role,portee,ip_address,appareil,avant,apres,request_id,metadonnees";
const CSV_EXPORT = `${ENTETE_CSV}\n2026-12-21T10:00:00Z,owner@example.rdc,iam.role_assigned,success,tenant_membership,${MEMBERSHIP_ID},m***@example.rdc,Enseignant,Établissement,203.0.113.10,Chrome · Windows,"{""status"":""active""}","{""status"":""assigned""}",req_audit_1,"{""role_code"":""ENSEIGNANT""}"\n2026-12-20T09:00:00Z,owner@example.rdc,iam.role_removed,success,tenant_membership,${MEMBERSHIP_ID},m***@example.rdc,Aide bibliothèque,Grade,203.0.113.10,Chrome · Windows,,,req_audit_2,"{""role_code"":""BIBLIO_AIDE""}"\n`;

const EVENEMENT_ASSIGNATION = {
  id: EVENEMENT_ID_1,
  created_at: "2026-12-21T10:00:00Z",
  actor_user_id: ACTOR_ID,
  actor_email: "owner@example.rdc",
  action: "iam.role_assigned",
  result: "success",
  resource_type: "tenant_membership",
  resource_id: MEMBERSHIP_ID,
  request_id: "req_audit_1",
  ip_address: "203.0.113.10",
  device: "Chrome · Windows",
  before_data: { status: "active" },
  after_data: { status: "assigned" },
  metadata: {
    assignment_id: "0195f000-0000-7000-8000-000000000040",
    user_id: TARGET_ID,
    email_masked: "m***@example.rdc",
    role_kind: "system",
    role_code: "ENSEIGNANT",
    role_name: "Enseignant",
    scope: "tenant",
    scopes: [],
    assigned_by: ACTOR_ID,
    self: false,
  },
};

const GRACE = {
  id: ACTOR_ID,
  membership_id: MEMBERSHIP_ID,
  email: "gl2003@example.rdc",
  display_name: "Lumbu Grâce",
  status: "active",
  is_owner: false,
  last_login_at: null,
  joined_at: null,
  invited_by: null,
  created_at: "2026-11-01T08:00:00Z",
  updated_at: "2026-11-01T08:00:00Z",
};

const EVENEMENT_RETRAIT = {
  id: EVENEMENT_ID_2,
  created_at: "2026-12-20T09:00:00Z",
  actor_user_id: ACTOR_ID,
  actor_email: "owner@example.rdc",
  action: "iam.role_removed",
  result: "success",
  resource_type: "tenant_membership",
  resource_id: MEMBERSHIP_ID,
  request_id: "req_audit_2",
  ip_address: "203.0.113.10",
  device: "Chrome · Windows",
  before_data: null,
  after_data: null,
  metadata: {
    user_id: TARGET_ID,
    email_masked: "m***@example.rdc",
    role_code: "BIBLIO_AIDE",
    role_name: "Aide bibliothèque",
    scope: "restricted",
    scopes: [{ type: "grade", id: null }],
    removed_by: ACTOR_ID,
  },
};

const EVENEMENT_SYSTEME = {
  id: EVENEMENT_ID_3,
  created_at: "2026-12-19T08:00:00Z",
  actor_user_id: null,
  actor_email: null,
  action: "iam.future_action",
  result: "success",
  resource_type: "tenant_invitation",
  resource_id: null,
  request_id: null,
  ip_address: null,
  device: null,
  before_data: null,
  after_data: null,
  metadata: {},
};

function page(
  events: Array<unknown>,
  pagination: Partial<{
    page: number;
    page_size: number;
    total: number;
    total_pages: number;
  }> = {},
): Response {
  return reponse(200, {
    events,
    pagination: {
      page: 1,
      page_size: 20,
      total: events.length,
      total_pages: events.length === 0 ? 0 : 1,
      ...pagination,
    },
  });
}

function reponse(status: number, corps: unknown): Response {
  return new Response(JSON.stringify(corps), { status });
}

async function exporterEn(user: UserEvent, format: string) {
  await user.click(screen.getByRole("button", { name: "Exporter" }));
  await user.click(await screen.findByRole("menuitem", { name: format }));
}

function reponseCsv(texte: string): Response {
  return {
    ok: true,
    status: 200,
    headers: new Headers({
      "Content-Type": "text/csv; charset=utf-8",
      "Content-Disposition": 'attachment; filename="journal-audit.csv"',
    }),
    text: async () => texte,
    json: async () => ({}),
  } as Response;
}

function erreurApi(status: number, code: string, requestId?: string): Response {
  return reponse(status, {
    code,
    message: "Message serveur brut (ne doit jamais être affiché).",
    details: [],
    request_id: requestId ?? null,
    trace_id: "trace-test",
  });
}

function installerFetch(
  routeur: (url: string) => Response | undefined,
): ReturnType<typeof vi.fn> {
  const fetchMock = vi.fn((url: string) =>
    Promise.resolve(
      routeur(String(url)) ??
        reponse(500, { code: "INTERNAL_ERROR", message: "URL inattendue" }),
    ),
  );
  vi.stubGlobal("fetch", fetchMock);
  return fetchMock;
}

function urlsAppelees(fetchMock: ReturnType<typeof vi.fn>): string[] {
  return fetchMock.mock.calls.map((appel) => String(appel[0]));
}

afterEach(() => {
  vi.unstubAllGlobals();
  vi.restoreAllMocks();
  naviguerMock.mockReset();
});

describe("JournalAudit", () => {
  it("affiche les événements en lecture seule avec acteur, cible, rôle, portée et request_id", async () => {
    const fetchMock = installerFetch((url) =>
      url.startsWith("/api/audit")
        ? page([EVENEMENT_ASSIGNATION, EVENEMENT_RETRAIT, EVENEMENT_SYSTEME], {
            total: 42,
            total_pages: 3,
          })
        : undefined,
    );
    const user = userEvent.setup();
    rendreEcran(<JournalAudit />);

    expect(
      (await screen.findAllByText("Attribution de rôle")).length,
    ).toBeGreaterThan(0);
    expect(screen.getAllByText("Retrait de rôle").length).toBeGreaterThan(0);
    // Action inconnue : le code brut est affiché tel quel.
    expect(screen.getAllByText("iam.future_action").length).toBeGreaterThan(0);
    // Acteur résolu par e-mail, cible masquée, repli « Système ».
    expect(screen.getAllByText("owner@example.rdc").length).toBeGreaterThan(0);
    expect(screen.getAllByText("Système").length).toBeGreaterThan(0);
    expect(screen.getAllByText("m***@example.rdc").length).toBeGreaterThan(0);
    expect(
      screen.getAllByText("Enseignant · Établissement").length,
    ).toBeGreaterThan(0);
    expect(
      screen.getAllByText("Aide bibliothèque · Tous les grades").length,
    ).toBeGreaterThan(0);
    expect(screen.getAllByText("req_audit_1").length).toBeGreaterThan(0);
    expect(screen.getAllByText("req_audit_2").length).toBeGreaterThan(0);
    expect(screen.getAllByText("Succès").length).toBeGreaterThan(0);

    expect(
      screen.getByText(/Journal en lecture seule : aucune entrée ne peut être modifiée ni supprimée/),
    ).toBeInTheDocument();
    // Aucune action destructrice dans le tableau (append-only).
    expect(
      screen.queryByRole("button", { name: /supprimer|modifier/i }),
    ).not.toBeInTheDocument();

    expect(urlsAppelees(fetchMock)[0]).toBe("/api/audit?page=1&page_size=20");
    expect(screen.getByText("42 entrées")).toBeInTheDocument();

    // Pagination serveur : page 1 sur 3, Précédent désactivé.
    const pagination = screen.getByRole("navigation", {
      name: "Pagination du journal d'audit",
    });
    expect(within(pagination).getByText("Page 1 sur 3")).toBeInTheDocument();
    expect(
      within(pagination).getByRole("button", { name: "Précédent" }),
    ).toBeDisabled();

    const fetchMockSuivant = installerFetch((url) =>
      url.startsWith("/api/audit")
        ? page([EVENEMENT_RETRAIT], { page: 2, total: 42, total_pages: 3 })
        : undefined,
    );
    await user.click(
      within(pagination).getByRole("button", { name: "Suivant" }),
    );
    expect(
      await screen.findByText("Page 2 sur 3"),
    ).toBeInTheDocument();
    expect(urlsAppelees(fetchMockSuivant)[0]).toBe(
      "/api/audit?page=2&page_size=20",
    );
    expect(
      within(
        screen.getByRole("navigation", {
          name: "Pagination du journal d'audit",
        }),
      ).getByRole("button", { name: "Précédent" }),
    ).not.toBeDisabled();
  });

  it("filtre par action et par dates et refuse une plage de dates inversée", async () => {
    const fetchMock = installerFetch((url) =>
      url.startsWith("/api/audit") ? page([EVENEMENT_ASSIGNATION]) : undefined,
    );
    const user = userEvent.setup();
    rendreEcran(<JournalAudit />);

    expect(
      (await screen.findAllByText("Attribution de rôle")).length,
    ).toBeGreaterThan(0);

    // Le domaine se cherche comme le libellé : « rôles » suffit.
    await user.type(screen.getByRole("combobox", { name: "Action" }), "roles");
    await user.click(
      await screen.findByRole("option", { name: /^Attribution de rôle/ }),
    );

    const champDu = screen.getByLabelText("Du");
    const champAu = screen.getByLabelText("Au");
    fireEvent.change(champDu, { target: { value: "2026-12-21" } });
    fireEvent.change(champAu, { target: { value: "2026-12-01" } });

    await user.click(
      screen.getByRole("button", { name: "Appliquer les filtres" }),
    );
    expect(
      screen.getByText(
        "La date de fin doit être postérieure ou égale à la date de début.",
      ),
    ).toBeInTheDocument();
    expect(fetchMock).toHaveBeenCalledTimes(1);

    fireEvent.change(champDu, { target: { value: "2026-12-21" } });
    fireEvent.change(champAu, { target: { value: "2026-12-21" } });
    await user.click(
      screen.getByRole("button", { name: "Appliquer les filtres" }),
    );

    await waitFor(() => {
      expect(fetchMock).toHaveBeenCalledTimes(2);
    });
    const urlFiltree = urlsAppelees(fetchMock)[1] ?? "";
    expect(urlFiltree).toContain("/api/audit?");
    const parametres = new URL(urlFiltree, "http://localhost").searchParams;
    expect(parametres.get("action")).toBe("iam.role_assigned");
    expect(parametres.get("from")).toBe("2026-12-21");
    expect(parametres.get("to")).toBe("2026-12-21");
    expect(parametres.get("page")).toBe("1");
    expect(parametres.get("page_size")).toBe("20");
    expect(parametres.get("target_user_id")).toBeNull();
    expect(
      screen.queryByText(
        "La date de fin doit être postérieure ou égale à la date de début.",
      ),
    ).not.toBeInTheDocument();

    await user.click(screen.getByRole("button", { name: "Réinitialiser" }));
    await waitFor(() => {
      expect(fetchMock).toHaveBeenCalledTimes(3);
    });
    expect(urlsAppelees(fetchMock)[2]).toBe("/api/audit?page=1&page_size=20");
    expect(screen.getByLabelText("Du")).toHaveValue("");
    expect(screen.getByLabelText("Au")).toHaveValue("");
  });

  it("filtre par résultat, type de ressource et acteur choisi par son nom", async () => {
    const fetchMock = installerFetch((url) => {
      if (url.startsWith("/api/users?")) {
        // Grâce est au-delà de la centième personne : seule la recherche la rend.
        const trouvee = new URL(url, "http://localhost").searchParams.get("q");
        return reponse(200, {
          items: trouvee === "lumbu" ? [GRACE] : [],
          page: 1,
          page_size: 20,
          total: trouvee === "lumbu" ? 1 : 0,
        });
      }
      return url.startsWith("/api/audit")
        ? page([EVENEMENT_ASSIGNATION])
        : undefined;
    });
    const appelsJournal = () =>
      urlsAppelees(fetchMock).filter((url) => url.startsWith("/api/audit"));
    const user = userEvent.setup();
    rendreEcran(<JournalAudit />, {
      session: { permissions: ["audit.read", "user.read"] },
    });

    expect(
      (await screen.findAllByText("Attribution de rôle")).length,
    ).toBeGreaterThan(0);

    await user.click(screen.getByRole("combobox", { name: "Résultat" }));
    await user.click(await screen.findByRole("option", { name: "Refus" }));
    await user.click(
      screen.getByRole("combobox", { name: "Type de ressource" }),
    );
    await user.click(
      await screen.findByRole("option", {
        name: "Appartenance à l'établissement",
      }),
    );
    await user.type(screen.getByRole("combobox", { name: "Fait par" }), "lumbu");
    await user.click(
      await screen.findByRole("option", {
        name: /Lumbu Grâce.*gl2003@example\.rdc/,
      }),
    );
    expect(screen.getByRole("combobox", { name: "Fait par" })).toHaveValue(
      "Lumbu Grâce",
    );
    await user.click(
      screen.getByRole("button", { name: "Appliquer les filtres" }),
    );
    await waitFor(() => {
      expect(appelsJournal()).toHaveLength(2);
    });
    const parametres = new URL(
      appelsJournal()[1] ?? "",
      "http://localhost",
    ).searchParams;
    expect(parametres.get("result")).toBe("refused");
    expect(parametres.get("actor_user_id")).toBe(ACTOR_ID);
    expect(parametres.get("resource_type")).toBe("tenant_membership");
    expect(parametres.get("page")).toBe("1");
    expect(parametres.get("page_size")).toBe("20");

    await user.click(screen.getByRole("button", { name: "Réinitialiser" }));
    await waitFor(() => {
      expect(appelsJournal()).toHaveLength(3);
    });
    expect(appelsJournal()[2]).toBe("/api/audit?page=1&page_size=20");
    expect(screen.getByRole("combobox", { name: "Fait par" })).toHaveValue("");
  });

  it("ne propose personne à qui ne peut pas lire les comptes", async () => {
    const fetchMock = installerFetch((url) =>
      url.startsWith("/api/audit") ? page([EVENEMENT_ASSIGNATION]) : undefined,
    );
    rendreEcran(<JournalAudit />);
    await screen.findAllByText("Attribution de rôle");
    expect(
      screen.queryByRole("combobox", { name: "Fait par" }),
    ).not.toBeInTheDocument();
    expect(urlsAppelees(fetchMock)).toHaveLength(1);
  });

  it("présélectionne la cible depuis ?cible= et permet de la retirer", async () => {
    const fetchMock = installerFetch((url) =>
      url.startsWith("/api/audit") ? page([EVENEMENT_ASSIGNATION]) : undefined,
    );
    const user = userEvent.setup();
    rendreEcran(<JournalAudit cibleInitiale={TARGET_ID} />);

    expect(
      (await screen.findAllByText("Attribution de rôle")).length,
    ).toBeGreaterThan(0);
    const premier = new URL(
      urlsAppelees(fetchMock)[0] ?? "",
      "http://localhost",
    );
    expect(premier.searchParams.get("target_user_id")).toBe(TARGET_ID);
    expect(screen.getByText("Membre concerné")).toBeInTheDocument();
    expect(screen.getByText("un membre de l'école")).toBeInTheDocument();
    expect(screen.queryByText(TARGET_ID)).not.toBeInTheDocument();

    await user.click(screen.getByRole("button", { name: /Retirer ce filtre/ }));
    await waitFor(() => {
      expect(fetchMock).toHaveBeenCalledTimes(2);
    });
    expect(urlsAppelees(fetchMock)[1]).toBe("/api/audit?page=1&page_size=20");
    expect(screen.queryByText("Membre concerné")).not.toBeInTheDocument();
  });

  it("nomme la cible par sa fiche, sans lire toute la liste des comptes", async () => {
    const fetchMock = installerFetch((url) => {
      if (url === `/api/users/${TARGET_ID}`) {
        return reponse(200, { user: { ...GRACE, id: TARGET_ID } });
      }
      return url.startsWith("/api/audit")
        ? page([EVENEMENT_ASSIGNATION])
        : undefined;
    });
    rendreEcran(<JournalAudit cibleInitiale={TARGET_ID} />, {
      session: { permissions: ["audit.read", "user.read"] },
    });
    expect(await screen.findByText(GRACE.email)).toBeInTheDocument();
    expect(
      urlsAppelees(fetchMock).filter((url) => url.startsWith("/api/users?")),
    ).toHaveLength(0);
  });

  it("ignore une cible initiale qui n'est pas un identifiant valide", async () => {
    const fetchMock = installerFetch((url) =>
      url.startsWith("/api/audit") ? page([]) : undefined,
    );
    rendreEcran(<JournalAudit cibleInitiale="pas-un-uuid" />);

    expect(
      (
        await screen.findAllByText(
          "Aucun événement ne correspond aux filtres.",
        )
      ).length,
    ).toBeGreaterThan(0);
    expect(urlsAppelees(fetchMock)[0]).toBe("/api/audit?page=1&page_size=20");
    expect(screen.queryByText("Membre concerné")).not.toBeInTheDocument();
  });

  it("suit un élément depuis un détail ; l'adresse et l'export gardent le filtre", async () => {
    const fetchMock = installerFetch((url) => {
      if (url.startsWith("/api/audit/export")) return reponseCsv(CSV_EXPORT);
      return url.startsWith("/api/audit")
        ? page([EVENEMENT_ASSIGNATION])
        : undefined;
    });
    const user = userEvent.setup();
    const ecran = rendreEcran(<JournalAudit />, {
      url: `/administration/audit?cible=${TARGET_ID}`,
    });
    await user.click((await screen.findAllByRole("button", { name: "Détail" }))[0]!);
    await user.click(
      within(await screen.findByRole("dialog")).getByRole("button", {
        name: "Voir tout ce qui concerne cet élément",
      }),
    );

    expect(await screen.findByText("Un seul élément")).toBeInTheDocument();
    expect(screen.queryByRole("dialog")).not.toBeInTheDocument();
    await waitFor(() => {
      expect(urlsAppelees(fetchMock)[1]).toBe(
        `/api/audit?resource_id=${MEMBERSHIP_ID}&page=1&page_size=20`,
      );
    });
    expect(window.location.search).toBe(`?ressource=${MEMBERSHIP_ID}`);
    // Un filtre posé par un clic ne s'écrit pas en identifiant.
    expect(screen.queryByText(MEMBERSHIP_ID)).not.toBeInTheDocument();

    await exporterEn(user, "Fichier CSV");
    await waitFor(() => {
      expect(urlsAppelees(fetchMock)).toContain(
        `/api/audit/export?resource_id=${MEMBERSHIP_ID}`,
      );
    });

    // Rechargée, la page retrouve le même filtre, puis s'en défait.
    ecran.unmount();
    const suivant = installerFetch((url) =>
      url.startsWith("/api/audit") ? page([EVENEMENT_ASSIGNATION]) : undefined,
    );
    rendreEcran(<JournalAudit />);
    await user.click(
      await screen.findByRole("button", { name: /Retirer ce filtre/ }),
    );
    await waitFor(() => {
      expect(urlsAppelees(suivant)).toEqual([
        `/api/audit?resource_id=${MEMBERSHIP_ID}&page=1&page_size=20`,
        "/api/audit?page=1&page_size=20",
      ]);
    });
    expect(window.location.search).toBe("");
  });

  it("ouvre le panneau de détail en lecture seule avec les métadonnées", async () => {
    installerFetch((url) =>
      url.startsWith("/api/audit") ? page([EVENEMENT_ASSIGNATION]) : undefined,
    );
    const user = userEvent.setup();
    rendreEcran(<JournalAudit />);

    expect(
      (await screen.findAllByText("Attribution de rôle")).length,
    ).toBeGreaterThan(0);

    const boutonsDetail = screen.getAllByRole("button", { name: "Détail" });
    await user.click(boutonsDetail[0] as HTMLElement);

    const dialogue = await screen.findByRole("dialog");
    expect(
      within(dialogue).getByText("Détail de l'événement"),
    ).toBeInTheDocument();
    expect(
      within(dialogue).getByText(/Entrée du journal d'audit en lecture seule/),
    ).toBeInTheDocument();
    const contenu = dialogue.textContent ?? "";
    expect(contenu).toContain("Attribution de rôle");
    expect(contenu).toContain("iam.role_assigned");
    expect(contenu).toContain("tenant_membership");
    expect(contenu).toContain(MEMBERSHIP_ID);
    expect(contenu).toContain(TARGET_ID);
    expect(contenu).toContain("Enseignant");
    expect(contenu).toContain("Établissement");
    expect(contenu).toContain("203.0.113.10");
    expect(contenu).toContain("Chrome · Windows");
    expect(contenu).toContain("Valeurs avant");
    expect(contenu).toContain("Valeurs après");
    expect(contenu).toContain('"status": "active"');
    expect(contenu).toContain('"status": "assigned"');
    expect(contenu).toContain(
      "Valeurs avant/après autorisées : les données sensibles",
    );
    expect(contenu).toContain("req_audit_1");
    expect(contenu).toContain('"role_code": "ENSEIGNANT"');
    expect(contenu).toContain('"email_masked": "m***@example.rdc"');

    const boutonsFermer = within(dialogue).getAllByRole("button", {
      name: "Fermer",
    });
    await user.click(boutonsFermer[boutonsFermer.length - 1] as HTMLElement);
    await waitFor(() => {
      expect(screen.queryByRole("dialog")).not.toBeInTheDocument();
    });
  });

  it("exporte le CSV avec les filtres actifs, signale le succès et recharge la liste", async () => {
    const createObjectURL = vi
      .spyOn(URL, "createObjectURL")
      .mockReturnValue("blob:audit-export");
    const revokeObjectURL = vi
      .spyOn(URL, "revokeObjectURL")
      .mockImplementation(() => undefined);
    const clickLien = vi
      .spyOn(HTMLAnchorElement.prototype, "click")
      .mockImplementation(() => undefined);

    const fetchMock = installerFetch((url) => {
      if (url === "/api/audit/export") return reponseCsv(CSV_EXPORT);
      if (url.startsWith("/api/audit")) return page([EVENEMENT_RETRAIT]);
      return undefined;
    });
    const user = userEvent.setup();
    rendreEcran(<JournalAudit />);

    expect(
      (await screen.findAllByText("Retrait de rôle")).length,
    ).toBeGreaterThan(0);

    await exporterEn(user, "Fichier CSV");

    expect(
      await screen.findByText("Export CSV généré (2 entrées)."),
    ).toBeInTheDocument();
    expect(createObjectURL).toHaveBeenCalledTimes(1);
    expect(revokeObjectURL).toHaveBeenCalledWith("blob:audit-export");
    expect(clickLien).toHaveBeenCalledTimes(1);
    // La liste est rechargée après l'export (entrée `audit.exported`).
    await waitFor(() => {
      expect(fetchMock).toHaveBeenCalledTimes(3);
    });
    const appels = urlsAppelees(fetchMock);
    expect(appels[0]).toBe("/api/audit?page=1&page_size=20");
    expect(appels[1]).toBe("/api/audit/export");
    expect(appels[2]).toBe("/api/audit?page=1&page_size=20");
    expect(
      (await screen.findAllByText("Retrait de rôle")).length,
    ).toBeGreaterThan(0);
  });

  it("exporte un classeur Excel avec les mêmes filtres, sans en toucher les octets", async () => {
    const fichiers: Blob[] = [];
    vi.spyOn(URL, "createObjectURL").mockImplementation((fichier) => {
      fichiers.push(fichier as Blob);
      return "blob:classeur";
    });
    vi.spyOn(URL, "revokeObjectURL").mockImplementation(() => undefined);
    const noms: string[] = [];
    vi.spyOn(HTMLAnchorElement.prototype, "click").mockImplementation(
      function (this: HTMLAnchorElement) {
        noms.push(this.download);
      },
    );
    // Des octets qui ne sont pas du texte : décodés, ils seraient abîmés.
    const octets = new Uint8Array([0x50, 0x4b, 3, 4, 0xff, 0xfe, 0]);
    const fetchMock = installerFetch((url) => {
      if (url.startsWith("/api/audit/export")) {
        return new Response(octets, {
          headers: {
            "Content-Type":
              "application/vnd.openxmlformats-officedocument.spreadsheetml.sheet",
            "Content-Disposition": 'attachment; filename="journal-audit.xlsx"',
          },
        });
      }
      return url.startsWith("/api/audit")
        ? page([EVENEMENT_RETRAIT])
        : undefined;
    });
    const user = userEvent.setup();
    rendreEcran(<JournalAudit />);
    expect(
      (await screen.findAllByText("Retrait de rôle")).length,
    ).toBeGreaterThan(0);
    await exporterEn(user, "Classeur Excel");

    expect(await screen.findByText("Classeur Excel généré.")).toBeInTheDocument();
    expect(urlsAppelees(fetchMock)).toContain("/api/audit/export?format=xlsx");
    expect(noms).toEqual(["journal-audit.xlsx"]);
    expect(new Uint8Array(await fichiers[0]!.arrayBuffer())).toEqual(octets);
  });

  it("affiche le refus EXPORT_TOO_LARGE sans recharger la liste", async () => {
    const createObjectURL = vi.spyOn(URL, "createObjectURL");
    const fetchMock = installerFetch((url) => {
      if (url === "/api/audit/export") {
        return erreurApi(422, "EXPORT_TOO_LARGE", "req_export_422");
      }
      if (url.startsWith("/api/audit")) return page([EVENEMENT_ASSIGNATION]);
      return undefined;
    });
    const user = userEvent.setup();
    rendreEcran(<JournalAudit />);

    expect(
      (await screen.findAllByText("Attribution de rôle")).length,
    ).toBeGreaterThan(0);

    await exporterEn(user, "Fichier CSV");

    expect(
      await screen.findByText(
        "L'export est limité à 5 000 entrées ; affinez les filtres avant de réessayer.",
      ),
    ).toBeInTheDocument();
    expect(createObjectURL).not.toHaveBeenCalled();
    expect(fetchMock).toHaveBeenCalledTimes(2);
    expect(screen.queryByText(/Message serveur brut/)).not.toBeInTheDocument();
  });

  it("ramène à la connexion quand la session n'est plus valide", async () => {
    installerFetch(() => erreurApi(401, "SESSION_INVALID"));
    const user = userEvent.setup();
    rendreEcran(<JournalAudit />);

    expect(
      await screen.findByText("Votre session n'est pas valide."),
    ).toBeInTheDocument();
    await user.click(screen.getByRole("button", { name: "Se connecter" }));
    expect(naviguerMock).toHaveBeenCalledWith("/connexion");
  });

  it("explique un refus de permission et propose de réessayer après une panne", async () => {
    installerFetch(() => erreurApi(403, "FORBIDDEN"));
    const premier = rendreEcran(<JournalAudit />);

    expect(await screen.findByText("Accès non autorisé")).toBeInTheDocument();
    expect(
      screen.getByText(
        "Vous n'avez pas la permission requise pour consulter le journal d'audit de cet établissement.",
      ),
    ).toBeInTheDocument();
    expect(screen.queryByText(/Message serveur brut/)).not.toBeInTheDocument();
    premier.unmount();

    const fetchMock = installerFetch((url) =>
      url.startsWith("/api/audit")
        ? page([EVENEMENT_ASSIGNATION])
        : undefined,
    );
    fetchMock.mockImplementationOnce(() =>
      Promise.resolve(erreurApi(503, "SERVICE_UNAVAILABLE", "req_audit_1")),
    );
    const user = userEvent.setup();
    rendreEcran(<JournalAudit />);

    expect(await screen.findByText("req_audit_1")).toBeInTheDocument();
    await user.click(screen.getByRole("button", { name: "Réessayer" }));
    expect(
      (await screen.findAllByText("Attribution de rôle")).length,
    ).toBeGreaterThan(0);
    expect(fetchMock).toHaveBeenCalledTimes(2);
  });
});
