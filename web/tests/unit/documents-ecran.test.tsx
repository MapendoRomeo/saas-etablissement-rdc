import { act, screen, waitFor, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import { DocumentsLies } from "@/features/documents/documents-lies";
import { EcranDocuments } from "@/features/documents/ecran";
import type { DocumentRecu } from "@/features/documents/types";
import { rendreEcran, simulerApi } from "../aide/ecran";
import {
  FauxEnvoi,
  REGLAGES,
  documentRecu,
  enAnalyse,
  page,
} from "./documents-jeu";

const EQUIPE = {
  permissions: ["document.read", "document.upload", "student.read"],
};
const SETTINGS = { "GET /documents/settings": { corps: REGLAGES } };
const appelsDe = (appels: ReturnType<typeof simulerApi>, methode: string) =>
  appels.mock.calls
    .map(([appel]) => appel)
    .filter((appel) => appel.methode === methode);

beforeEach(() => {
  FauxEnvoi.envois = [];
});
afterEach(() => {
  vi.unstubAllGlobals();
  vi.restoreAllMocks();
});

describe("liste des documents", () => {
  it("n'offre le téléchargement que d'un document contrôlé et dit pourquoi", async () => {
    const user = userEvent.setup();
    const bloque = documentRecu({
      id: "d-2",
      title: "Certificat",
      status: "quarantined",
      scan: {
        state: "infected",
        message: "Fichier bloqué : un contenu malveillant a été détecté.",
      },
      can_download: false,
      can_delete: false,
    });
    const appels = simulerApi({
      ...SETTINGS,
      "GET /documents": page([documentRecu(), bloque]),
      "GET /documents/d-1/download": {
        corps: { url: "http://stockage.test/objet?signature=x", expires_in: 300 },
      },
    });
    const suivis: string[] = [];
    vi.spyOn(HTMLAnchorElement.prototype, "click").mockImplementation(
      function (this: HTMLAnchorElement) {
        suivis.push(this.href);
      },
    );
    rendreEcran(<EcranDocuments />, { url: "/documents", session: EQUIPE });

    const tableau = await screen.findByRole("table", { name: "Documents" });
    const telecharger = within(tableau).getByRole("button", {
      name: "Télécharger Attestation de naissance",
    });
    // Ni en tableau, ni dans la liste du téléphone.
    expect(
      screen.queryByRole("button", { name: "Télécharger Certificat" }),
    ).not.toBeInTheDocument();
    expect(
      within(tableau).getByText(
        "Fichier bloqué : un contenu malveillant a été détecté.",
      ),
    ).toBeInTheDocument();
    await user.click(telecharger);
    await waitFor(() =>
      expect(suivis).toEqual(["http://stockage.test/objet?signature=x"]),
    );
    expect(
      appelsDe(appels, "GET").filter((a) => a.chemin.endsWith("/download")),
    ).toHaveLength(1);
  });

  it("mène à l'entité liée, si l'utilisateur peut ouvrir sa page", async () => {
    const user = userEvent.setup();
    const lie = (
      id: string,
      owner: Omit<DocumentRecu["owner"], "year_id"> & { year_id?: string },
    ) => documentRecu({ id, owner: { year_id: null, ...owner } });
    const appels = simulerApi({
      ...SETTINGS,
      "GET /documents": page([
        lie("d-1", { type: "payment", id: "p-1", label: "PAI-2026-00001" }),
        lie("d-2", {
          type: "discount",
          id: "r-1",
          label: "Kabila Aline",
          year_id: "a-2025",
        }),
        lie("d-3", { type: "expense", id: "x-1", label: "DEP-2026-00004" }),
        lie("d-4", { type: "contract", id: "c-1", label: "Ilunga Paul" }),
      ]),
    });
    rendreEcran(<EcranDocuments />, {
      url: "/documents",
      session: {
        permissions: [...EQUIPE.permissions, "payment.read", "invoice.read"],
      },
    });
    const tableau = await screen.findByRole("table", { name: "Documents" });
    const liens = within(tableau)
      .getAllByRole("link")
      .map((lien) => [lien.textContent, lien.getAttribute("href")]);
    expect(liens).toEqual([
      ["PAI-2026-00001", "/finances/paiements/p-1"],
      [
        "Kabila Aline",
        "/finances/remises?annee=a-2025&q=Kabila%20Aline",
      ],
    ]);
    // Dépenses fermées à ce rôle, contrat sans page : le nom seul.
    expect(within(tableau).getByText("DEP-2026-00004")).toBeInTheDocument();
    expect(within(tableau).getByText("Ilunga Paul")).toBeInTheDocument();

    await user.click(screen.getByRole("combobox", { name: "Rattaché à" }));
    expect(
      await screen.findByRole("option", { name: "Remise" }),
    ).toBeInTheDocument();
    await user.click(screen.getByRole("option", { name: "Paiement" }));
    await waitFor(() =>
      expect(
        appelsDe(appels, "GET").some(
          (a) => a.recherche.get("owner_type") === "payment",
        ),
      ).toBe(true),
    );
  });

  it("prévient l'équipe si l'antivirus ou le stockage manque", async () => {
    simulerApi({
      "GET /documents/settings": {
        corps: { ...REGLAGES, scanner_available: false },
      },
      "GET /documents": page([]),
    });
    const { unmount } = rendreEcran(<EcranDocuments />, {
      url: "/documents",
      session: EQUIPE,
    });
    expect(
      await screen.findByText("Aucun antivirus n'est configuré."),
    ).toBeInTheDocument();
    unmount();

    // Une famille n'a pas à connaître l'état du service, ni à déposer.
    rendreEcran(<EcranDocuments />, {
      url: "/documents",
      session: { permissions: ["document.read"] },
    });
    expect(
      await screen.findByText(
        "Les documents partagés par l'établissement apparaîtront ici.",
      ),
    ).toBeInTheDocument();
    expect(
      screen.queryByText("Aucun antivirus n'est configuré."),
    ).not.toBeInTheDocument();
    expect(
      screen.queryByRole("button", { name: "Ajouter un document" }),
    ).not.toBeInTheDocument();
  });

  it("supprime après confirmation, et garde le dialogue ouvert sur un refus", async () => {
    const user = userEvent.setup();
    let refus = true;
    const appels = simulerApi({
      ...SETTINGS,
      "GET /documents": page([documentRecu()]),
      "DELETE /documents/d-1": () =>
        refus
          ? {
              statut: 409,
              corps: {
                code: "DOCUMENT_IN_USE",
                message: "Ce document sert de pièce à un contrat.",
              },
            }
          : { statut: 204 },
    });
    rendreEcran(<EcranDocuments />, { url: "/documents", session: EQUIPE });
    const tableau = await screen.findByRole("table", { name: "Documents" });
    await user.click(
      within(tableau).getByRole("button", {
        name: "Actions pour Attestation de naissance",
      }),
    );
    await user.click(await screen.findByRole("menuitem", { name: "Supprimer" }));
    const dialogue = await screen.findByRole("alertdialog");
    const confirmer = within(dialogue).getByRole("button", {
      name: "Supprimer le document",
    });
    await user.click(confirmer);
    expect(
      await within(dialogue).findByText(
        "Ce document sert de pièce à un contrat.",
      ),
    ).toBeInTheDocument();
    refus = false;
    await user.click(confirmer);
    await waitFor(() =>
      expect(screen.queryByRole("alertdialog")).not.toBeInTheDocument(),
    );
    expect(appelsDe(appels, "DELETE")).toHaveLength(2);
  });
});

describe("documents liés et dépôt", () => {
  const lies = <DocumentsLies type="student" id="e-1" libelle="KABEYA Ruth" />;

  async function remplir(
    user: ReturnType<typeof userEvent.setup>,
    fichier = new File(["%PDF-1.7"], "certificat.pdf", {
      type: "application/pdf",
    }),
  ) {
    await user.click(
      await screen.findByRole("button", { name: "Ajouter un document" }),
    );
    const feuille = await screen.findByRole("dialog", {
      name: "Ajouter un document",
    });
    await user.upload(
      await within(feuille).findByLabelText("Choisir un fichier"),
      fichier,
    );
    await user.click(within(feuille).getByLabelText("Catégorie"));
    // Une pièce comptable ne se rattache pas à un élève.
    await screen.findByRole("option", { name: "Document médical" });
    expect(
      screen.queryByRole("option", { name: "Pièce comptable" }),
    ).not.toBeInTheDocument();
    await user.click(
      screen.getByRole("option", { name: "Attestation ou certificat" }),
    );
    return feuille;
  }

  it("envoie le fichier au stockage avec sa progression, puis finalise", async () => {
    vi.stubGlobal("XMLHttpRequest", FauxEnvoi);
    const user = userEvent.setup();
    const appels = simulerApi({
      ...SETTINGS,
      "GET /documents": page([]),
      "POST /documents": {
        statut: 201,
        corps: {
          document: enAnalyse({ id: "d-9" }),
          upload: {
            method: "PUT",
            url: "http://stockage.test/depot/d-9?signature=x",
            headers: { "Content-Type": "application/pdf" },
            expires_in: 900,
          },
        },
      },
      "POST /documents/d-9/complete": { corps: enAnalyse({ id: "d-9" }) },
    });
    rendreEcran(lies, { url: "/eleves/e-1", session: EQUIPE });
    const feuille = await remplir(user);
    await user.click(
      within(feuille).getByRole("button", { name: "Envoyer le document" }),
    );
    await waitFor(() => expect(FauxEnvoi.envois).toHaveLength(1));
    const envoi = FauxEnvoi.envois[0]!;
    expect([envoi.methode, envoi.url]).toEqual([
      "PUT",
      "http://stockage.test/depot/d-9?signature=x",
    ]);
    act(() => envoi.progresser(40, 100));
    expect(within(feuille).getByRole("progressbar")).toHaveAttribute(
      "aria-valuenow",
      "40",
    );
    expect(
      appelsDe(appels, "POST").map((a) => a.chemin),
      "rien n'est finalisé avant la fin de l'envoi",
    ).toEqual(["/documents"]);
    act(() => envoi.terminer(200));
    await waitFor(() =>
      expect(screen.queryByRole("dialog")).not.toBeInTheDocument(),
    );
    const [demande, finalisation] = appelsDe(appels, "POST");
    expect(demande!.corps).toEqual({
      owner_type: "student",
      owner_id: "e-1",
      category: "certificate",
      title: null,
      original_filename: "certificat.pdf",
      mime_type: "application/pdf",
      size_bytes: 8,
      access_level: "staff",
    });
    expect(finalisation!.chemin).toBe("/documents/d-9/complete");
  });

  it("explique un envoi interrompu, retire le dépôt et garde la saisie", async () => {
    vi.stubGlobal("XMLHttpRequest", FauxEnvoi);
    const user = userEvent.setup();
    const appels = simulerApi({
      ...SETTINGS,
      "GET /documents": page([]),
      "POST /documents": {
        statut: 201,
        corps: {
          document: enAnalyse({ id: "d-9" }),
          upload: { method: "PUT", url: "http://stockage.test/x", headers: {}, expires_in: 900 },
        },
      },
      "DELETE /documents/d-9": { statut: 204 },
    });
    rendreEcran(lies, { url: "/eleves/e-1", session: EQUIPE });
    const feuille = await remplir(user);
    await user.click(
      within(feuille).getByRole("button", { name: "Envoyer le document" }),
    );
    await waitFor(() => expect(FauxEnvoi.envois).toHaveLength(1));
    act(() => FauxEnvoi.envois[0]!.terminer(403));
    expect(
      await within(feuille).findByText(/L'envoi du fichier a été interrompu/),
    ).toBeInTheDocument();
    expect(within(feuille).getByText("certificat.pdf")).toBeInTheDocument();
    await waitFor(() =>
      expect(appelsDe(appels, "DELETE").map((a) => a.chemin)).toEqual([
        "/documents/d-9",
      ]),
    );
    expect(
      appelsDe(appels, "POST").some((a) => a.chemin.endsWith("/complete")),
    ).toBe(false);
  });

  it("ne propose un document de l'école qu'à un rôle d'école entière", async () => {
    const user = userEvent.setup();
    simulerApi({ ...SETTINGS, "GET /documents": page([]) });
    const rattachements = async (limited_permissions: string[]) => {
      const { unmount } = rendreEcran(<EcranDocuments />, {
        url: "/documents",
        session: { ...EQUIPE, limited_permissions },
      });
      await user.click(
        await screen.findByRole("button", { name: "Ajouter un document" }),
      );
      await user.click(
        await screen.findByRole("combobox", { name: "Rattacher à" }),
      );
      const choix = await screen.findAllByRole("option");
      const libelles = choix.map((option) => option.textContent);
      unmount();
      return libelles;
    };
    expect(await rattachements([])).toEqual(["Établissement", "Élève"]);
    expect(await rattachements(EQUIPE.permissions)).toEqual(["Élève"]);
  });

  it("refuse un format non admis sans rien envoyer", async () => {
    const user = userEvent.setup({ applyAccept: false });
    const appels = simulerApi({ ...SETTINGS, "GET /documents": page([]) });
    rendreEcran(lies, { url: "/eleves/e-1", session: EQUIPE });
    await user.click(
      await screen.findByRole("button", { name: "Ajouter un document" }),
    );
    const feuille = await screen.findByRole("dialog");
    await user.upload(
      await within(feuille).findByLabelText("Choisir un fichier"),
      new File(["MZ"], "programme.exe", { type: "application/x-msdownload" }),
    );
    expect(
      await within(feuille).findByText(/programme.exe : format non accepté/),
    ).toBeInTheDocument();
    expect(appelsDe(appels, "POST")).toHaveLength(0);
  });

  it("n'ouvre pas de formulaire sans stockage", async () => {
    const user = userEvent.setup();
    simulerApi({
      "GET /documents/settings": {
        corps: { ...REGLAGES, storage_available: false },
      },
      "GET /documents": page([]),
    });
    rendreEcran(lies, { url: "/eleves/e-1", session: EQUIPE });
    await user.click(
      await screen.findByRole("button", { name: "Ajouter un document" }),
    );
    expect(
      await screen.findByText("Le dépôt n'est pas disponible."),
    ).toBeInTheDocument();
    expect(
      screen.queryByRole("button", { name: "Envoyer le document" }),
    ).not.toBeInTheDocument();
  });

  it("propose de relancer une analyse échouée", async () => {
    const user = userEvent.setup();
    const echoue = enAnalyse({
      scan: { state: "failed", message: "L'analyse n'a pas abouti." },
      can_rescan: true,
    });
    const appels = simulerApi({
      "GET /documents": page([echoue]),
      "POST /documents/d-1/scan": { corps: enAnalyse() },
    });
    rendreEcran(lies, { url: "/eleves/e-1", session: EQUIPE });
    expect(await screen.findByText("Analyse échouée")).toBeInTheDocument();
    await user.click(
      screen.getByRole("button", {
        name: "Actions pour Attestation de naissance",
      }),
    );
    await user.click(
      await screen.findByRole("menuitem", { name: "Relancer l'analyse" }),
    );
    await waitFor(() =>
      expect(appelsDe(appels, "POST").map((a) => a.chemin)).toEqual([
        "/documents/d-1/scan",
      ]),
    );
  });

  it("ne rend rien sans droit de lecture", () => {
    const appels = simulerApi({});
    const { container } = rendreEcran(lies, { url: "/eleves/e-1" });
    expect(container).toBeEmptyDOMElement();
    expect(appels).not.toHaveBeenCalled();
  });
});
