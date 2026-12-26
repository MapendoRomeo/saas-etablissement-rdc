import { act, render, screen, waitFor, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import { CopiePlateforme } from "@/features/donnees-ecole/copie-plateforme";
import { EcoleFermeeEcran } from "@/features/donnees-ecole/ecole-fermee";
import { MesEcolesFermees } from "@/features/donnees-ecole/mes-ecoles-fermees";
import { DonneesDeLEcole } from "@/features/donnees-ecole/page-configuration";
import type { Copie, EtatDesCopies } from "@/features/donnees-ecole/types";
import { navigationVisible, refusAcces } from "@/lib/navigation/plan";
import { rendreEcran, sessionDeTest, simulerApi } from "../aide/ecran";
import { allerA } from "../aide/navigation";

/** Copie des données d'une école (FR-SAAS-005, FR-SBS-006, BR-SBS-05). */

const naviguer = vi.hoisted(() => vi.fn());
vi.mock("@/lib/navigation", () => ({ naviguerVers: naviguer }));

const PRETE: Copie = {
  id: "c-1",
  status: "completed",
  origin: "owner",
  documents: true,
  requested_at: "2026-12-26T09:00:00Z",
  completed_at: "2026-12-26T09:03:00Z",
  expires_at: "2027-01-02T09:03:00Z",
  error: null,
  downloaded: false,
  row_count: 41_250,
  table_count: 71,
  document_count: 12,
  missing_count: 1,
  files: [
    {
      sequence: 1,
      file_name: "donnees-institut-lumiere-2026-12-26-1.zip",
      size_bytes: 4_200_000,
      downloaded_at: null,
    },
    {
      sequence: 2,
      file_name: "donnees-institut-lumiere-2026-12-26-2.zip",
      size_bytes: 900_000,
      downloaded_at: "2026-12-26T10:00:00Z",
    },
  ],
};

const etat = (partiel: Partial<EtatDesCopies> = {}): EtatDesCopies => ({
  school: { name: "Institut Lumière", status: "active" },
  contents: {
    students: 412,
    employees: 31,
    documents: 11,
    photos: 2,
    files_bytes: 6_300_000,
  },
  available: true,
  limit: 20,
  items: [],
  ...partiel,
});

const ROUTE = "/school/data-exports";
const PROPRIETAIRE = { session: { is_owner: true } };

beforeEach(() => {
  naviguer.mockReset();
  allerA("/donnees-ecole");
});
afterEach(() => vi.unstubAllGlobals());

describe("copie des données, école ouverte", () => {
  it("dit ce que la copie contient avant qu'on la demande, puis la demande avec les documents", async () => {
    const user = userEvent.setup();
    let demandee = false;
    const appels = simulerApi({
      [`GET ${ROUTE}`]: () => ({
        corps: etat({
          items: demandee
            ? [{ ...PRETE, status: "queued", files: [], completed_at: null, expires_at: null }]
            : [],
        }),
      }),
      [`POST ${ROUTE}`]: () => {
        demandee = true;
        return { statut: 202, corps: { id: "c-1", status: "queued" } };
      },
    });
    rendreEcran(<DonneesDeLEcole />, PROPRIETAIRE);

    expect(await screen.findByText(/412 élèves et leurs familles/)).toBeVisible();
    const alerte = screen.getByText("Gardez ces fichiers en lieu sûr").parentElement!;
    expect(alerte).toHaveTextContent(/montants.*salaires.*notes.*informations\s+médicales/);
    expect(alerte).toHaveTextContent("Aucun mot de passe");
    expect(
      screen.getByRole("checkbox", { name: /Joindre les documents.*13 fichiers/ }),
    ).toBeChecked();

    await user.click(screen.getByRole("button", { name: "Préparer la copie" }));
    expect(await screen.findByText("En préparation")).toBeVisible();
    expect(screen.getByRole("button", { name: "Préparer la copie" })).toBeDisabled();
    expect(screen.getByText(/un e-mail vous dira quand elle est prête/)).toBeVisible();
    const demande = appels.mock.calls.find(([appel]) => appel.methode === "POST")![0];
    expect(demande.corps).toEqual({ documents: true });
  });

  it("confirme l'identité avant d'envoyer, et ne lance rien si on abandonne", async () => {
    const user = userEvent.setup();
    simulerApi({
      [`GET ${ROUTE}`]: { corps: etat() },
      [`POST ${ROUTE}`]: {
        statut: 401,
        corps: { code: "STEP_UP_REQUIRED", message: "Confirmez.", details: [] },
      },
    });
    rendreEcran(<DonneesDeLEcole />, PROPRIETAIRE);
    await user.click(await screen.findByRole("button", { name: "Préparer la copie" }));
    const dialogue = await screen.findByRole("dialog");
    expect(dialogue).toHaveTextContent("toutes les données de l'école");
    await user.keyboard("{Escape}");
    expect(
      await screen.findByText(/identité n'a pas été confirmée : rien n'a été enregistré/),
    ).toBeVisible();
  });

  it("remet chaque fichier par une adresse demandée au clic, et dit ce qui manque", async () => {
    const user = userEvent.setup();
    const ouvertures: string[] = [];
    vi.spyOn(HTMLAnchorElement.prototype, "click").mockImplementation(function (
      this: HTMLAnchorElement,
    ) {
      ouvertures.push(this.href);
    });
    const appels = simulerApi({
      [`GET ${ROUTE}`]: { corps: etat({ items: [PRETE] }) },
      [`GET ${ROUTE}/c-1/files/2/download`]: {
        corps: {
          url: "https://fichiers.example/2.zip?signature=x",
          file_name: "2.zip",
          expires_at: "2026-12-26T10:05:00Z",
        },
      },
    });
    rendreEcran(<DonneesDeLEcole />, PROPRIETAIRE);
    expect(
      await screen.findByText(
        /71 tableaux · 12 documents et photos · 1 document introuvable, dit dans l'archive · disponible jusqu'au .*Réunissez le contenu des 2 fichiers dans un même dossier/,
      ),
    ).toBeVisible();
    expect(screen.queryByText(/plus récentes/)).toBeNull();
    // Rien n'est demandé au serveur avant le clic : l'adresse ne vaut que cinq minutes.
    expect(appels.mock.calls.every(([{ chemin }]) => chemin === ROUTE)).toBe(true);
    await user.click(screen.getByRole("button", { name: /Télécharger : Fichier 2 sur 2/ }));
    await waitFor(() =>
      expect(ouvertures).toEqual(["https://fichiers.example/2.zip?signature=x"]),
    );
  });

  it("ne coupe pas la liste sans le dire", async () => {
    const items = Array.from({ length: 20 }, (_, rang) => ({
      ...PRETE,
      id: `c-${rang}`,
      status: "expired" as const,
      files: [],
    }));
    simulerApi({ [`GET ${ROUTE}`]: { corps: etat({ items }) } });
    rendreEcran(<DonneesDeLEcole />, PROPRIETAIRE);
    expect(await screen.findByText("Les 20 plus récentes.")).toBeVisible();
  });

  it("relit la copie attendue, et dit un échec avec sa raison", async () => {
    vi.useFakeTimers({ shouldAdvanceTime: true });
    let lectures = 0;
    simulerApi({
      [`GET ${ROUTE}`]: () => {
        lectures += 1;
        const copie: Copie =
          lectures === 1
            ? { ...PRETE, status: "running", files: [] }
            : { ...PRETE, status: "failed", files: [], error: "La copie n'a pas pu être préparée." };
        return { corps: etat({ items: [copie] }) };
      },
    });
    rendreEcran(<DonneesDeLEcole />, PROPRIETAIRE);
    expect(await screen.findByText("En préparation")).toBeVisible();
    await act(() => vi.advanceTimersByTimeAsync(5_100));
    expect(await screen.findByText(/La copie n'a pas pu être préparée\./)).toBeVisible();
    expect(screen.getByRole("button", { name: "Préparer la copie" })).toBeEnabled();
    vi.useRealTimers();
  });

  it("ne propose rien sans stockage, ni à qui n'est pas propriétaire", async () => {
    simulerApi({ [`GET ${ROUTE}`]: { corps: etat({ available: false }) } });
    const { unmount } = rendreEcran(<DonneesDeLEcole />, PROPRIETAIRE);
    expect(
      await screen.findByText("La copie n'est pas disponible pour le moment"),
    ).toBeVisible();
    expect(screen.queryByRole("button", { name: "Préparer la copie" })).toBeNull();
    unmount();
    const appels = simulerApi({});
    rendreEcran(<DonneesDeLEcole />);
    expect(screen.getByText("Réservé au propriétaire de l'école")).toBeVisible();
    expect(appels).not.toHaveBeenCalled();
  });

  it("n'apparaît au menu que pour le propriétaire", () => {
    const visible = (is_owner: boolean) =>
      navigationVisible(
        sessionDeTest({ is_owner, permissions: ["tenant.settings.read"] }),
      )
        .flatMap(({ entrees }) => entrees)
        .some(({ href }) => href === "/configuration/donnees");
    expect([visible(true), visible(false)]).toEqual([true, false]);
    expect(
      refusAcces(
        "/configuration/donnees",
        sessionDeTest({ permissions: ["tenant.settings.read"] }),
      ),
    ).toBe("role");
  });
});

describe("école fermée", () => {
  const FERMEE = { tenant_id: "e-9", tenant_name: "Lycée Kasaï", status: "archived" };

  it("mène le propriétaire à ses données, hors de l'application", async () => {
    const user = userEvent.setup();
    const appels = simulerApi({
      "GET /closed-schools": { corps: { items: [FERMEE] } },
      "GET /closed-schools/e-9/data-exports": {
        corps: etat({ school: { name: "Lycée Kasaï", status: "archived" } }),
      },
      "POST /closed-schools/e-9/data-exports": {
        statut: 202,
        corps: { id: "c-2", status: "queued" },
      },
      "POST /api/auth/logout": { corps: { deconnecte: true } },
    });
    render(<EcoleFermeeEcran />);
    expect(await screen.findByRole("heading", { name: "Lycée Kasaï" })).toBeVisible();
    expect(screen.getByText("École archivée")).toBeVisible();
    await user.click(await screen.findByRole("button", { name: "Préparer la copie" }));
    await waitFor(() =>
      expect(appels.mock.calls.map(([{ methode, chemin }]) => `${methode} ${chemin}`)).toContain(
        "POST /closed-schools/e-9/data-exports",
      ),
    );
    await user.click(screen.getByRole("button", { name: "Terminer et me déconnecter" }));
    await waitFor(() => expect(naviguer).toHaveBeenCalledWith("/connexion"));
  });

  it("dit de se reconnecter quand l'accès finit pendant la visite", async () => {
    const user = userEvent.setup();
    simulerApi({
      "GET /closed-schools": { corps: { items: [FERMEE] } },
      "GET /closed-schools/e-9/data-exports": { corps: etat() },
      "POST /closed-schools/e-9/data-exports": {
        statut: 401,
        corps: { code: "SESSION_INVALID", message: "…", details: [] },
      },
    });
    render(<EcoleFermeeEcran />);
    await user.click(await screen.findByRole("button", { name: "Préparer la copie" }));
    expect(await screen.findByText("Connectez-vous pour continuer.")).toBeVisible();
    expect(screen.queryByText("Lycée Kasaï")).toBeNull();
  });

  it("renvoie à la connexion quand le ticket est échu", async () => {
    const user = userEvent.setup();
    simulerApi({
      "GET /closed-schools": {
        statut: 401,
        corps: { code: "SESSION_INVALID", message: "…", details: [] },
      },
    });
    render(<EcoleFermeeEcran />);
    expect(await screen.findByText("Connectez-vous pour continuer.")).toBeVisible();
    await user.click(screen.getByRole("button", { name: "Se connecter" }));
    expect(naviguer).toHaveBeenCalledWith("/connexion");
  });

  it("s'atteint aussi depuis Mon compte, sans rien montrer aux autres", async () => {
    const user = userEvent.setup();
    const AUTRE = { tenant_id: "e-10", tenant_name: "Lycée Lualaba", status: "suspended" };
    simulerApi({
      "GET /closed-schools": { corps: { items: [FERMEE, AUTRE] } },
      "GET /closed-schools/e-10/data-exports": { corps: etat() },
      "POST /closed-schools/e-10/data-exports": {
        statut: 401,
        corps: { code: "STEP_UP_REQUIRED", message: "Confirmez.", details: [] },
      },
    });
    const { unmount } = rendreEcran(<MesEcolesFermees />);
    const lien = await screen.findByRole("link", { name: "Lycée Lualaba" });
    const adresse = lien.getAttribute("href")!;
    unmount();
    // L'école ouverte est celle qu'on a choisie, pas la première de la liste.
    allerA(adresse);
    const fermee = render(<EcoleFermeeEcran />);
    expect(await screen.findByRole("heading", { name: "Lycée Lualaba" })).toBeVisible();
    // Venu de là, on retourne à son école ouverte sans se déconnecter.
    expect(
      await screen.findByRole("link", { name: "Revenir à mon compte" }),
    ).toHaveAttribute("href", "/compte");
    expect(screen.queryByRole("button", { name: /me déconnecter/ })).toBeNull();
    // Cette session-là ne prouve pas l'identité à l'instant, au contraire du ticket.
    await user.click(await screen.findByRole("button", { name: "Préparer la copie" }));
    expect(await screen.findByRole("dialog")).toHaveTextContent("Confirmer votre identité");
    fermee.unmount();
    const appels = simulerApi({ "GET /closed-schools": { corps: { items: [] } } });
    const { container } = rendreEcran(<MesEcolesFermees />);
    await waitFor(() => expect(appels).toHaveBeenCalled());
    expect(container).toBeEmptyDOMElement();
  });
});

describe("côté plateforme", () => {
  const CHEMIN = "/platform/tenants/e-9/data-exports";
  const ecole = { id: "e-9", name: "Lycée Kasaï" };
  const suivi = (items: unknown[] = [], owners = 1) => ({
    corps: { owners, available: true, limit: 20, items },
  });
  const AGENT = {
    session: {
      permissions: [],
      platform_permissions: ["saas.tenant.read", "saas.tenant.archive"],
    },
  };

  it("lance la copie sur une demande écrite, et dit qu'elle ne la recevra pas", async () => {
    const user = userEvent.setup();
    const appels = simulerApi({
      [`GET ${CHEMIN}`]: suivi(),
      [`POST ${CHEMIN}`]: { statut: 202, corps: { id: "c-3", status: "queued" } },
    });
    rendreEcran(<CopiePlateforme ecole={ecole} />, AGENT);
    await user.click(await screen.findByRole("button", { name: "Lancer une copie" }));
    const feuille = await screen.findByRole("dialog");
    expect(feuille).toHaveTextContent("Vous ne la recevez pas");
    await user.click(within(feuille).getByRole("button", { name: "Lancer la copie" }));
    expect(await within(feuille).findAllByText(/10 caractères au moins/)).not.toHaveLength(0);
    await user.type(
      within(feuille).getByLabelText(/Demande reçue/),
      "Lettre du promoteur, 20 décembre",
    );
    await user.click(within(feuille).getByRole("button", { name: "Lancer la copie" }));
    await waitFor(() => {
      const envoi = appels.mock.calls.find(([{ methode }]) => methode === "POST");
      expect(envoi?.[0].corps).toEqual({
        documents: true,
        reason: "Lettre du promoteur, 20 décembre",
      });
    });
  });

  it("montre où elle en est sans lien pour l'ouvrir, et rien à lancer sans droit ni destinataire", async () => {
    const { files, row_count, table_count, document_count, missing_count, ...suivie } = PRETE;
    void [files, row_count, table_count, document_count, missing_count];
    simulerApi({
      [`GET ${CHEMIN}`]: suivi([
        { ...suivie, origin: "platform" },
        { ...suivie, id: "c-0", status: "expired", downloaded: true },
      ]),
    });
    const { unmount } = rendreEcran(<CopiePlateforme ecole={ecole} />, {
      session: { permissions: [], platform_permissions: ["saas.tenant.read"] },
    });
    const tableau = await screen.findByRole("table", { name: "Copies des données de l'école" });
    expect(tableau).toHaveTextContent("La plateforme");
    expect(tableau).toHaveTextContent("À prendre avant le");
    expect(tableau).toHaveTextContent("Téléchargée par l'école");
    expect(within(tableau).queryByRole("link")).toBeNull();
    expect(screen.queryByRole("button", { name: "Lancer une copie" })).toBeNull();
    unmount();
    simulerApi({ [`GET ${CHEMIN}`]: suivi([], 0) });
    rendreEcran(<CopiePlateforme ecole={ecole} />, AGENT);
    expect(await screen.findByText(/n'a pas de propriétaire actif/)).toBeVisible();
    expect(screen.queryByRole("button", { name: "Lancer une copie" })).toBeNull();
  });
});
