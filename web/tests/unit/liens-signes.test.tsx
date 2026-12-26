import { render, screen } from "@testing-library/react";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import { ApercuDocument } from "@/components/patterns/apercu-document";
import {
  EVENEMENT_SESSION_EXPIREE,
  chargerFichier,
  telecharger,
} from "@/lib/api/client";
import { simulerApi, type AppelRecu } from "../aide/ecran";

/**
 * Les PDF nominatifs passent par un lien signé, court et d'un seul document
 * (US-12-06, US-14-06). Aucun écran ne le sait : tout est dans le client.
 */

const ID = "0192f0c1-1c1d-7cc0-9a3e-0f3b9f0f4a11";
const FAMILLES = [
  "/report-cards",
  "/payroll/payslips",
  "/finance/receipts",
  "/finance/invoices",
  "/finance/credit-notes",
  "/finance/refunds",
];

const pdf = () =>
  new Response("%PDF-1.7", {
    headers: {
      "Content-Type": "application/pdf",
      "Content-Disposition": 'inline; filename="recu-REC-7.pdf"',
    },
  });

const lien = (jeton: string) => ({
  statut: 201,
  corps: {
    url: `/api/v1/downloads/${jeton}`,
    expires_at: "2026-12-25T15:00:00Z",
  },
});

const MESSAGE_PERIME = "Ce lien de téléchargement n'est plus valable.";
const perime = {
  statut: 401,
  corps: {
    code: "DOWNLOAD_LINK_EXPIRED",
    message: MESSAGE_PERIME,
    request_id: "req_42",
  },
};

const lus = (appels: ReturnType<typeof simulerApi>) =>
  appels.mock.calls.map(([{ methode, chemin }]: [AppelRecu]) =>
    [methode, chemin].join(" "),
  );

let enregistres: string[];

beforeEach(() => {
  enregistres = [];
  URL.createObjectURL = vi.fn(() => "blob:pdf");
  URL.revokeObjectURL = vi.fn();
  vi.spyOn(HTMLAnchorElement.prototype, "click").mockImplementation(function (
    this: HTMLAnchorElement,
  ) {
    enregistres.push(this.download);
  });
});

afterEach(() => {
  vi.unstubAllGlobals();
  vi.restoreAllMocks();
});

describe("PDF par lien signé", () => {
  it.each(FAMILLES)("télécharge en deux appels : %s", async (famille) => {
    const appels = simulerApi({
      "POST /downloads": lien("jeton-1"),
      "GET /downloads/jeton-1": pdf,
    });
    const resultat = await telecharger(`${famille}/${ID}/pdf`, "document.pdf");
    expect(resultat.ok).toBe(true);
    expect(enregistres).toEqual(["recu-REC-7.pdf"]);
    expect(lus(appels)).toEqual(["POST /downloads", "GET /downloads/jeton-1"]);
    expect(appels.mock.calls[0]![0].corps).toEqual({
      path: `/api/v1${famille}/${ID}/pdf`,
    });
  });

  it("redemande une fois un lien expiré pendant un réseau lent", async () => {
    const jetons = ["lent", "neuf"];
    const appels = simulerApi({
      "POST /downloads": () => lien(jetons.shift()!),
      "GET /downloads/lent": perime,
      "GET /downloads/neuf": pdf,
    });
    expect(await chargerFichier(`/finance/receipts/${ID}/pdf`)).toMatchObject({
      ok: true,
    });
    expect(lus(appels)).toEqual([
      "POST /downloads",
      "GET /downloads/lent",
      "POST /downloads",
      "GET /downloads/neuf",
    ]);
  });

  it("s'arrête au second lien refusé, l'affiche et garde la session", async () => {
    const reconnexion = vi.fn();
    window.addEventListener(EVENEMENT_SESSION_EXPIREE, reconnexion);
    const appels = simulerApi({
      "POST /downloads": lien("vieux"),
      "GET /downloads/vieux": perime,
    });
    render(
      <ApercuDocument
        chemin={`/payroll/payslips/${ID}/pdf`}
        titre="Fiche de paie de décembre"
        nomFichier="fiche.pdf"
      />,
    );
    expect(await screen.findByText(MESSAGE_PERIME)).toBeVisible();
    expect(screen.getByText(/req_42/)).toBeVisible();
    expect(lus(appels)).toHaveLength(4);
    expect(reconnexion).not.toHaveBeenCalled();
    window.removeEventListener(EVENEMENT_SESSION_EXPIREE, reconnexion);
  });

  it("passe par la route directe devant une API d'avant les liens", async () => {
    const appels = simulerApi({
      "POST /downloads": { statut: 404 },
      [`GET /finance/receipts/${ID}/pdf`]: pdf,
    });
    expect(await chargerFichier(`/finance/receipts/${ID}/pdf`)).toMatchObject({
      ok: true,
      donnees: { nom: "recu-REC-7.pdf" },
    });
    expect(lus(appels)).toEqual([
      "POST /downloads",
      `GET /finance/receipts/${ID}/pdf`,
    ]);
  });

  it.each([
    ["le lien est refusé", "POST /downloads", 403],
    ["le document est refusé", "GET /downloads/jeton-1", 404],
  ])("affiche la raison du serveur quand %s", async (_cas, refuse, statut) => {
    const appels = simulerApi({
      "POST /downloads": lien("jeton-1"),
      [refuse]: {
        statut,
        corps: { code: "NOT_FOUND", message: "Reçu introuvable." },
      },
    });
    render(
      <ApercuDocument
        chemin={`/finance/receipts/${ID}/pdf`}
        titre="Reçu"
        nomFichier="recu.pdf"
      />,
    );
    expect(await screen.findByText("Reçu introuvable.")).toBeVisible();
    // Un vrai refus ne se redemande pas.
    expect(lus(appels).filter((appel) => appel === refuse)).toHaveLength(1);
  });

  it("laisse les autres fichiers sur leur route", async () => {
    const appels = simulerApi({
      "GET /report-cards/pdf": pdf,
      "GET /reports/finance/export": pdf,
    });
    await chargerFichier("/report-cards/pdf", {
      parametres: { class_id: ID },
    });
    await chargerFichier("/reports/finance/export?format=pdf");
    expect(lus(appels)).toEqual([
      "GET /report-cards/pdf",
      "GET /reports/finance/export",
    ]);
    expect(appels.mock.calls[0]![0].recherche.get("class_id")).toBe(ID);
  });
});
