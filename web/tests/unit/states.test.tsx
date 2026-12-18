import { render, screen, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { Inbox } from "lucide-react";
import { describe, expect, it, vi } from "vitest";
import { EmptyState } from "@/components/patterns/empty-state";
import { ErrorState } from "@/components/patterns/error-state";
import { SkeletonCards } from "@/components/patterns/skeleton-cards";
import { SkeletonTable } from "@/components/patterns/skeleton-table";
import { Button } from "@/components/ui/button";

describe("EmptyState", () => {
  it("affiche icône, titre, description et action", () => {
    render(
      <EmptyState
        icon={Inbox}
        title="Aucun élève inscrit"
        description="Inscrivez un premier élève pour commencer l'année scolaire."
        action={<Button>Inscrire un élève</Button>}
      />,
    );

    expect(
      screen.getByText("Aucun élève inscrit"),
    ).toBeInTheDocument();
    expect(
      screen.getByText(
        "Inscrivez un premier élève pour commencer l'année scolaire.",
      ),
    ).toBeInTheDocument();
    expect(
      screen.getByRole("button", { name: "Inscrire un élève" }),
    ).toBeInTheDocument();
    expect(document.querySelector("[data-slot='empty-state'] svg")).toHaveAttribute(
      "aria-hidden",
      "true",
    );
  });
});

describe("ErrorState", () => {
  it("affiche le message persistant, la référence copiable et l'action Réessayer", async () => {
    const user = userEvent.setup();
    const writeText = vi.fn().mockResolvedValue(undefined);
    Object.defineProperty(navigator, "clipboard", {
      value: { writeText },
      configurable: true,
    });
    const onRetry = vi.fn();

    render(<ErrorState requestId="req_01HQX2026" onRetry={onRetry} />);

    const alert = screen.getByRole("alert");
    expect(alert).toHaveTextContent("L'action n'a pas pu aboutir.");
    expect(alert).toHaveTextContent("req_01HQX2026");

    await user.click(
      within(alert).getByRole("button", { name: "Copier la référence" }),
    );
    expect(writeText).toHaveBeenCalledWith("req_01HQX2026");
    expect(
      within(alert).getByRole("button", { name: "Référence copiée" }),
    ).toBeInTheDocument();

    await user.click(
      within(alert).getByRole("button", { name: "Réessayer" }),
    );
    expect(onRetry).toHaveBeenCalledTimes(1);
  });

  it("affiche un message personnalisé sans référence ni réessai", () => {
    render(
      <ErrorState
        title="Accès refusé"
        description="Vous n'avez pas les droits pour consulter cette page."
      />,
    );

    const alert = screen.getByRole("alert");
    expect(alert).toHaveTextContent("Accès refusé");
    expect(alert).not.toHaveTextContent("Référence :");
    expect(
      within(alert).queryByRole("button", { name: "Réessayer" }),
    ).not.toBeInTheDocument();
  });

  it("garde le bouton de copie fonctionnel même si le presse-papiers échoue", async () => {
    const user = userEvent.setup();
    const writeText = vi.fn().mockRejectedValue(new Error("refusé"));
    Object.defineProperty(navigator, "clipboard", {
      value: { writeText },
      configurable: true,
    });

    render(<ErrorState requestId="req_42" />);
    await user.click(
      screen.getByRole("button", { name: "Copier la référence" }),
    );

    expect(writeText).toHaveBeenCalledWith("req_42");
    expect(
      screen.getByRole("button", { name: "Copier la référence" }),
    ).toBeInTheDocument();
  });
});

describe("Skeletons", () => {
  it("SkeletonTable annonce le chargement avec le bon nombre de lignes", () => {
    render(<SkeletonTable rows={3} columns={2} label="Chargement des élèves…" />);

    const status = screen.getByRole("status");
    expect(status).toHaveAttribute("aria-busy", "true");
    expect(status).toHaveTextContent("Chargement des élèves…");
    const decorative = document.querySelector(
      "[data-slot='skeleton-table'] > [aria-hidden='true']",
    );
    expect(decorative?.children).toHaveLength(4);
  });

  it("SkeletonCards annonce le chargement et rend le nombre de cartes demandé", () => {
    render(<SkeletonCards count={4} label="Chargement du tableau de bord…" />);

    const status = screen.getByRole("status");
    expect(status).toHaveAttribute("aria-busy", "true");
    expect(status).toHaveTextContent("Chargement du tableau de bord…");
    expect(
      document.querySelectorAll(
        "[data-slot='skeleton-cards'] > [aria-hidden='true']",
      ),
    ).toHaveLength(4);
  });
});
