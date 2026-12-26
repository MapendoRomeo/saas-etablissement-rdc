/** Remises : demande et décision par une autre personne (US-13-06). */

import { act, screen, waitFor, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { afterEach, describe, expect, it, vi } from "vitest";
import { EcranRemises } from "@/features/finance/remises";
import { rendreEcran, simulerApi } from "../aide/ecran";
import {
  FauxEnvoi,
  REGLAGES,
  documentRecu,
  enAnalyse,
  page as pageDocuments,
} from "./documents-jeu";

const remise = (partiel: object) => ({
  id: "d-1",
  student: { id: "e-1", matricule: "M-1", display_name: "Kabila Aline" },
  class: { id: "c-1", display_name: "1re A" },
  year: { id: "a-2026", name: "2026-2027" },
  fee: null,
  discount_type: "percentage",
  percentage: "50.00",
  amount_minor: null,
  currency: null,
  remaining_minor: null,
  applied: [],
  reason: "Enfant du personnel",
  status: "pending",
  requested_by: { user_id: "u-9", label: "Grâce Kalala" },
  decided_by: null,
  decided_at: null,
  decision_note: null,
  created_at: "2026-12-20T08:00:00Z",
  ...partiel,
});
const page = (items: object[]) => ({
  corps: { items, page: 1, page_size: 25, total: items.length, pending_count: 1 },
});
const SESSION = { permissions: ["invoice.read", "fee.manage", "fee.read", "student.read"] };
const AVEC_PIECES = {
  permissions: [...SESSION.permissions, "document.read", "document.upload"],
};

afterEach(() => {
  vi.unstubAllGlobals();
  vi.restoreAllMocks();
});

describe("remises", () => {
  it("laisse décider une autre personne, jamais le demandeur", async () => {
    const user = userEvent.setup();
    const appels = simulerApi({
      "GET /finance/discounts": page([
        remise({}),
        remise({ id: "d-2", requested_by: { user_id: "u-1", label: "Moi" } }),
        remise({
          id: "d-3",
          status: "approved",
          discount_type: "fixed",
          amount_minor: 5_000,
          currency: "USD",
          remaining_minor: 2_555,
          percentage: null,
        }),
      ]),
      "POST /finance/discounts/d-1/approve": { corps: remise({ status: "approved" }) },
    });
    rendreEcran(<EcranRemises />, { url: "/finances/remises", session: SESSION });
    const tableau = await screen.findByRole("table", { name: "Remises et exonérations" });
    expect(within(tableau).getAllByRole("button", { name: /^Approuver la remise de/ })).toHaveLength(1);
    expect(within(tableau).getByText("par une autre personne")).toBeInTheDocument();
    expect(within(tableau).getByText(/Reste 25,55.USD/)).toBeInTheDocument();

    await user.click(within(tableau).getByRole("button", { name: /^Approuver la remise de/ }));
    const dialogue = await screen.findByRole("alertdialog");
    expect(dialogue).toHaveTextContent("50 % pour Kabila Aline, sur tous les frais de l'année");
    await user.click(within(dialogue).getByRole("button", { name: "Approuver la remise" }));
    await waitFor(() => expect(screen.queryByRole("alertdialog")).not.toBeInTheDocument());
    expect(appels.mock.calls.some(([a]) => a.chemin === "/finance/discounts/d-1/approve")).toBe(true);
  });

  it("laisse écrire un mot à la famille avec un refus, puis le montre sur la fiche", async () => {
    const user = userEvent.setup();
    const mot = "La bourse communale couvre déjà ces frais.";
    let decidee = false;
    const refusee = remise({
      status: "rejected",
      decided_by: { user_id: "u-1", label: "Moi" },
      decided_at: "2026-12-25T08:00:00Z",
      decision_note: mot,
    });
    const appels = simulerApi({
      "GET /finance/discounts": () => page([decidee ? refusee : remise({})]),
      "POST /finance/discounts/d-1/reject": () => {
        decidee = true;
        return { corps: refusee };
      },
    });
    rendreEcran(<EcranRemises />, { url: "/finances/remises", session: SESSION });
    const tableau = await screen.findByRole("table", { name: "Remises et exonérations" });
    await user.click(within(tableau).getByRole("button", { name: /^Refuser la remise de/ }));
    const dialogue = await screen.findByRole("alertdialog");
    const champ = within(dialogue).getByLabelText("Mot pour la famille (facultatif)");
    expect(champ).toHaveAccessibleDescription(
      "Prévenue de la décision, elle lira ce mot dans l'application, sans votre nom.",
    );
    await user.type(champ, `  ${mot} `);
    await user.click(within(dialogue).getByRole("button", { name: "Refuser la remise" }));
    await waitFor(() => expect(screen.queryByRole("alertdialog")).not.toBeInTheDocument());
    expect(appels.mock.calls.find(([a]) => a.methode === "POST")![0].corps).toEqual({ note: mot });

    await user.click(within(tableau).getByRole("button", { name: "Kabila Aline" }));
    const fiche = await screen.findByRole("dialog", { name: "Remise : Kabila Aline" });
    expect(fiche).toHaveTextContent(`Mot à la famille${mot}`);
  });

  it("envoie une remise fixe en unité mineure, après contrôle de la saisie", async () => {
    const user = userEvent.setup();
    const appels = simulerApi({
      "GET /finance/discounts": page([]),
      "GET /finance/fees": { corps: { items: [] } },
      "GET /students": {
        corps: { items: [{ id: "e-1", matricule: "M-1", display_name: "Kabila Aline" }], total: 1 },
      },
      "POST /finance/discounts": { statut: 201, corps: remise({}) },
    });
    rendreEcran(<EcranRemises />, { url: "/finances/remises", session: SESSION });
    await user.click((await screen.findAllByRole("button", { name: "Demander une remise" }))[0]!);
    const panneau = await screen.findByRole("dialog", { name: "Demander une remise" });
    await user.click(within(panneau).getByRole("button", { name: "Demander la remise" }));
    expect(await within(panneau).findByText("3 champs sont à corriger.")).toBeInTheDocument();

    await user.click(within(panneau).getByRole("combobox", { name: "Élève" }));
    await user.click(await screen.findByRole("option", { name: /Kabila Aline/ }));
    expect(within(panneau).getByRole("radio", { name: "Réduction" })).toBeChecked();
    await user.click(within(panneau).getByRole("radio", { name: "Bourse" }));
    await user.click(within(panneau).getByRole("radio", { name: "Montant fixe" }));
    await user.type(within(panneau).getByLabelText("Montant pour l'année"), "50,25");
    await user.type(within(panneau).getByLabelText("Motif"), "Orphelin de père");
    await user.click(within(panneau).getByRole("button", { name: "Demander la remise" }));
    await waitFor(() => expect(screen.queryByRole("dialog")).not.toBeInTheDocument());
    expect(appels.mock.calls.find(([a]) => a.methode === "POST")![0].corps).toEqual({
      year_id: "a-2026",
      student_id: "e-1",
      fee_id: null,
      nature: "scholarship",
      discount_type: "fixed",
      amount_minor: 5_025,
      currency: "USD",
      reason: "Orphelin de père",
    });
  });
});

describe("justificatif d'une remise", () => {
  it("se joint dès la demande envoyée", async () => {
    FauxEnvoi.envois = [];
    vi.stubGlobal("XMLHttpRequest", FauxEnvoi);
    const user = userEvent.setup();
    const appels = simulerApi({
      "GET /finance/discounts": page([]),
      "GET /finance/fees": { corps: { items: [] } },
      "GET /students": {
        corps: { items: [{ id: "e-1", matricule: "M-1", display_name: "Kabila Aline" }], total: 1 },
      },
      "POST /finance/discounts": { statut: 201, corps: remise({ id: "d-7" }) },
      "GET /documents/settings": { corps: REGLAGES },
      "GET /documents": pageDocuments([]),
      "POST /documents": {
        statut: 201,
        corps: {
          document: enAnalyse({ id: "doc-1" }),
          upload: { method: "PUT", url: "http://stockage.test/x", headers: {}, expires_in: 900 },
        },
      },
      "POST /documents/doc-1/complete": { corps: enAnalyse({ id: "doc-1" }) },
    });
    rendreEcran(<EcranRemises />, { url: "/finances/remises", session: AVEC_PIECES });
    await user.click((await screen.findAllByRole("button", { name: "Demander une remise" }))[0]!);
    const demande = await screen.findByRole("dialog", { name: "Demander une remise" });
    await user.click(within(demande).getByRole("combobox", { name: "Élève" }));
    await user.click(await screen.findByRole("option", { name: /Kabila Aline/ }));
    await user.type(within(demande).getByRole("textbox", { name: "Pourcentage" }), "50");
    await user.type(within(demande).getByLabelText("Motif"), "Enfant du personnel");
    await user.click(within(demande).getByRole("button", { name: "Demander la remise" }));

    const fiche = await screen.findByRole("dialog", { name: "Remise : Kabila Aline" });
    expect(fiche).toHaveTextContent("Demande envoyée. Joignez la pièce qui la justifie");
    await user.click(await within(fiche).findByRole("button", { name: "Ajouter un document" }));
    const depot = await screen.findByRole("dialog", { name: "Ajouter un document" });
    await user.upload(
      await within(depot).findByLabelText("Choisir un fichier"),
      new File(["%PDF-1.7"], "attestation.pdf", { type: "application/pdf" }),
    );
    await user.click(within(depot).getByLabelText("Catégorie"));
    await user.click(await screen.findByRole("option", { name: "Justificatif de remise" }));
    await user.click(within(depot).getByRole("button", { name: "Envoyer le document" }));
    await waitFor(() => expect(FauxEnvoi.envois).toHaveLength(1));
    act(() => FauxEnvoi.envois[0]!.terminer(200));
    await waitFor(() =>
      expect(screen.queryByRole("dialog", { name: "Ajouter un document" })).not.toBeInTheDocument(),
    );
    const envoyes = appels.mock.calls.map(([a]) => a).filter((a) => a.methode === "POST");
    expect(envoyes.map((a) => a.chemin)).toEqual([
      "/finance/discounts",
      "/documents",
      "/documents/doc-1/complete",
    ]);
    expect(envoyes[1]!.corps).toMatchObject({
      owner_type: "discount",
      owner_id: "d-7",
      category: "discount_proof",
      original_filename: "attestation.pdf",
      access_level: "staff",
    });
  });

  it("se lit dans la décision, avant de trancher", async () => {
    const user = userEvent.setup();
    let pieces = [documentRecu({ id: "doc-1", title: "Attestation de service" })];
    const appels = simulerApi({
      "GET /finance/discounts": page([remise({})]),
      "GET /documents": () => pageDocuments(pieces),
      "GET /documents/doc-1/download": {
        corps: { url: "http://stockage.test/objet?signature=x", expires_in: 300 },
      },
      "GET /objet": () => new Response("%PDF-1.7"),
    });
    URL.createObjectURL = () => "blob:piece";
    URL.revokeObjectURL = () => undefined;
    rendreEcran(<EcranRemises />, { url: "/finances/remises", session: AVEC_PIECES });
    const tableau = await screen.findByRole("table", { name: "Remises et exonérations" });
    await user.click(within(tableau).getByRole("button", { name: /^Approuver la remise de/ }));
    const accord = await screen.findByRole("alertdialog");
    await user.click(
      await within(accord).findByRole("button", { name: "Ouvrir Attestation de service" }),
    );
    const piece = await screen.findByRole("dialog", { name: "Attestation de service" });
    expect(await within(piece).findByTitle("Attestation de service")).toHaveAttribute("src", "blob:piece");
    await user.click(within(piece).getByRole("button", { name: "Fermer" }));
    expect(await within(accord).findByRole("button", { name: "Approuver la remise" })).toBeEnabled();
    const lecture = appels.mock.calls.find(([a]) => a.chemin === "/documents")![0];
    expect(lecture.recherche.get("owner_type")).toBe("discount");
    expect(lecture.recherche.get("owner_id")).toBe("d-1");
    await user.click(within(accord).getByRole("button", { name: "Annuler" }));
    await waitFor(() => expect(screen.queryByRole("alertdialog")).not.toBeInTheDocument());

    // L'absence de pièce se dit aussi : c'est une information pour décider.
    pieces = [];
    await user.click(within(tableau).getByRole("button", { name: /^Refuser la remise de/ }));
    const refus = await screen.findByRole("alertdialog");
    expect(await within(refus).findByText("Aucun justificatif n'est joint.")).toBeInTheDocument();
  });

  it("n'annonce pas l'absence d'une pièce arrivée depuis la dernière ouverture", async () => {
    const user = userEvent.setup();
    let pieces = [] as ReturnType<typeof documentRecu>[];
    simulerApi({
      "GET /finance/discounts": page([remise({})]),
      "GET /documents": () => pageDocuments(pieces),
    });
    rendreEcran(<EcranRemises />, { url: "/finances/remises", session: AVEC_PIECES });
    const tableau = await screen.findByRole("table", { name: "Remises et exonérations" });
    const ouvrir = async () => {
      await user.click(within(tableau).getByRole("button", { name: /^Refuser la remise de/ }));
      return screen.findByRole("alertdialog");
    };
    const premiere = await ouvrir();
    expect(await within(premiere).findByText("Aucun justificatif n'est joint.")).toBeInTheDocument();
    await user.click(within(premiere).getByRole("button", { name: "Annuler" }));
    await waitFor(() => expect(screen.queryByRole("alertdialog")).not.toBeInTheDocument());

    // Le demandeur joint sa pièce ; la relecture tarde.
    pieces = [documentRecu({ title: "Attestation de service" })];
    const repondre = globalThis.fetch;
    let arriver = () => {};
    const attente = new Promise<void>((suite) => (arriver = suite));
    vi.stubGlobal("fetch", async (...appel: Parameters<typeof fetch>) => {
      await attente;
      return repondre(...appel);
    });
    const seconde = await ouvrir();
    expect(within(seconde).getByText("Recherche d'un justificatif…")).toBeInTheDocument();
    expect(within(seconde).queryByText("Aucun justificatif n'est joint.")).not.toBeInTheDocument();
    arriver();
    expect(
      await within(seconde).findByRole("button", { name: "Ouvrir Attestation de service" }),
    ).toBeInTheDocument();
  });

  it("se lit sans pouvoir s'ajouter quand l'année est clôturée", async () => {
    const user = userEvent.setup();
    simulerApi({
      "GET /finance/discounts": page([remise({ status: "approved" })]),
      "GET /documents": pageDocuments([documentRecu({ title: "Attestation de service" })]),
    });
    rendreEcran(<EcranRemises />, {
      url: "/finances/remises",
      session: {
        ...AVEC_PIECES,
        current_year: { id: "a-2025", name: "2025-2026", status: "closed" },
      },
    });
    const tableau = await screen.findByRole("table", { name: "Remises et exonérations" });
    await user.click(within(tableau).getByRole("button", { name: "Kabila Aline" }));
    const fiche = await screen.findByRole("dialog", { name: "Remise : Kabila Aline" });
    expect(
      await within(fiche).findByRole("button", { name: "Ouvrir Attestation de service" }),
    ).toBeInTheDocument();
    expect(
      within(fiche).queryByRole("button", { name: "Ajouter un document" }),
    ).not.toBeInTheDocument();
  });

  it("reste sur la fiche d'une remise décidée, jamais dans la vue d'une famille", async () => {
    const user = userEvent.setup();
    const decidee = remise({
      status: "approved",
      decided_by: { user_id: "u-5", label: "Paul Ilunga" },
      decided_at: "2026-12-21T08:00:00Z",
    });
    const appels = simulerApi({
      "GET /finance/discounts": page([
        decidee,
        // L'API masque les comptes de l'école à une famille.
        remise({
          id: "d-2",
          student: { id: "e-2", matricule: "M-2", display_name: "Ilunga Marc" },
          status: "approved",
          requested_by: null,
        }),
      ]),
      "GET /documents": pageDocuments([documentRecu({ title: "Attestation de service" })]),
    });
    rendreEcran(<EcranRemises />, { url: "/finances/remises", session: AVEC_PIECES });
    const tableau = await screen.findByRole("table", { name: "Remises et exonérations" });
    await user.click(within(tableau).getByRole("button", { name: "Ilunga Marc" }));
    const masquee = await screen.findByRole("dialog", { name: "Remise : Ilunga Marc" });
    expect(within(masquee).queryByRole("heading", { name: "Justificatif" })).not.toBeInTheDocument();
    expect(appels.mock.calls.some(([a]) => a.chemin === "/documents")).toBe(false);
    await user.click(within(masquee).getByRole("button", { name: "Fermer" }));

    await user.click(within(tableau).getByRole("button", { name: "Kabila Aline" }));
    const fiche = await screen.findByRole("dialog", { name: "Remise : Kabila Aline" });
    expect(fiche).toHaveTextContent("Approuvée par");
    expect(fiche).toHaveTextContent("Paul Ilunga");
    expect(
      await within(fiche).findByRole("button", { name: "Ouvrir Attestation de service" }),
    ).toBeInTheDocument();
  });
});
