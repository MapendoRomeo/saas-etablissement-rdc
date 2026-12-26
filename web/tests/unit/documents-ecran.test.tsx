import { act, screen, waitFor, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import { EmisPourUnEleve } from "@/features/documents/documents-emis";
import { DocumentsLies } from "@/features/documents/documents-lies";
import { EcranDocuments } from "@/features/documents/ecran";
import {
  LIBELLES_ENTITES,
  type DocumentRecu,
} from "@/features/documents/types";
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

const LIEN = {
  corps: {
    url: "http://stockage.test/objet?signature=x",
    original_filename: "attestation.pdf",
    expires_in: 300,
  },
};
const PNG = new Uint8Array([0x89, 0x50, 0x4e, 0x47, 0x0d, 0x0a, 0x1a, 0x0a, 1]);

describe("liste des documents", () => {
  it("n'ouvre qu'un document contrôlé et dit pourquoi", async () => {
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
      "GET /documents/d-1/download": LIEN,
    });
    const suivis: string[] = [];
    vi.spyOn(HTMLAnchorElement.prototype, "click").mockImplementation(
      function (this: HTMLAnchorElement) {
        suivis.push(this.href);
      },
    );
    rendreEcran(<EcranDocuments />, { url: "/documents", session: EQUIPE });

    const tableau = await screen.findByRole("table", { name: "Documents" });
    expect(
      within(tableau).getByRole("button", {
        name: "Ouvrir Attestation de naissance",
      }),
    ).toBeInTheDocument();
    // Ni en tableau, ni dans la liste du téléphone.
    expect(
      screen.queryByRole("button", { name: "Ouvrir Certificat" }),
    ).not.toBeInTheDocument();
    expect(
      within(tableau).getByText(
        "Fichier bloqué : un contenu malveillant a été détecté.",
      ),
    ).toBeInTheDocument();
    await user.click(
      within(tableau).getByRole("button", {
        name: "Actions pour Attestation de naissance",
      }),
    );
    await user.click(
      await screen.findByRole("menuitem", { name: "Télécharger" }),
    );
    await waitFor(() =>
      expect(suivis).toEqual(["http://stockage.test/objet?signature=x"]),
    );
    expect(
      appelsDe(appels, "GET").filter((a) => a.chemin.endsWith("/download")),
    ).toHaveLength(1);
  });

  it("signale un document réservé par un cadenas, au bureau comme au téléphone", async () => {
    simulerApi({
      ...SETTINGS,
      "GET /documents": page([
        documentRecu({
          title: "Carte d'électeur",
          access_level: "restricted",
          sensitive: true,
        }),
        documentRecu({ id: "d-2", title: "Certificat" }),
        // Partagée avec la famille avant la règle : l'équipe ne la lit plus.
        documentRecu({
          id: "d-3",
          title: "Acte de naissance",
          access_level: "family",
          sensitive: true,
        }),
      ]),
    });
    rendreEcran(<EcranDocuments />, { url: "/documents", session: EQUIPE });
    const tableau = await screen.findByRole("table", { name: "Documents" });
    const ligne = (titre: string) =>
      within(within(tableau).getByText(titre).closest("tr")!);
    expect(ligne("Carte d'électeur").getByText("Réservé")).toBeInTheDocument();
    expect(ligne("Certificat").queryByText("Réservé")).not.toBeInTheDocument();
    expect(ligne("Acte de naissance").getByText("Réservé")).toBeInTheDocument();
    expect(
      ligne("Acte de naissance").getByText("Personnes habilitées et famille"),
    ).toBeInTheDocument();
    // La liste du téléphone le dit aussi, une seule fois par document.
    const ailleurs = screen
      .getAllByText("Réservé")
      .filter((mot) => !tableau.contains(mot));
    expect(ailleurs).toHaveLength(2);
  });

  it("se trie par ses colonnes, dans les deux sens", async () => {
    const user = userEvent.setup();
    const appels = simulerApi({
      ...SETTINGS,
      "GET /documents": page([documentRecu()]),
    });
    rendreEcran(<EcranDocuments />, { url: "/documents", session: EQUIPE });
    const tableau = await screen.findByRole("table", { name: "Documents" });
    const tris = () =>
      appelsDe(appels, "GET")
        .filter((a) => a.chemin === "/documents")
        .map((a) => a.recherche.get("sort"));
    expect(tris()).toEqual([null]);
    for (const [colonne, champ] of [
      ["Document", "title"],
      ["Catégorie", "category"],
      ["Rattaché à", "owner"],
      ["Taille", "size_bytes"],
      ["Ajouté le", "created_at"],
    ] as const) {
      await user.click(
        within(tableau).getByRole("button", { name: new RegExp(`^${colonne}`) }),
      );
      await waitFor(() => expect(tris().at(-1)).toBe(champ));
    }
    await user.click(
      within(tableau).getByRole("button", { name: /^Ajouté le/ }),
    );
    await waitFor(() => expect(tris().at(-1)).toBe("-created_at"));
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

describe("visionneuse", () => {
  async function ouvrir(
    partiel: Partial<DocumentRecu>,
    contenu: () => Response,
  ) {
    const user = userEvent.setup();
    const crees: Blob[] = [];
    URL.createObjectURL = (blob: Blob | MediaSource) => {
      crees.push(blob as Blob);
      return "blob:document";
    };
    URL.revokeObjectURL = vi.fn();
    const appels = simulerApi({
      ...SETTINGS,
      "GET /documents": page([documentRecu(partiel)]),
      "GET /documents/d-1/download": LIEN,
      "GET /objet": contenu,
    });
    rendreEcran(<EcranDocuments />, { url: "/documents", session: EQUIPE });
    const tableau = await screen.findByRole("table", { name: "Documents" });
    await user.click(
      within(tableau).getByRole("button", {
        name: "Ouvrir Attestation de naissance",
      }),
    );
    const feuille = await screen.findByRole("dialog", {
      name: "Attestation de naissance",
    });
    return { user, crees, appels, feuille };
  }

  it("montre un PDF sur place, avec télécharger et imprimer", async () => {
    const { crees, appels, feuille } = await ouvrir(
      {},
      () => new Response("%PDF-1.7"),
    );
    const cadre = await within(feuille).findByTitle("Attestation de naissance");
    expect([cadre.tagName, cadre.getAttribute("src")]).toEqual([
      "IFRAME",
      "blob:document",
    ]);
    expect(crees.map(({ type }) => type)).toEqual(["application/pdf"]);
    // Un téléphone peut laisser le cadre vide : l'aide se lit avant lui.
    const aide = within(feuille).getByText(/^Rien ne s'affiche/);
    expect(aide.compareDocumentPosition(cadre)).toBe(
      Node.DOCUMENT_POSITION_FOLLOWING,
    );
    const telecharger = within(feuille).getByRole("link", {
      name: "Télécharger",
    });
    expect(telecharger).toHaveAttribute("download", "attestation.pdf");
    expect(
      within(feuille).getByRole("button", { name: "Imprimer" }),
    ).toBeEnabled();
    // Une ouverture, une seule trace au journal ; ni session ni page transmises.
    expect(
      appelsDe(appels, "GET").filter((a) => a.chemin.endsWith("/download")),
    ).toHaveLength(1);
    expect(within(feuille).queryByText("Réservé")).not.toBeInTheDocument();
  });

  it("montre une image sur place et sait l'imprimer", async () => {
    const { user, crees, feuille } = await ouvrir(
      { mime_type: "image/png", access_level: "restricted", sensitive: true },
      () => new Response(PNG),
    );
    expect(
      await within(feuille).findByRole("img", {
        name: "Attestation de naissance",
      }),
    ).toHaveAttribute("src", "blob:document");
    expect(crees.map(({ type }) => type)).toEqual(["image/png"]);
    expect(within(feuille).getByText("Réservé")).toBeInTheDocument();
    expect(
      within(feuille).getByText(/inscrite à votre nom au journal d'audit/),
    ).toBeInTheDocument();
    await user.click(within(feuille).getByRole("button", { name: "Imprimer" }));
    const cadre = document.querySelector("iframe[srcdoc]");
    expect(cadre?.getAttribute("srcdoc")).toContain('src="blob:document"');
    cadre?.remove();
  });

  it("n'affiche jamais une page déguisée en PDF", async () => {
    const { crees, feuille } = await ouvrir(
      {},
      () =>
        new Response("<script>alert(1)</script>", {
          headers: { "Content-Type": "application/pdf" },
        }),
    );
    expect(
      await within(feuille).findByText(
        "Seuls un PDF ou une image s'affichent ici.",
      ),
    ).toBeInTheDocument();
    expect(crees).toHaveLength(0);
    expect(feuille.querySelector("iframe, img")).toBeNull();
  });

  it("laisse télécharger quand le stockage refuse l'aperçu", async () => {
    const suivis: string[] = [];
    vi.spyOn(HTMLAnchorElement.prototype, "click").mockImplementation(function (
      this: HTMLAnchorElement,
    ) {
      suivis.push(this.href);
    });
    const { user, feuille } = await ouvrir({}, () => {
      throw new TypeError("Failed to fetch");
    });
    expect(
      await within(feuille).findByText(/L'aperçu n'a pas pu être chargé/),
    ).toBeInTheDocument();
    // Une erreur est déjà dite : pas de cadre, donc pas d'aide sur un cadre vide.
    expect(within(feuille).queryByText(/^Rien ne s'affiche/)).toBeNull();
    await user.click(
      within(feuille).getByRole("button", { name: "Télécharger" }),
    );
    await waitFor(() =>
      expect(suivis).toEqual(["http://stockage.test/objet?signature=x"]),
    );
  });
});

describe("documents émis pour un élève", () => {
  const BULLETIN = {
    id: "b-2",
    number: "BUL-2",
    status: "draft",
    // Un avenant se prépare : la famille lit encore la version publiée.
    published_id: "b-1",
    class: { id: "c-1", display_name: "1re Électronique A" },
    period: { id: "p-1", name: "1er semestre" },
    year: { id: "a-2026", name: "2026-2027" },
    published_at: "2026-12-20T08:00:00Z",
    generated_at: "2026-12-21T08:00:00Z",
  };
  const PAIEMENT = {
    id: "y-1",
    status: "completed",
    paid_at: "2026-12-22T08:00:00Z",
    amount_minor: 15_000,
    currency: "USD",
    receipt: { id: "r-1", number: "REC-7" },
  };

  it("retrouve ses bulletins et ses reçus, et les ouvre sur place", async () => {
    URL.createObjectURL = () => "blob:emis";
    URL.revokeObjectURL = () => undefined;
    const user = userEvent.setup();
    const appels = simulerApi({
      "GET /report-cards": {
        corps: {
          items: [BULLETIN, { ...BULLETIN, id: "b-3", published_id: null }],
        },
      },
      "GET /finance/payments": {
        corps: {
          items: [PAIEMENT, { ...PAIEMENT, id: "y-2", receipt: null }],
          page: 1,
          page_size: 100,
          total: 2,
        },
      },
      "GET /report-cards/b-1/pdf": () => new Response("%PDF-1.7"),
    });
    rendreEcran(<EmisPourUnEleve id="e-1" />, {
      url: "/eleves/e-1",
      session: { permissions: ["reportcard.read", "payment.read"] },
    });
    // Du plus récent au plus ancien ; ni brouillon, ni paiement sans reçu.
    await screen.findByRole("button", { name: "Ouvrir Reçu REC-7" });
    expect(
      (await screen.findAllByRole("button", { name: /^Ouvrir/ })).map(
        ({ textContent }) => textContent,
      ),
    ).toEqual(["Reçu REC-7", "Bulletin, 1er semestre"]);
    expect(screen.getByText(/150,00\s?USD/)).toBeInTheDocument();
    expect(
      appelsDe(appels, "GET").map(({ recherche }) =>
        recherche.get("student_id"),
      ),
    ).toEqual(["e-1", "e-1"]);

    await user.click(
      screen.getByRole("button", { name: "Ouvrir Bulletin, 1er semestre" }),
    );
    const feuille = await screen.findByRole("dialog", {
      name: "Bulletin, 1er semestre",
    });
    expect(
      await within(feuille).findByTitle("Bulletin, 1er semestre"),
    ).toHaveAttribute("src", "blob:emis");
  });

  it("ne demande rien à qui n'a pas ces droits, et dit ce qui manque", async () => {
    const appels = simulerApi({
      "GET /report-cards": { corps: { items: [BULLETIN] } },
      "GET /finance/payments": {
        statut: 409,
        corps: { code: "REFUS", message: "Les paiements ne répondent pas." },
      },
    });
    const { container, unmount } = rendreEcran(<EmisPourUnEleve id="e-1" />, {
      url: "/eleves/e-1",
      session: { permissions: ["document.read"] },
    });
    expect(container).toBeEmptyDOMElement();
    expect(appels).not.toHaveBeenCalled();
    unmount();

    rendreEcran(<EmisPourUnEleve id="e-1" />, {
      url: "/eleves/e-1",
      session: { permissions: ["reportcard.read", "payment.read"] },
    });
    expect(
      await screen.findByText("Cette liste est incomplète."),
    ).toBeInTheDocument();
    expect(
      await screen.findByRole("button", {
        name: "Ouvrir Bulletin, 1er semestre",
      }),
    ).toBeInTheDocument();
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

  const depotRecu = {
    "POST /documents": {
      statut: 201,
      corps: {
        document: enAnalyse({ id: "d-9" }),
        upload: {
          method: "PUT",
          url: "http://stockage.test/depot/d-9",
          headers: {},
          expires_in: 900,
        },
      },
    },
    "POST /documents/d-9/complete": { corps: enAnalyse({ id: "d-9" }) },
  };

  it("dépose un contrat signé depuis le contrat, réservé d'office", async () => {
    vi.stubGlobal("XMLHttpRequest", FauxEnvoi);
    const user = userEvent.setup();
    const appels = simulerApi({
      ...SETTINGS,
      "GET /documents": page([]),
      ...depotRecu,
    });
    rendreEcran(<DocumentsLies type="contract" id="c-1" libelle="CDI" />, {
      url: "/personnel/e-1",
      session: EQUIPE,
    });
    await user.click(
      await screen.findByRole("button", { name: "Ajouter un document" }),
    );
    const feuille = await screen.findByRole("dialog", {
      name: "Ajouter un document",
    });
    // Le type est déjà choisi, et le niveau ne se discute pas.
    expect(await within(feuille).findByLabelText("Catégorie")).toHaveTextContent(
      "Contrat signé",
    );
    expect(
      within(feuille).queryByLabelText(/Qui peut le lire/),
    ).not.toBeInTheDocument();
    expect(
      within(feuille).getByText(
        "Seules les personnes qui voient les salaires pourront le lire.",
      ),
    ).toBeInTheDocument();
    await user.upload(
      within(feuille).getByLabelText("Choisir un fichier"),
      new File(["%PDF-1.7"], "contrat.pdf", { type: "application/pdf" }),
    );
    await user.click(
      within(feuille).getByRole("button", { name: "Envoyer le document" }),
    );
    await waitFor(() => expect(FauxEnvoi.envois).toHaveLength(1));
    expect(appelsDe(appels, "POST")[0]!.corps).toMatchObject({
      owner_type: "contract",
      owner_id: "c-1",
      category: "contract",
      access_level: "restricted",
    });
  });

  it("dit qu'une fiche s'arrête à cent documents, et mène à la liste entière", async () => {
    simulerApi({
      ...SETTINGS,
      "GET /documents": {
        corps: {
          items: [documentRecu(), documentRecu({ id: "d-2", title: "Certificat" })],
          page: 1,
          page_size: 100,
          total: 130,
        },
      },
    });
    rendreEcran(
      <DocumentsLies type="student" id="e-1" libelle="Kabila Aline" />,
      { url: "/eleves/e-1", session: EQUIPE },
    );
    expect(
      await screen.findByText(/Les 2 plus récents sur 130 sont affichés/),
    ).toBeInTheDocument();
    expect(
      screen.getByRole("link", { name: "Voir tous les documents" }),
    ).toHaveAttribute("href", "/documents?owner_type=student&q=Kabila+Aline");
  });

  it("réserve la preuve du paiement des salaires à qui les voit", async () => {
    const user = userEvent.setup();
    simulerApi({
      "GET /documents/settings": {
        corps: {
          ...REGLAGES,
          categories: [
            ...REGLAGES.categories,
            {
              code: "payroll_proof",
              label: "Preuve de paiement des salaires",
              owner_types: ["school"],
              sensitive: true,
            },
          ],
        },
      },
      "GET /documents": page([]),
    });
    rendreEcran(<EcranDocuments />, { url: "/documents", session: EQUIPE });
    await user.click(
      (await screen.findAllByRole("button", { name: "Ajouter un document" }))[0]!,
    );
    const feuille = await screen.findByRole("dialog", {
      name: "Ajouter un document",
    });
    await user.click(await within(feuille).findByLabelText("Rattacher à"));
    await user.click(
      await screen.findByRole("option", { name: LIBELLES_ENTITES.school }),
    );
    await user.click(within(feuille).getByLabelText("Catégorie"));
    await user.click(
      await screen.findByRole("option", {
        name: "Preuve de paiement des salaires",
      }),
    );
    expect(
      within(feuille).getByText(
        "Seules les personnes qui voient les salaires pourront le lire.",
      ),
    ).toBeInTheDocument();
    expect(
      within(feuille).queryByLabelText(/Qui peut le lire/),
    ).not.toBeInTheDocument();
  });

  it("changer de rattachement efface ce qui dépendait du précédent", async () => {
    vi.stubGlobal("XMLHttpRequest", FauxEnvoi);
    const user = userEvent.setup();
    const appels = simulerApi({
      ...SETTINGS,
      "GET /documents": page([]),
      "GET /students": page([]),
      ...depotRecu,
    });
    rendreEcran(<EcranDocuments />, { url: "/documents", session: EQUIPE });
    await user.click(
      (await screen.findAllByRole("button", { name: "Ajouter un document" }))[0]!,
    );
    const feuille = await screen.findByRole("dialog", {
      name: "Ajouter un document",
    });
    const choisir = async (champ: string | RegExp, option: string) => {
      await user.click(await within(feuille).findByLabelText(champ));
      await user.click(await screen.findByRole("option", { name: option }));
    };
    await user.upload(
      await within(feuille).findByLabelText("Choisir un fichier"),
      new File(["%PDF-1.7"], "avis.pdf", { type: "application/pdf" }),
    );
    await choisir("Rattacher à", LIBELLES_ENTITES.student);
    await choisir("Catégorie", "Attestation ou certificat");
    await choisir(/Qui peut le lire/, "L'équipe et la famille");
    await choisir("Rattacher à", LIBELLES_ENTITES.school);
    expect(within(feuille).getByLabelText("Catégorie")).toHaveTextContent(
      "Choisir…",
    );
    await choisir("Catégorie", "Autre document");
    await user.click(
      within(feuille).getByRole("button", { name: "Envoyer le document" }),
    );
    await waitFor(() => expect(FauxEnvoi.envois).toHaveLength(1));
    expect(appelsDe(appels, "POST")[0]!.corps).toMatchObject({
      owner_type: "school",
      owner_id: null,
      category: "other",
      access_level: "staff",
    });
  });

  it("partage un document de classe avec ses familles, si on le choisit", async () => {
    vi.stubGlobal("XMLHttpRequest", FauxEnvoi);
    const user = userEvent.setup();
    const appels = simulerApi({
      ...SETTINGS,
      "GET /documents": page([
        documentRecu({ title: "Fournitures", access_level: "family" }),
      ]),
      ...depotRecu,
    });
    rendreEcran(
      <DocumentsLies type="class" id="c-1" libelle="1re Électronique A" />,
      { url: "/scolarite/classes/c-1", session: EQUIPE },
    );
    expect(
      await screen.findByText(/Partagé avec les familles/),
    ).toBeInTheDocument();
    await user.click(
      screen.getByRole("button", { name: "Ajouter un document" }),
    );
    const feuille = await screen.findByRole("dialog", {
      name: "Ajouter un document",
    });
    await user.upload(
      await within(feuille).findByLabelText("Choisir un fichier"),
      new File(["%PDF-1.7"], "horaire.pdf", { type: "application/pdf" }),
    );
    await user.click(within(feuille).getByLabelText("Catégorie"));
    await user.click(
      await screen.findByRole("option", { name: "Autre document" }),
    );
    await user.click(within(feuille).getByLabelText(/Qui peut le lire/));
    await user.click(
      await screen.findByRole("option", {
        name: "L'équipe et les familles de la classe",
      }),
    );
    await user.click(
      within(feuille).getByRole("button", { name: "Envoyer le document" }),
    );
    await waitFor(() => expect(FauxEnvoi.envois).toHaveLength(1));
    expect(appelsDe(appels, "POST")[0]!.corps).toMatchObject({
      owner_type: "class",
      owner_id: "c-1",
      access_level: "family",
    });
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
