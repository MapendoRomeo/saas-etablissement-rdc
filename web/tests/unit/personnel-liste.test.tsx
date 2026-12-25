import { screen, waitFor, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { afterEach, describe, expect, it, vi } from "vitest";
import { EcranPersonnel } from "@/features/personnel/ecran-personnel";
import { rendreEcran, simulerApi } from "../aide/ecran";
import { LIGNE, enPage, enseignant } from "./personnel-jeu";

const FONCTIONS = {
  corps: {
    items: [
      { name: "Enseignante", count: 1 },
      { name: "Gardien", count: 2 },
    ],
  },
};
const TOUT = ["employee.read", "employee.create", "teacher.read", "contract.read"];

afterEach(() => vi.unstubAllGlobals());

describe("liste du personnel", () => {
  it("montre fonction, contrat et statut, et signale contrat échu ou absent", async () => {
    simulerApi({
      "GET /staff/functions": FONCTIONS,
      "GET /staff/employees": enPage([
        LIGNE,
        {
          ...LIGNE,
          id: "e-2",
          display_name: "Kasongo Paul",
          status: "on_leave",
          contract: {
            ...LIGNE.contract!,
            end_date: "2026-11-30",
            state: "expired",
          },
        },
        { ...LIGNE, id: "e-3", display_name: "Ngoy Aline", contract: null },
      ]),
    });
    rendreEcran(<EcranPersonnel />, {
      url: "/personnel",
      session: { permissions: TOUT },
    });
    const tableau = await screen.findByRole("table", {
      name: "Employés de l'établissement",
    });
    const ligne = (nom: string) =>
      within(tableau).getByRole("row", { name: new RegExp(nom) });
    expect(
      within(tableau).getByRole("link", { name: "Kalala Grâce" }),
    ).toHaveAttribute("href", "/personnel/e-1");
    expect(ligne("Kalala Grâce")).toHaveTextContent("jusqu'au 30/06/2027");
    expect(ligne("Kasongo Paul")).toHaveTextContent(
      "CDD, échu le 30/11/2026",
    );
    expect(ligne("Kasongo Paul")).toHaveTextContent("En congé");
    expect(ligne("Ngoy Aline")).toHaveTextContent("Sans contrat");
    expect(
      screen.getByRole("link", { name: "Ajouter un employé" }),
    ).toHaveAttribute("href", "/personnel/nouveau");
  });

  it("filtre par fonction et par statut dans l'URL", async () => {
    const user = userEvent.setup();
    const appels = simulerApi({
      "GET /staff/functions": FONCTIONS,
      "GET /staff/employees": enPage([LIGNE]),
    });
    rendreEcran(<EcranPersonnel />, {
      url: "/personnel",
      session: { permissions: TOUT },
    });
    await screen.findByRole("table");
    await user.click(screen.getByRole("combobox", { name: "Fonction" }));
    await user.click(await screen.findByRole("option", { name: "Gardien (2)" }));
    await user.click(screen.getByRole("combobox", { name: "Statut" }));
    await user.click(await screen.findByRole("option", { name: "Suspendu" }));
    expect(window.location.search).toBe("?function=Gardien&status=suspended");
    await waitFor(() => {
      const derniere = appels.mock.calls
        .map(([appel]) => appel)
        .filter(({ chemin }) => chemin === "/staff/employees")
        .at(-1)!;
      expect(derniere.recherche.get("function")).toBe("Gardien");
      expect(derniere.recherche.get("status")).toBe("suspended");
    });
  });

  it("montre les enseignants et leur charge à qui ne lit pas les employés", async () => {
    simulerApi({
      "GET /staff/teachers": enPage([
        enseignant("t-1", "Kalala Grâce", { assigned_hours: "22.5" }),
        enseignant("t-2", "Tshala Marie", {
          employee: null,
          contract_hours: null,
        }),
      ]),
    });
    rendreEcran(<EcranPersonnel />, {
      url: "/personnel",
      session: { permissions: ["teacher.read"] },
    });
    const tableau = await screen.findByRole("table", {
      name: "Enseignants de l'établissement",
    });
    expect(
      within(tableau).getByRole("link", { name: "Kalala Grâce" }),
    ).toHaveAttribute("href", "/personnel/enseignants/t-1");
    expect(within(tableau).getByText("22,5 h / 20 h")).toBeInTheDocument();
    expect(within(tableau).getByText("8 h / —")).toBeInTheDocument();
    expect(screen.queryByText("Employés")).not.toBeInTheDocument();
    expect(
      screen.queryByRole("button", { name: "Ajouter un enseignant" }),
    ).not.toBeInTheDocument();
  });

  it("propose d'ajouter le premier employé, et dit quand la lecture échoue", async () => {
    simulerApi({
      "GET /staff/functions": { corps: { items: [] } },
      "GET /staff/employees": enPage([]),
    });
    const { unmount } = rendreEcran(<EcranPersonnel />, {
      url: "/personnel",
      session: { permissions: TOUT },
    });
    expect(
      await screen.findByText("Aucun employé n'est encore enregistré."),
    ).toBeInTheDocument();
    unmount();

    simulerApi({
      "GET /staff/functions": { corps: { items: [] } },
      "GET /staff/employees": {
        statut: 500,
        corps: { code: "INTERNAL_ERROR", message: "", request_id: "req_7" },
      },
    });
    rendreEcran(<EcranPersonnel />, {
      url: "/personnel",
      session: { permissions: TOUT },
    });
    expect(
      await screen.findByText("La liste n'a pas pu être chargée."),
    ).toBeInTheDocument();
    expect(screen.getByText("req_7")).toBeInTheDocument();
  });
});
